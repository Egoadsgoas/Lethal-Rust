//! Opt-in original solo return lane. Never replaces the old staged mission.
use super::{
    add, check, door_live::LiveDoor, dot, source::json_file, sub, Path, Vec3, Walk, F, GAP, UP,
};
use lre_original_mission_session::{
    departure::{
        AboardAtElevatorFullyRunning, ActualOrbitSceneObservation, DepartureSource, Event,
        ReturnFlight, ReturnPhase, StableOrbit,
    },
    Destination, MissionSession, Phase,
};
use lre_original_physics::departure::{
    BoardedTransport, CarriedCapsuleSupport, DepartureHullFrame, HangarDepartureMotion,
};

#[derive(Clone, Debug)]
pub struct ReturnSceneDetach {
    pub destination: Destination,
    /// Correlation is visit-local. No reuse after acknowledgement.
    pub nonce: u64,
    pub original_additive_scene_index: i32,
}
#[path="paid_return_lane.rs"] mod paid_return_lane;
struct BoardingAuthority {
    outer: String,
    inner: String,
}
impl BoardingAuthority {
    fn load(dir: &Path) -> F<Self> {
        let v = json_file(&dir.join("original-crew-boarding.json"))?;
        let source = &v["fields"];
        check(
            v["schema"] == 1 && v["source_component"] == "level3:6899",
            "missing original boarding StartOfRound evidence",
        )?;
        let p = |k: &str| {
            source[k]["ref"]
                .as_str()
                .ok_or("missing source boarding collider")
        };
        let outer = p("shipBounds")?.to_owned();
        let inner = p("shipInnerRoomBounds")?.to_owned();
        check(
            outer == "level3:4288" && inner == "level3:4211",
            "authored aboard collider pair doesn't match native bounds",
        )?;
        Ok(Self { outer, inner })
    }
    fn check(&self, w: &Walk) -> F<bool> {
        self.check_at_root(w, w.origin())
    }
    fn check_at_root(&self, w: &Walk, root: Vec3) -> F<bool> {
        if !w.grounded || w.floor.as_deref().is_none_or(|f| !f.starts_with("level3:")) {
            return Ok(false);
        }
        let world = &w.s.world;
        // Exact StartOfRound.LateUpdate uses world Collider.bounds.Contains,
        // not an overlap of the CharacterController capsule or distance to a marker.
        // Narrow to both root and root+.25 in both source boxes so the stock
        // ForcePlayerIntoShip outside-room teleport branch is never claimed.
        let pcheck = [root, add(root, [0., 0.25, 0.])];
        for id in [&self.outer, &self.inner] {
            let row = world
                .source(id)
                .ok_or("native authored boarding collider missing")?
                .0;
            check(
                row.kind == "BoxCollider"
                    && row.layer == 0
                    && row.fields.trigger
                    && row.fields.enabled,
                "authored boarding volume does not match registered collider",
            )?;
            let [lo, hi] = world
                .world_bounds(id)
                .ok_or("dynamic world-space boarding bounds missing")?;
            if !pcheck
                .iter()
                .all(|p| (0..3).all(|i| p[i] >= lo[i] && p[i] <= hi[i]))
            {
                return Ok(false);
            }
        }
        Ok(true)
    }
}
// Deliberate native safety extension: March terrain intersects the original
// authored departure path for some legal lever poses. Never bypass it or move
// the player. Before starting the hull, incrementally validate the actual
// boarded capsule at fixed source samples. On obstruction return real movement
// to the still-stationary crew until they choose a clear supported position.
#[derive(Default)]
struct MarchClearance {
    base:Option<Vec3>,
    next:u32,
    completed:bool,
    needs_standing:bool,
    waiting:bool,
    blocked_at:Option<(Vec3,f64,String)>,
    stationary:u32,
    last:Option<Vec3>,
    samples:u32,
}
pub(crate) struct LiveReturn {
    pub(crate) paid:paid_return_lane::PaidLane,
    source: DepartureSource,
    motion: HangarDepartureMotion,
    boarding: BoardingAuthority,
    pre_hold: f32,
    hold_threshold: f32,
    lever_special_s: f32,
    special_elapsed: f32,
    flight: Option<ReturnFlight>,
    frozen_board_root: Option<Vec3>,
    hull_time: f64,
    orbit_idle_time: f64,
    hull_frame: Option<DepartureHullFrame>,
    transport: Option<BoardedTransport>,
    detach: Option<ReturnSceneDetach>,
    march_clearance:MarchClearance,
}
impl LiveReturn {
    pub fn load(dir: &Path, hold_threshold: f32, lever_special_s: f32) -> F<Self> {
        check(
            hold_threshold.is_finite()
                && hold_threshold > 0.
                && lever_special_s.is_finite()
                && lever_special_s > 0.,
            "invalid original return lever timing",
        )?;
        Ok(Self {
            paid:paid_return_lane::PaidLane::new(dir),
            source: DepartureSource::load(dir.join("original-crew-departure.json"))?,
            motion: HangarDepartureMotion::load(dir)?,
            boarding: BoardingAuthority::load(dir)?,
            pre_hold: 0.,
            hold_threshold,
            lever_special_s,
            special_elapsed: 0.,
            flight: None,
            frozen_board_root: None,
            hull_time: 0.,
            orbit_idle_time: 0.,
            hull_frame: None,
            transport: None,
            detach: None,
            march_clearance:MarchClearance::default(),
        })
    }
    pub fn active(&self) -> bool {
        self.flight.is_some() || self.paid.active()
    }
    pub fn phase(&self) -> Option<ReturnPhase> {
        self.flight.as_ref().map(ReturnFlight::phase).or_else(||self.paid.phase())
    }
    pub fn stable(&self) -> bool {
        self.phase() == Some(ReturnPhase::StableOrbit)
    }
    pub fn current_daylight(&self) -> Option<super::SourceDaylightClock> {
        let c = self.flight.as_ref()?.active_clock()?;
        super::SourceDaylightClock::from_times(c.normalized, c.global)
    }
    pub fn credits(&self) -> Option<i32> {
        self.flight.as_ref().map(|f|f.quota().credits).or_else(||self.paid.credits())
    }
    pub fn hull_frame(&self) -> Option<&DepartureHullFrame> {
        self.hull_frame.as_ref()
    }
    pub fn detach_request(&self) -> Option<&ReturnSceneDetach> {
        self.detach.as_ref()
    }
    pub fn stable_checkpoint(&self) -> Option<StableOrbit> {
        self.flight.as_ref()?.stable_checkpoint_evidence().ok()
    }
    /// Switch the collision coordinate frame only after the player actually uses
    /// the returned ship. The player's relative pose is preserved, not reset to spawn.
    pub fn resume_from_terminal(&mut self,dir:&Path,walk:&mut Walk,door:&mut LiveDoor,
        supply:&mut super::supply_delivery::LiveSupply,prior:&MissionSession)->F<MissionSession>{
        check(self.stable() && walk.outdoor.is_none() && walk.indoor.is_none() &&
            self.detach.is_none(),"cannot continue an unfinished return")?;
        let frame=self.hull_frame.as_ref().ok_or("stable orbit has no actual hull")?;
        let delta=frame.translation_since_landed()?;
        let local=std::array::from_fn(|i|(f64::from(walk.center[i])-delta[i]) as f32);
        let mut base=super::ShipCollision::load(dir.join("ship-collision-fixture/manifest.json"))?;
        let mut closed=LiveDoor::load(dir)?;
        closed.advance(0.,&mut base)?;
        let f=walk.collision;let shape=walk.dims();
        check(base.overlaps_capsule(local,shape,f)?.is_empty(),"returned local crew overlaps source ship")?;
        let hit=base.sweep_capsule(local,shape,[0.,-1.,0.],GAP*8.,f)?;
        check(hit.is_some_and(|h|h.source.collider_id.starts_with("level3:")&&!h.initial_penetration),
            "cannot hand off unsupported orbit crew to the next shift")?;
        let bounds=base.world_bounds("level3:4288").ok_or("original ship item room missing")?;
        let supply_start=super::supply_live::SupplyPlayback::load(dir)?;
        let owner=std::sync::Arc::get_mut(&mut walk.s).ok_or("cannot adopt orbit while ship source is shared")?;
        let next=if self.paid.active(){let s=self.paid.sealed().ok_or("no sealed return from Gordion")?;prior.resume_untimed_company_from_ship_ready(s.route(),s.quota(),s.clock())?}
            else{self.flight.as_mut().ok_or("missing actual return")?.continue_same_moon()?.into_session()};
        owner.world=base;*door=closed;walk.center=local;walk.force=[0.;3];walk.old_fall=0.;
        supply.enter_next_sortie(supply_start,bounds);
        self.pre_hold=0.;self.special_elapsed=0.;self.hull_time=0.;self.orbit_idle_time=0.;
        self.flight=None;self.paid.next_sortie(dir);self.frozen_board_root=None;self.hull_frame=None;self.transport=None;self.march_clearance=MarchClearance::default();
        walk.ground_check()?;
        Ok(next)
    }

