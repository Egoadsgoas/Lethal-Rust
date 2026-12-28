//! Opt-in local Experimentation branch. No deployed binary is changed by this source.
use super::door_live::LiveDoor;
use super::ladder_live::LiveLadder;
#[cfg(feature = "live-return")]
use super::return_live::{LiveReturn, ReturnSceneDetach};
use super::supply_delivery::LiveSupply;
use super::{
    check, source::json_file, CollisionFilter, Path, ShipCollision, TriggerPolicy, Vec3, Walk, F,
};
#[cfg(feature = "live-return")]
use lre_original_mission_session::departure::{Event as ReturnEvent, ReturnPhase, StableOrbit};
use lre_original_mission_session::{
    assets::Sources, ArrivalRequest, Destination, HoldEvent, MissionSession, Phase,
};
use serde_json::Value;

pub(crate) struct LiveMission {
    pub session: MissionSession,
    #[cfg(feature = "live-return")]
    pub(crate) return_lane: Option<LiveReturn>,
    root: std::path::PathBuf,
    pub arrival: Option<ArrivalRequest>,
    pub notice: String,
    lever_id: String,
    lever_elapsed: f32,
    pub(crate) lever_pose: Option<super::lever_pose::LeverPose>,
    waits: Vec<f32>,
    wait_index: Option<usize>,
    elapsed: f32,
    terrain: Option<ShipCollision>,
    landed: bool,
    clip_elapsed: Option<f32>,
    pub(crate) planet_intro_elapsed: Option<f32>,
    clip_duration: f32,
    pub(crate) door: LiveDoor,
    pub(crate) ladder: LiveLadder,
    pub(crate) supply: LiveSupply,
    pub hull_landed_position: Vec3,
}
impl LiveMission {
    pub fn load(root: &Path, walk: &Walk) -> F<Self> {
        let dir = root.join("assets");
        let rig = json_file(&dir.join("original-crew-landing.json"))?;
        let source = Sources::load(&dir, 1)?;
        let d = source.supported_destination();
        check(
            rig["scene3_hull"]["transform_id"] == "level3:2750"
                && rig["source_native_animator_id"] == "level3:4574"
                && rig["physical_hull_pose"]
                    ["landing_end_landed_constant_and_static_local_position_exact"]
                    == true
                && rig["level4_additive_alignment"]["same_origin_transform_as_scene3_environment"]
                    == true
                && rig["level4_additive_alignment"]["scene_id"] == d.serialized_scene
                && rig["level4_additive_alignment"]["asset_scene"] == d.unity_project_path
                && rig["scene3_hull"]["world_position_unity"]
                    == rig["physical_hull_pose"]["landed_world_position_unity"],
            "invalid original persistent-hull alignment",
        )?;
        let p = rig["physical_hull_pose"]["landed_world_position_unity"]
            .as_array()
            .ok_or("missing hull endpoint")?;
        check(p.len() == 3, "invalid landed pose dimensions")?;
        let mut hull_landed_position = [0.; 3];
        for (i, c) in p.iter().enumerate() {
            hull_landed_position[i] = c
                .as_f64()
                .filter(|x| x.is_finite())
                .ok_or("bad hull endpoint")? as f32;
        }
        let land = rig["motion_clips"]
            .as_array()
            .ok_or("missing original crew clips")?
            .iter()
            .find(|c| {
                c["source_id"] == "sharedassets3.assets:1259" && c["name"] == "HangarShipLandB"
            })
            .ok_or("missing original hull landing clip")?;
        let clip_duration = land["end_s"]
            .as_f64()
            .filter(|x| x.is_finite() && *x > 0.)
            .ok_or("invalid original hull landing duration")? as f32;
        let schedule = &rig["managed_schedule_evidence"];
        check(
            schedule["source_function"] == "StartOfRound.openingDoorsSequence",
            "missing authored crew schedule",
        )?;
        let tail = schedule["after_OpenShip_trigger"]
            .as_array()
            .ok_or("missing authored opening delays")?;
        check(
            tail.len() == 7 && tail[0] == "yield_frame",
            "invalid opening coroutine schedule",
        )?;
        // OpenShipDoors waits .5 seconds after all players are loaded before asking RoundManager.
        // Our renderer-ready event means the outdoor extracted assets are prepared, not DunGen generation.
        let initial = schedule["initial_wait_s"]
            .as_f64()
            .filter(|n| n.is_finite() && *n > 0.)
            .ok_or("invalid opening wait")? as f32;
        let mut waits = vec![0.5, initial, 0.0];
        for t in tail.iter().skip(1) {
            waits.push(
                t.as_f64()
                    .filter(|n| n.is_finite() && *n > 0.)
                    .ok_or("invalid authored waiting segment")? as f32,
            );
        }

        // Join actual StartMatchLever and its InteractTrigger on one original GameObject,
        // then resolve that object's original active physical collider under the same pick layer mask.
        let data = json_file(&dir.join("original-ship-mission.json"))?;
        let lever = &data["classes"]["StartMatchLever"][0];
        let object = lever["object_id"]
            .as_str()
            .ok_or("missing source lever object")?;
        let graph = json_file(&dir.join("scene-graphs/level3.json"))?;
        let node = graph["game_objects"]
            .as_array()
            .ok_or("missing lever scene nodes")?
            .iter()
            .find(|row| row["id"] == object)
            .ok_or("source lever object absent from scene")?;
        let components = node["components"]
            .as_array()
            .ok_or("missing original lever components")?;
        let trigger = &lever["fields"]["triggerScript"]["ref"];
        check(
            components.contains(trigger) && components.contains(&lever["id"]),
            "lever and trigger do not share authored object",
        )?;
        let mut candidates = walk.s.world.sources().filter(|(row, _)| {
            row.game_object_id == object
                && row.is_active()
                && !row.fields.trigger
                && row.layer < 32
                && (walk.s.interact_mask & (1u32 << row.layer)) != 0
        });
        let id = candidates
            .next()
            .ok_or("source lever collider not in original pick mask")?
            .0
            .collider_id
            .clone();
        check(
            candidates.next().is_none(),
            "ambiguous original lever collider",
        )?;
        Ok(Self {
            session: MissionSession::new_native(source),
            #[cfg(feature = "live-return")]
            return_lane: None,
            root: root.to_path_buf(),
            arrival: None,
            notice:
                "Орбита Assurance. Доступны посадки на Experimentation и у Компании (Gordion)."
                    .into(),
            lever_id: id,
            lever_elapsed: 0.,
            lever_pose:super::lever_pose::LeverPose::load(&dir)?,
            waits,
            wait_index: None,
            elapsed: 0.,
            terrain: None,
            landed: false,
            clip_elapsed: None,
            planet_intro_elapsed: None,
            clip_duration,
            door: LiveDoor::load(&dir)?,
            ladder: LiveLadder::load(&dir, walk)?,
            supply: LiveSupply::load(&dir)?,
            hull_landed_position,
        })
    }
    #[cfg(feature="live-return")]
    pub(crate) fn choose_campaign(&mut self,label:&str,continue_saved:bool,apparatus:&mut super::apparatus_live::Runtime)->F<(u64,i32)>{
        check(self.session.phase()==Phase::OrbitTerminal,"campaign requires a fresh orbit")?;
        let lane=self.return_lane.as_mut().ok_or("campaign needs native ship return")?;
        let slot=lre_original_gordion_return::native_paid_slot::PaidOrbitSlot::selected(&self.root,label)?;
        let resume=slot.resume(&self.root.join("assets"))?;
        if resume.is_some()!=continue_saved{return Err("slot changed; select it again".into());}
        let mut ledger=(0,0);
        if let Some(r)=resume{
            use super::campaign_cargo::{ShipFrame,ShipCargo};
            let old_max=r.settlements.iter().flat_map(|s|s.removed.iter().map(|id|id.get())).max().unwrap_or(0);
            let cargo=match r.cargo{
                Some(c)=>c,
                None=>ShipCargo{items:vec![],next_instance:old_max.checked_add(1).ok_or("campaign identity exhausted")?},
            };
            let frame=ShipFrame::load(&self.root)?;
            // Read/validate ALL payload sources and transforms before any live
            // economy or item registry changes. No partial campaign restore.
            let supply=self.supply.prepare_ship_restore(&frame,&cargo)?;
            let app=super::apparatus_live::Runtime::prepare_ship_restore(&self.root,&frame,&cargo)?;
            self.session.restore_campaign_orbit(r.route.index,&r.route.asset,r.credits,r.quota_fulfilled,r.quotas_passed,r.profit_quota,r.deadline_s,r.days_left,r.hours_left)?;
            if let Some(last)=r.settlements.last(){ledger=(r.settlements.iter().map(|s|s.visit.get()).max().unwrap_or(0),last.collected_after);}
            lane.paid.select_campaign(slot)?;
            self.supply.apply_ship_restore(supply);*apparatus=app;
        }else{lane.paid.select_campaign(slot)?;}
        Ok(ledger)
    }
    #[cfg(feature="live-return")]
    pub(crate) fn campaign_frame(&self)->F<super::campaign_cargo::ShipFrame>{super::campaign_cargo::ShipFrame::load(&self.root)}
    #[cfg(feature="live-return")]
    pub(crate) fn finish_campaign_cargo(&mut self,app:&super::apparatus_live::Runtime){
        let required=self.return_lane.as_ref().is_some_and(|lane|lane.stable()&&lane.paid.campaign_pending());
        if !required{return}
        let result=(||->F<super::campaign_cargo::ShipCargo>{
            check(self.session.outstanding_item_count()==0,"undelivered items remain; no incomplete campaign save")?;
            let frame=self.campaign_frame()?;
            let mut snap=self.supply.snapshot_ship_cargo(&frame)?;
            app.snapshot_ship_cargo(&frame,&mut snap.items)?;
            check(snap.items.len()<=super::campaign_cargo::SHIP_CARGO_LIMIT,"ship item limit exceeded; old save retained")?;
            snap.items.sort_by_key(|item|item.id);
            Ok(super::campaign_cargo::ShipCargo{items:snap.items,next_instance:snap.next_instance})
        })().map_err(|e|e.to_string());
        let lane=self.return_lane.as_mut().unwrap();
        if let Some(proof)=lane.stable_checkpoint(){lane.paid.finish_regular_snapshot(&proof,result);}
        else{lane.paid.finish_campaign_snapshot(result);}
    }
    pub(crate) fn prepared_root(&self)->&Path{&self.root}
    pub fn ray_hits_lever(&self, walk: &Walk, look: Vec3) -> F<bool> {
        let origin = walk.eye();
        let delta = super::sub(look, origin);
        let hit = walk.s.world.raycast(
            origin,
            delta,
            walk.s.grab_distance,
            CollisionFilter {
                layer_mask: walk.s.interact_mask,
                triggers: TriggerPolicy::Include,
                ..Default::default()
            },
        )?;
        Ok(hit.is_some_and(|hit| hit.source.collider_id == self.lever_id))
    }
    pub fn can_hold(&self, _walk: &Walk) -> bool {
        #[cfg(feature = "live-return")]
        if self.session.phase() == Phase::CrewLandedCallback && !self.ladder.active() {
            if let Some(r) = &self.return_lane {
                return (!self.session.company_selected() || r.paid.ready()) && r.ready_hold(_walk);
            }
        }
        self.session.mission_lever_can_hold()
    }
    pub fn current_daylight(&self) -> Option<super::SourceDaylightClock> {
        let scene = &self.arrival.as_ref()?.destination;
        if !matches!((scene.serialized_scene.as_str(),scene.level_asset_ref.as_str()),("level4","sharedassets3.assets:34528")|("level9","sharedassets3.assets:34536"))
        {
            return None;
        }
        #[cfg(feature = "live-return")]
        if let Some(active_return) = self.return_lane.as_ref().filter(|r| r.active()) {
            return self
                .landed
                .then(|| active_return.current_daylight())
                .flatten();
        }
        if !matches!(
            self.session.phase(),
            Phase::ClockReadyCallback | Phase::CrewLandedCallback
        ) {
            return None;
        }
        let c = self.session.clock();
        super::SourceDaylightClock::from_times(c.normalized, c.global)
    }
    pub fn landed(&self) -> bool {
        self.landed
    }
    pub(crate) fn opening_alarm_active(&self)->bool { self.wait_index==Some(5) }
    pub fn clip_time(&self) -> Option<f32> {
        self.clip_elapsed
    }
    pub fn locks_player_movement(&self) -> bool {
        #[cfg(feature = "live-return")]
        if self
            .return_lane
            .as_ref()
            .is_some_and(|r| r.active() && !r.stable() && !r.awaiting_clearance_position())
        {
            return true;
        }
        matches!(
            self.session.phase(),
            Phase::LeverSpecialAnimation
                | Phase::CrewLoadRequested
                | Phase::SceneReadyCallback
                | Phase::OpeningCallback
                | Phase::ClockReadyCallback
        )
    }
    pub fn renderer_scene_ready(&mut self, ready: &Destination) -> F<()> {
        let req = self
            .arrival
            .as_ref()
            .ok_or("no original arrival request pending")?;
        check(
            ready == &req.destination && self.session.phase() == Phase::CrewLoadRequested,
            "renderer readiness does not match pending original mission",
        )?;
        let terrain = match ready.serialized_scene.as_str(){
            "level7"=>ShipCollision::load_gordion(self.root.join("assets/gordion-world-fixture/collision-manifest.json"))?,
            "level5"=>ShipCollision::load_original_mesh_moon(self.root.join("assets/assurance-world-fixture/collision-manifest.json"),lre_original_physics::OriginalMeshMoon::Assurance)?,
            "level6"=>ShipCollision::load_original_mesh_moon(self.root.join("assets/vow-world-fixture/collision-manifest.json"),lre_original_physics::OriginalMeshMoon::Vow)?,
            "level15"=>ShipCollision::load_original_mesh_moon(self.root.join("assets/adamance-world-fixture/collision-manifest.json"),lre_original_physics::OriginalMeshMoon::Adamance)?,
            "level12"=>ShipCollision::load_original_mesh_moon(self.root.join("assets/offense-world-fixture/collision-manifest.json"),lre_original_physics::OriginalMeshMoon::Offense)?,
            "level9"=>ShipCollision::load_march(self.root.join("assets/march-world-fixture/collision-manifest.json"))?,
            "level4"=>ShipCollision::load_experimentation(self.root.join("assets/experimentation-world-fixture/collision-manifest.json"))?,
            _=>return Err("unsupported outdoor scene".into()),
        };
        self.renderer_scene_ready_with_terrain(ready,terrain)
    }
    pub(crate) fn renderer_scene_ready_with_terrain(&mut self,ready:&Destination,mut terrain:ShipCollision)->F<()> {
        let req=self.arrival.as_ref().ok_or("no original arrival request pending")?;
        check(ready==&req.destination && self.session.phase()==Phase::CrewLoadRequested,
            "renderer readiness does not match pending original mission")?;
        check(
            terrain.source_scene == ready.serialized_scene
                && terrain.scene_name == ready.unity_project_path,
            "loaded original outdoor colliders are for a different scene",
        )?;
        if self.session.experimentation_selected() { self.supply.prepare(&mut terrain)?; }
        self.session.local_scene_ready(ready)?;
        self.terrain = Some(terrain);
        self.wait_index = Some(0);
        self.elapsed = 0.0;
        self.notice=format!("Подготовлена исходная сцена {}. Идёт посадка.",ready.planet_name);
        Ok(())
    }
    pub fn tick(&mut self, dt: f32, held: bool, hit_lever: bool, walk: &mut Walk) -> F<()> {
        check(
            dt.is_finite() && (0.0..=0.25).contains(&dt),
            "invalid mission frame delta",
        )?;
        if let Some(t) = self.planet_intro_elapsed.as_mut() {
            *t += dt;
        }
        #[cfg(feature = "live-return")]
        if let Some(return_lane) = self.return_lane.as_mut().filter(|r| r.active()) {
            self.supply.update_flashlight(dt);
            let event = return_lane.tick(dt, walk, &mut self.door,&self.session)?;
            if let Some(notice)=return_lane.clearance_notice(){self.notice=notice.into();}else if return_lane.clearance_complete() && self.notice.starts_with("March:"){self.notice="Траектория свободна. Взлёт.".into();}
            if let Some(event) = event {
                self.describe_return_event(event);
            }
            return Ok(());
        }
        // The live Walk uniquely owns its Source. The already-presented static playtest
        // does not access this branch and the source fixture on disk remains immutable.
        self.door.advance(
            dt,
            &mut std::sync::Arc::get_mut(&mut walk.s)
                .ok_or("animated mission requires an exclusive ship collision world")?
                .world,
        )?;
        self.supply.update_flashlight(dt);
        match self.session.phase() {
            Phase::OrbitTerminal if !self.session.mission_lever_can_hold() => self.session.advance_lever_cooldown(dt)?,
            Phase::RouteRequested => {
                let current = self
                    .session
                    .selected_destination()
                    .ok_or("missing confirmed route")?
                    .clone();
                self.session.local_route_ready(&current)?;
                self.notice =
                    "Маршрут выбран локально. Подойди к рычагу и зажми взаимодействие.".into();
                self.session.advance_lever_cooldown(dt)?;
            }
            Phase::OrbitTerminal | Phase::RouteApplied => {
                self.session.advance_lever_cooldown(dt)?;
                if held && hit_lever && self.can_hold(walk) {
                    if let HoldEvent::BeginSpecialAnimation { .. } = self.session.hold_lever(dt)? {
                        self.lever_elapsed = 0.;
                        self.notice = "Рычаг взят. Жду исходное время завершения действия.".into();
                    }
                } else {
                    self.session.release_lever_hold()?;
                }
            }
            Phase::LeverSpecialAnimation => {
                self.lever_elapsed += dt;
                // The original uses a timed StopSpecialAnimation; no external animation player is implied.
                if self.lever_elapsed >= self.session_lever_wait() {
                    self.arrival = Some(
                        self.session
                            .local_lever_animation_done(self.lever_elapsed)?,
                    );
                    self.notice = format!("Загрузка: {}.",self.session.present_destination().planet_name);
                }
            }
            Phase::CrewLoadRequested => {}
            Phase::SceneReadyCallback | Phase::OpeningCallback | Phase::ClockReadyCallback => {
                if let Some(t) = self.clip_elapsed.as_mut() {
                    *t = (*t + dt).min(self.clip_duration);
                }
                if let Some(i) = self.wait_index {
                    self.elapsed += dt;
                    if self.elapsed >= self.waits[i] {
                        self.wait_index = Some(i + 1);
                        self.elapsed = 0.;
                        match i {
                            1 => {
                                self.session.local_opening_started()?;
                                self.clip_elapsed = Some(0.);
                            }
                            3 => self.session.local_timed_doors_enabled()?,
                            // Source StartOfRound.openingDoorsSequence issues Closed=false only
                            // after OpenShip, a frame yield, and .2/.05/.8 second waits.
                            5 => self.door.open_from_landing(&mut std::sync::Arc::get_mut(&mut walk.s)
                                .ok_or("animated mission requires an exclusive ship collision world")?.world)?,
                            // Original Closed=false, then WaitForSeconds(5f) -> introAnimation.
                            6 if !self.session.company_selected() => self.planet_intro_elapsed = Some(0.),
                            _ => {}
                        }
                        if i + 1 == self.waits.len() {
                            let terrain = self
                                .terrain
                                .take()
                                .ok_or("original outdoor collision not prepared")?;
                            // Local player retains the interior's original absolute pose. The validated
                            // landed hull already coincides with the existing ship geometry. Never
                            // move/snap the camera or capsule to the hull's origin.
                            walk.attach_outdoor(terrain)?;
                            self.session.local_crew_touchdown()?;
                            self.wait_index = None;
                            self.landed = true;
                            self.clip_elapsed = None;
                            self.notice=format!("Посадка: {}.",self.session.present_destination().planet_name);
                        }
                    }
                }
                self.advance_simulation(dt, walk)?;
            }
            Phase::CrewLandedCallback => {
                self.advance_simulation(dt, walk)?;
                #[cfg(feature = "live-return")]
                if let Some(return_lane) =
                    self.return_lane.as_mut().filter(|_| !self.ladder.active())
                {
                    if let Some(event) = return_lane.begin_if_real_landed_input(
                        &mut self.session,
                        walk,
                        dt,
                        held && hit_lever,
                    )? {
                        self.describe_return_event(event);
                    }
                }
            }
        }
        Ok(())
    }
    fn session_lever_wait(&self) -> f32 {
        // During the local special state the immutable timer comes from checked asset input.
        self.session.lever_animation_wait()
    }
    fn advance_simulation(&mut self, dt: f32, walk: &mut Walk) -> F<()> {
        if self.session.crew_departure_pending() {
            return Ok(());
        }
        let frame = self.session.advance_frame(dt)?;
        if !self.session.experimentation_selected() { return Ok(()); }
        let terrain = self
            .terrain
            .as_mut()
            .or_else(|| walk.outdoor.as_mut().map(|(world, _)| world))
            .ok_or("prepared Experimentation collision world missing")?;
        self.supply.after_round_tick(
            &mut self.session,
            dt,
            frame.supply.launch.is_some(),
            frame.supply.leave_notice,
            terrain,
        )?;
        if frame.crew_departure_requested {
            self.notice =
                "Исходный таймер запросил отлёт. Сам перелёт в этой сборке не включён.".into();
        } else if frame.supply.launch.is_some() {
            self.notice = "Корабль снабжения вылетел с оплаченным заказом.".into();
        }
        Ok(())
    }
    pub fn state_json(&self) -> Value {
        let mut j = self.session.local_status();
        j["collidersAttached"] = Value::Bool(self.landed);
        j["heldOriginalFlashlights"] = serde_json::json!(self.supply.held());
        j["originalFlashlightCharge"] = serde_json::json!(self.supply.selected_charge());
        j["originalFlashlightOn"] = serde_json::json!(self.supply.active_beam().is_some());
        j["selectedOriginalItemSlot"] = serde_json::json!(self.supply.selected_slot());
        j["nativeCatwalkLadderPhase"] = serde_json::json!(format!("{:?}", self.ladder.stage()));
        j["nativeCatwalkLadderLastEvent"] =
            serde_json::json!(format!("{:?}", self.ladder.latest()));
        if let Some(frame) = self.supply.frame() {
            j["itemShipClipRef"] = serde_json::json!(frame.clip_source_id);
            j["itemShipClipSeconds"] = serde_json::json!(frame.seconds);
            j["flashlightPositions"] = serde_json::json!(self
                .supply
                .placements()
                .iter()
                .map(|p| p.world_position)
                .collect::<Vec<_>>());
        }
        j["hangarDoorLogicallyOpen"] = Value::Bool(self.door.logically_open());
        if let Some(frame) = self.door.frame() {
            j["hangarDoorClipRef"] = serde_json::json!(frame.source_clip);
            j["hangarDoorClipSeconds"] = serde_json::json!(frame.sampled_seconds);
        }
        j["hullPoseWorld"] = serde_json::json!(self.hull_landed_position);
        #[cfg(feature = "live-return")]
        if let Some(lane) = &self.return_lane {
            if let Some(proof)=lane.paid.saved.as_ref(){j["nativePaidOrbitSlot"]=proof.clone();}
            if let Some(phase) = lane.phase() {
                j["originalReturnPhase"] = serde_json::json!(phase);
            }
            if let Some(frame) = lane.hull_frame() {
                j["returnHullRef"] = serde_json::json!(frame.clip_source_id);
                j["returnHullTime"] = serde_json::json!(frame.time_s);
            }
        }
        j
    }
}
#[cfg(feature = "live-return")]
impl LiveMission {
    pub(crate) fn resume_from_terminal(&mut self,walk:&mut Walk)->F<()>{
        let r=self.return_lane.as_mut().ok_or("missing native return")?;
        let orbit=r.resume_from_terminal(&self.root.join("assets"),walk,&mut self.door,&mut self.supply,&self.session)?;
        self.session=orbit; self.arrival=None;self.terrain=None;self.landed=false;
        self.wait_index=None;self.elapsed=0.;self.lever_elapsed=0.;
        self.clip_elapsed=None;self.planet_intro_elapsed=None;
        Ok(())
    }

    pub(crate) fn root_path_for_resume(&self)->&Path{&self.root}

    pub fn enable_return(&mut self) -> F<()> {
        check(
            self.return_lane.is_none() && self.session.phase() == Phase::OrbitTerminal,
            "return can only be enabled before the original mission starts",
        )?;
        self.return_lane = Some(LiveReturn::load(
            &self.root.join("assets"),
            self.session.original_lever_hold_seconds_for_return()?,
            self.session.lever_animation_wait(),
        )?);
        Ok(())
    }
    pub fn returning_credits(&self) -> Option<i32> {
        self.return_lane.as_ref()?.credits()
    }
    pub fn returning_phase(&self) -> Option<ReturnPhase> {
        self.return_lane.as_ref()?.phase()
    }
    pub fn checkpoint(&self) -> Option<StableOrbit> {
        self.return_lane.as_ref()?.stable_checkpoint()
    }
    pub fn return_detach_request(&self) -> Option<&ReturnSceneDetach> {
        self.return_lane.as_ref()?.detach_request()
    }
    pub fn return_hull_frame(
        &self,
    ) -> Option<&lre_original_physics::departure::DepartureHullFrame> {
        self.return_lane.as_ref()?.hull_frame()
    }
    pub fn acknowledge_return_gpu_detach(
        &mut self,
        receipt: &ReturnSceneDetach,
        walk: &mut Walk,
    ) -> F<()> {
        self.return_lane
            .as_mut()
            .ok_or("live return was not enabled")?
            .acknowledge_gpu_detached(receipt, walk)?;
        self.landed = false;
        self.arrival = None;
        Ok(())
    }
    fn describe_return_event(&mut self, event: ReturnEvent) {
        let s = match event {
            ReturnEvent::ShipLeaveTrigger => "Корабль взлетает.",
            ReturnEvent::ShipHasLeft => "Корабль покинул поверхность.",
            ReturnEvent::RequestRealSceneUnload => "Выгружаем Experimentation.",
            ReturnEvent::DayAdvanced => "Сутки завершены.",
            ReturnEvent::ShipReadyToLandAndAutoSave => {
                "Орбита. Нативный снимок готов к сохранению."
            }
            ReturnEvent::CrewFiringDue => "Исходная сцена увольнения ещё не переносилась.",
            ReturnEvent::QuotaRolloverDue => {
                "Исходная новая квота ещё не подключена в этом режиме."
            }
            ReturnEvent::CasualtyPenaltyDue => "Исходный штраф ещё не подключён в этом режиме.",
            _ => return,
        };
        self.notice = s.into();
    }
}