    /// Accepted departure special interaction can move the actor until released.
    /// Freeze its *actual* supported body afterwards and before the hull starts.
    pub(crate) fn recapture_lever_release(&mut self,walk:&Walk)->F<()>{
        if self.phase()==Some(ReturnPhase::ShipLeavePlaying) && self.transport.is_none(){
            check(walk.grounded && self.boarding.check(walk)?,"lever released without aboard support")?;
            self.frozen_board_root=Some(walk.center);
        }
        Ok(())
    }
    pub(crate) fn awaiting_clearance_position(&self)->bool{
        self.march_clearance.waiting && !self.march_clearance.completed &&
            self.phase()==Some(ReturnPhase::ShipLeavePlaying) && self.transport.is_none()
    }
    pub(crate) fn clearance_notice(&self)->Option<&'static str>{
        if self.phase()!=Some(ReturnPhase::ShipLeavePlaying)||!self.flight.as_ref().is_some_and(|f|f.destination().serialized_scene=="level9"){
            return None
        }
        if self.march_clearance.completed {return None}
        if self.march_clearance.needs_standing{return Some("March: встаньте и дождитесь проверки траектории.");}
        if self.march_clearance.waiting{
            Some("March: рельеф мешает взлёту. Отойдите от рычага к терминалу и остановитесь.")
        }else{Some("March: проверяется безопасная траектория взлёта.")}
    }
    pub(crate) fn clearance_complete(&self)->bool{self.march_clearance.completed}
    pub(crate) fn clearance_receipt(&self)->serde_json::Value{
        let c=&self.march_clearance;
        serde_json::json!({"complete":c.completed,"requires_standing":c.needs_standing,"allow_reposition":self.awaiting_clearance_position(),"base":c.base,
            "samples":c.samples,"blocked_candidate":c.blocked_at.as_ref().map(|(p,t,id)|serde_json::json!({"center":p,"time_s":t,"collider":id})),
            "scope":"March collision preflight, movement released at the original lever animation end; no collider mask changes, no forced pose"})
    }
    fn verify_march_clearance(&mut self,walk:&Walk)->F<bool>{
        if self.march_clearance.completed{return Ok(true)}
        let (moon,filter)=walk.outdoor.as_ref().ok_or("March departure requires actual terrain")?;
        check(moon.source_scene=="level9","March preflight uses a different native moon")?;
        let c=&mut self.march_clearance;
        // Carried capsule uses the original upright CharacterController spec.
        // Do not accept a smaller crouched shape or force a stand under geometry.
        let standing=walk.s.player.dimensions;
        let current=walk.dims();
        if walk.gait.crouching || (current.height-standing.height).abs()>1e-5 ||
            (current.radius-standing.radius).abs()>1e-6 || (walk.capsule_y-walk.s.player.center_local.y).abs()>1e-5 {
            c.needs_standing=true;c.waiting=true;c.base=None;c.next=0;c.stationary=0;c.last=Some(walk.center);
            return Ok(false);
        }
        c.needs_standing=false;
        let d=|a:Vec3,b:Vec3|super::length(sub(a,b));
        if c.waiting {
            let now=walk.center;
            if !walk.grounded || !self.boarding.check(walk)? ||
                c.last.is_none_or(|last|d(last,now)>0.001) {
                c.stationary=0;c.next=0;c.base=None;c.last=Some(now);return Ok(false)
            }
            c.stationary=c.stationary.saturating_add(1);
            if c.stationary<12 || c.blocked_at.as_ref().is_some_and(|(p,_,_)|d(*p,now)<0.12) {
                return Ok(false)
            }
        }
        if c.base.is_none_or(|p|d(p,walk.center)>0.0005) {
            c.base=Some(walk.center);c.next=0;
        }
        let base=c.base.unwrap();let step=f64::from(super::DT);
        let end=self.motion.visual_exit_s;
        let frames=(end/step).ceil() as u32;
        for _ in 0..16{
            let i=c.next;let at=(f64::from(i)*step).min(end);
            let cb=f64::from(self.source.callback_seconds());
            let samples=[Some(at),if i>0 && at>=cb && at-step<cb && at!=cb{Some(cb)}else{None}];
            for t in samples.into_iter().flatten(){
                let sample=self.motion.sample(self.source.clip_ref(),t,None)?;
                let basis=sample.boarded_transport()?;
                let pose=basis.point(base);
                let probe=moon.probe_carried_capsule(pose,basis.direction(UP),standing,GAP*4.,*filter)?;
                c.samples=c.samples.saturating_add(1);
                let obstacle=probe.penetrating.first().cloned().or_else(||probe.support.map(|h|h.source));
                if let Some(id)=obstacle{
                    c.blocked_at=Some((base,t,id));
                    c.waiting=true;c.stationary=0;c.last=Some(walk.center);c.next=0;c.base=None;
                    return Ok(false)
                }
            }
            if i>=frames{
                c.completed=true;c.waiting=false;
                self.frozen_board_root=Some(base);
                return Ok(true)
            }
            c.next+=1;
        }
        Ok(false)
    }
    pub fn ready_hold(&self, walk: &Walk) -> bool {
        !self.active() && walk.outdoor.is_some() && self.boarding.check(walk).unwrap_or(false)
    }
    pub fn begin_if_real_landed_input(
        &mut self,
        mission: &mut MissionSession,
        walk: &Walk,
        dt: f32,
        lever_held_and_hit: bool,
    ) -> F<Option<Event>> {
        if mission.phase() != Phase::CrewLandedCallback || !self.ready_hold(walk) {
            self.pre_hold = 0.;
            return Ok(None);
        }
        if mission.company_selected(){
            if !lever_held_and_hit || !self.paid.ready(){self.pre_hold=0.;return Ok(None)}
            self.pre_hold+=dt;if self.pre_hold>self.hold_threshold{self.paid.accept()?;self.pre_hold=0.;self.frozen_board_root=Some(walk.center)}
            return Ok(None)
        }
        if mission.crew_departure_pending() {
            let mut f = mission.claim_return_flight(self.source.clone())?;
            let event = f.acknowledge_clock_departure()?;
            self.flight = Some(f);
            self.frozen_board_root = Some(walk.center);
            return Ok(Some(event));
        }
        if !lever_held_and_hit {
            self.pre_hold = 0.;
            return Ok(None);
        }
        self.pre_hold += dt;
        if self.pre_hold <= self.hold_threshold {
            return Ok(None);
        }
        let mut f = mission.claim_return_flight(self.source.clone())?;
        check(
            f.manual_hold(self.pre_hold, true)?,
            "native source rejected a supposedly complete hold",
        )?;
        self.flight = Some(f);
        self.pre_hold = 0.;
        // The player pose is frozen *after* accepted live input, never snapped from a guessed spawn.
        self.frozen_board_root = Some(walk.center);
        Ok(None)
    }
    fn orbit_observation(walk: &Walk) -> F<ActualOrbitSceneObservation> {
        check(
            walk.outdoor.is_none(),
            "actual outdoor collision is still resident",
        )?;
        // This playtest has exactly one local host context and no connection or
        // procedural-dungeon subsystem; no fake network acknowledgements are sent.
        Ok(ActualOrbitSceneObservation {
            source_scene_count: 1,
            fully_loaded_players: 1,
            connected_players: 1,
            dungeons_generating: false,
            route_or_credit_delivery_pending: false,
            host: true,
        })
    }
    pub fn acknowledge_gpu_detached(&mut self, ack: &ReturnSceneDetach, walk: &mut Walk) -> F<()> {
        let request = self
            .detach
            .as_ref()
            .ok_or("no original return scene detach pending")?;
        check(
            ack.nonce == request.nonce
                && ack.destination == request.destination
                && ack.original_additive_scene_index == request.original_additive_scene_index,
            "return GPU detach receipt doesn't match actual authored request",
        )?;
        let (world, _) = walk
            .outdoor
            .as_ref()
            .ok_or("no actual level4 collision world to detach")?;
        check(
            world.source_scene == ack.destination.serialized_scene
                && world.scene_name == ack.destination.unity_project_path,
            "return receipt refers to another physical scene",
        )?;
        if self.paid.active(){self.paid.unload(ack)?;}else{self.flight.as_mut().ok_or("no original crew return authority")?.acknowledge_unload_dispatched(&ack.destination,ack.original_additive_scene_index)?;}
        walk.outdoor = None;
        self.detach = None;
        Ok(())
    }
    pub fn carried_basis(&self, walk: &Walk) -> Option<(Vec3, BoardedTransport)> {
        if self.stable() {
            return None;
        }
        let base = self.frozen_board_root?;
        let transport = self.transport?;
        Some((add(base, sub(walk.origin(), walk.center)), transport))
    }

    fn absolute_pose(&mut self, clip: &str, t: f64, walk: &mut Walk, door: &LiveDoor) -> F<()> {
        let base = self
            .frozen_board_root
            .ok_or("no verified aboard actor at departure")?;
        let dimensions = walk.s.player.dimensions;
        let filter = walk.collision;
        let slope_limit = walk.s.player.slope_limit_degrees.to_radians().cos();
        let support_distance = GAP * 4.;
        let world = &mut std::sync::Arc::get_mut(&mut walk.s)
            .ok_or("kinematic departure requires unique native ship collision")?
            .world;
        let sample = self.motion.apply(world, clip, t, door.frame())?;
        let probe = || -> F<(BoardedTransport, Vec3, CarriedCapsuleSupport)> {
            let transport = sample.boarded_transport()?;
            let carried_center = transport.point(base);
            let up = transport.direction(UP);
            let own = world.probe_carried_capsule(
                carried_center,
                up,
                dimensions,
                support_distance,
                filter,
            )?;
            let other = walk
                .outdoor
                .as_ref()
                .map(|(out, f)| {
                    out.probe_carried_capsule(carried_center, up, dimensions, support_distance, *f)
                })
                .transpose()?;
            let hits = own
                .penetrating
                .iter()
                .chain(other.iter().flat_map(|p| p.penetrating.iter()))
                .collect::<Vec<_>>();
            if !hits.is_empty() {
                return Err(format!(
                    "authored aboard path overlaps native shapes at {clip}@{t:.5}: {hits:?}"
                )
                .into());
            }
            let support = [own.support, other.and_then(|p| p.support)]
                .into_iter()
                .flatten()
                .min_by(|a, b| a.distance_m.total_cmp(&b.distance_m))
                .ok_or_else(|| format!("no exact oriented foot contact at {clip}@{t:.5}"))?;
            check(
                support.source.starts_with("level3:") && dot(support.normal, up) >= slope_limit,
                "carried player lost original ship-floor support",
            )?;
            Ok((transport, carried_center, support))
        };
        let (transport, center, support) = match probe() {
            Ok(valid) => valid,
            Err(error) => {
                let (old_clip, old_t) = self
                    .hull_frame
                    .as_ref()
                    .map(|s| (s.clip_source_id.as_str(), s.time_s))
                    .unwrap_or(("sharedassets3.assets:1276", 0.));
                self.motion.apply(world, old_clip, old_t, door.frame())?;
                return Err(error);
            }
        };
        walk.center = center;
        walk.floor = Some(support.source);
        walk.floor_normal = support.normal;
        walk.grounded = true;
        walk.force = [0.; 3];
        self.transport = Some(transport);
        self.hull_frame = Some(sample);
        Ok(())
    }

    pub fn tick(&mut self, dt: f32, walk: &mut Walk, door: &mut LiveDoor, mission:&MissionSession) -> F<Option<Event>> {
        let phase = self.phase().ok_or("no return authority")?;
        use ReturnPhase::*;
        if phase==ShipLeavePlaying && self.transport.is_none()
            && self.flight.as_ref().is_some_and(|f|f.destination().serialized_scene=="level9")
            && !self.verify_march_clearance(walk)? {
            return Ok(None);
        }
        if matches!(
            phase,
            DepartureLeverSpecial
                | ShipLeavePlaying
                | BeforeUnload
                | UnloadRequestIssued
                | AfterUnloadFrameYield
                | AwaitingUnloadAck
                | AwaitingEndOfGameDelivery
        ) {
            if let Some(f)=self.flight.as_mut(){f.advance_live_clock(dt)?;} // Gordion has no moving global time
        }
        if phase == DepartureLeverSpecial {
            if self.paid.active(){self.special_elapsed+=dt;if self.special_elapsed>=self.lever_special_s{self.paid.start(walk,mission)?;return Ok(Some(Event::ShipLeaveTrigger))}return Ok(None)}
            let f = self.flight.as_mut().unwrap();
            if f.clock().auto_departed {
                return Ok(Some(f.acknowledge_clock_departure()?));
            }
            self.special_elapsed += dt;
            if self.special_elapsed >= self.lever_special_s {
                return Ok(Some(f.manual_special_done(self.special_elapsed)?));
            }
            return Ok(None);
        }
        let dt64 = f64::from(dt);
        if phase != StableOrbit {
            let clip = self.source.clip_ref().to_string();
            let callback_s = f64::from(self.source.callback_seconds());
            let next = self.hull_time + dt64;
            if phase == ShipLeavePlaying
                && self.hull_time < callback_s
                && next as f32 >= callback_s as f32
            {
                // Check the actual :7498 frame, not an arbitrary frame after the event.
                self.absolute_pose(&clip, callback_s, walk, door)?;
                let (root, transport) = self
                    .carried_basis(walk)
                    .ok_or("no exact aboard pose at ElevatorFullyRunning")?;
                let boarded = self.boarding.check_at_root(walk, transport.point(root))?;
                let event = if self.paid.active(){self.paid.clip(&clip,callback_s as f32,Some(boarded))?}else{self.flight.as_mut().unwrap().source_clip_cursor(
                    &clip,
                    callback_s as f32,
                    Some(AboardAtElevatorFullyRunning {
                        alive_before_callback: true,
                        source_is_in_elevator: boarded,
                    }),
                )?};
                check(
                    event == Some(Event::ShipHasLeft),
                    "authored ElevatorFullyRunning callback mismatch",
                )?;
                let world = &mut std::sync::Arc::get_mut(&mut walk.s)
                    .ok_or("departure requires unique hatch collision")?
                    .world;
                door.close_from_departure(world)?;
                let next = next.max(callback_s);
                self.absolute_pose(&clip, next, walk, door)?;
                self.hull_time = next;
                return Ok(event);
            }
            // Advance the separate native hatch in landed space, then replace all
            // ship geometry with same-frame absolute transforms before any query.
            if phase != ShipLeavePlaying {
                let world = &mut std::sync::Arc::get_mut(&mut walk.s)
                    .ok_or("departure requires unique hatch collision")?
                    .world;
                door.advance(dt, world)?;
            }
            if self.hull_time < self.motion.visual_exit_s && next < self.motion.visual_exit_s {
                self.absolute_pose(&clip, next, walk, door)?;
                self.hull_time = next;
                check(
                    if self.paid.active(){self.paid.clip(&clip,next as f32,None)?}else{self.flight.as_mut().unwrap().source_clip_cursor(&clip,next as f32,None)?}.is_none(),
                    "source callback escaped exact original sample branch",
                )?;
            } else {
                // Stock zero-duration transition is evaluated on this very
                // frame, not after reaching the source clip's authored endpoint.
                let leftover = if self.hull_time < self.motion.visual_exit_s {
                    next - self.motion.visual_exit_s
                } else {
                    dt64
                };
                self.hull_time = self.motion.visual_exit_s;
                let id = "sharedassets3.assets:1297";
                let period = self
                    .motion
                    .clip_end(id)
                    .ok_or("missing source orbit idle clip")?;
                self.orbit_idle_time = (self.orbit_idle_time + leftover).rem_euclid(period);
                self.absolute_pose(id, self.orbit_idle_time, walk, door)?;
            }
        }

        if self.paid.active(){let event=self.paid.tick_events(dt,walk,&self.boarding)?;
            if event==Some(Event::RequestRealSceneUnload){self.detach=Some(self.paid.requested().ok_or("missing original Gordion detach")?)}return Ok(event)}
        let f = self.flight.as_mut().unwrap();
        let event = match phase {
            ShipLeavePlaying | UnloadRequestIssued | StableOrbit => None,
            BeforeUnload | BeforeStats | BeforeStatsMusic | BeforeCleanup | BeforeRevive
            | BeforePassTime | BeforeAllRevived => f.advance_coroutine_wait(dt)?,
            AfterUnloadFrameYield => Some(f.observe_next_source_frame()?),
            AwaitingUnloadAck => {
                let d = f.destination().clone();
                Some(f.acknowledge_original_unloaded(&d, Self::orbit_observation(walk)?)?)
            }
            AwaitingEndOfGameDelivery => {
                check(
                    self.boarding.check(walk)?,
                    "solo accepted return no longer has aboard actor",
                )?;
                f.end_of_game_delivered(1, 1)?;
                None
            }
            AwaitingCleanupAck => {
                Self::orbit_observation(walk)?;
                let d = f.destination().clone();
                f.acknowledge_end_of_round_cleanup(&d)?;
                None
            }
            AwaitingLocalReviveAck => {
                check(
                    self.boarding.check(walk)?,
                    "source living actor not confirmed on board at revive gate",
                )?;
                f.acknowledge_actual_local_revive(1, 1)?;
                None
            }
            AwaitingAllRevived => Some(f.acknowledge_all_revived_host_gate(1, 1)?),
            AwaitingShipReadyDelivery => {
                Some(f.acknowledge_ship_ready_after_revive(Self::orbit_observation(walk)?)?)
            }
            other => {
                return Err(
                    format!("return waiting for unimplemented original branch {other:?}").into(),
                )
            }
        };
        if event == Some(Event::RequestRealSceneUnload) {
            let next = f
                .unload_request()
                .ok_or("missing authored return unload request")?;
            self.detach = Some(ReturnSceneDetach {
                destination: next.destination,
                nonce: 1,
                original_additive_scene_index: next.additive_scene_index,
            });
        }
        Ok(event)
    }
}

#[cfg(test)]
mod march_stance_clearance_test{
    use super::*;
    #[test]
    fn march_preflight_requires_full_upright_source_capsule_without_forcing_pose()->F<()>{
        let root=Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let mut walk=Walk::new(std::sync::Arc::new(crate::Source::load(&root)?))?;
        walk.center=[6.423394,1.492,-14.563448];
        walk.attach_outdoor(crate::ShipCollision::load_march(root.join("assets/march-world-fixture/collision-manifest.json"))?)?;
        let mut lane=LiveReturn::load(&root.join("assets"),0.7,1.67)?;
        walk.gait.crouching=true;walk.capsule_height=1.5;walk.capsule_y=0.72;
        let p=walk.center;
        assert!(!lane.verify_march_clearance(&walk)? && lane.march_clearance.needs_standing);
        assert_eq!(p,walk.center);assert!(!lane.march_clearance.completed);
        walk.gait.crouching=false;walk.capsule_height=walk.s.player.dimensions.height;
        walk.capsule_y=walk.s.player.center_local.y;walk.ground_check()?;
        assert!(walk.grounded && lane.boarding.check(&walk)?);
        for _ in 0..180{if lane.verify_march_clearance(&walk)?{break}}
        assert!(lane.march_clearance.completed && !lane.march_clearance.needs_standing);
        assert!(lane.march_clearance.samples>700);
        assert_eq!(p,walk.center);
        Ok(())
    }
}
