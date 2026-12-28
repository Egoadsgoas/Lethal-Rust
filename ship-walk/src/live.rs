//! State used by the windowed client: live movement, ray-gated original terminal, logical screen and local orders.
#[path="apparatus_probe.rs"] mod apparatus_probe;
#[path="apparatus_bindings.rs"] mod apparatus_bindings;
#[path="scanner_bindings.rs"] mod scanner_bindings;
#[path="company_player.rs"] mod company_player;
#[path="stance_live.rs"] mod stance_live;
#[path="smart.rs"] mod smart;
#[path="weather_actors.rs"] mod weather_actors;
use super::mission_live::LiveMission;
use super::*;
use lre_original_integration::{Game, Session};
use lre_original_mission_session::{ArrivalRequest, Destination, Phase};

/// Normal Experimentation client consumes the actual door ray/hold/cooldown and source fallback.
    /// No post-generation event is synthesized. The two-room detached preview is not a destination.
struct MainEntrance {
    runtime: lre_original_dungeon::placement::entrance::runtime::EntranceRuntime,
    layout: Arc<lre_original_dungeon::placement::FactoryEcs>,
    source: lre_original_dungeon::placement::entrance::EntranceSource,
    held_slot_scratch: Vec<Option<bool>>,
    override_seed: Option<i32>,
    identity: Option<crate::FloorIdentity>,
    transitions: Vec<serde_json::Value>,
    link: lre_original_dungeon::placement::entrance::EntranceScene,
    elapsed: f32,
    blocked_until: f32,
    synced_entrance_at: Option<f32>,
    lamp_registration:Option<crate::factory_lamp_live::Registration>,
    lamp_power:Option<crate::factory_lamp_live::LocalPower>,
    pub(crate) notice: String,
}
impl MainEntrance {
    fn load(root: &Path) -> F<Self> {
        use lre_original_dungeon::placement::entrance::{EntranceScene,EntranceSource,runtime::EntranceRuntime};
        let path = root.join("dungeon-port/private/entrance-source.json");
        let source = EntranceSource::load(&path)?;
        Ok(Self {
            runtime: EntranceRuntime::load(&path,&root.join("ship-walk/private-output/source-interaction.json"))?,
            layout: Default::default(), link: EntranceScene::new(&source),source,
            held_slot_scratch:Vec::with_capacity(4),override_seed:None,identity:None,transitions:vec![],
            elapsed: 0., blocked_until: 0., synced_entrance_at:None, lamp_registration:None, lamp_power:None, notice: String::new(),
        })
    }
    fn tick(&mut self, walk: &mut Walk, view: View, yaw: &mut f32, held: bool, dt: f32,
            busy: bool, inventory:&mut crate::flashlight_inventory::HeldFlashlights) -> F<()> {
        use lre_original_dungeon::placement::entrance::runtime::{Frame,Gates,Player,Outcome};
        self.elapsed += dt;
        if let Some(p)=&mut self.lamp_power {if p.advance(dt).is_err(){self.lamp_power=None;}}
        self.notice.clear();
        let Some((moon,_)) = &walk.outdoor else {return Ok(());};
        let root = walk.origin();
        let holding_item=inventory.selected_entry().is_some()||inventory.two_hand_id().is_some();
        let sides=inventory.factory_sides();
        let mut slots=std::mem::take(&mut self.held_slot_scratch);
        slots.clear();
        slots.extend_from_slice(&sides[..4]);
        let mut player = Player {
            world_position: root, server_position: root, body_euler: [0.,yaw.to_degrees(),0.],
            inside_factory: walk.indoor.is_some(), in_elevator: false, in_hangar_ship_room: false,
            controller_enabled: true, teleporting_this_frame:false, teleported_last_frame:false,
            time_since_taking_gravity_damage:0.,average_velocity:0.,
            item_slots_in_factory:slots,item_only_slot_in_factory:sides[4],
        };
        // Use the nearest real collider in *both* scenes, not just the door's bounding box.
        let aimed = !busy && (walk.indoor.is_some() || walk.interact_ray(view.look)?.is_some_and(|h|h.source.collider_id=="level4:4525"));
        let frame = Frame { camera_position:view.eye, camera_forward:sub(view.look,view.eye),
            dt,realtime_seconds:self.elapsed,interact_held:held,
            gates:Gates{quick_menu:!aimed,holding_item,..Default::default()} };
        let step = self.runtime.step(frame,&mut player,moon,&self.layout,&self.link)?;
        match step.outcome {
            Outcome::Holding{fill_seconds,required_seconds,..} => {
                self.notice = format!("{}: [E]  {:.0}%",if walk.indoor.is_some(){"Exit"}else{"Enter"},100.*fill_seconds/required_seconds);
            }
            Outcome::Blocked{message,..} => {
                self.blocked_until = self.elapsed + 2.0;
                self.notice = message.into();
            }
            Outcome::Travel{source,destination,target_position,target_yaw,now_inside} => {
                let identity=self.identity.as_ref().ok_or("unbound original layout")?;
                if self.link.spawned.is_none(){return Err("source counterpart was not generated".into())}
                if now_inside==walk.indoor.is_some(){return Err("invalid duplicate side transition".into())}
                walk.apply_door_endpoint(target_position,if now_inside{Some(self.layout.clone())}else{None})?;
                // Apply source-computed flags only after physical travel succeeded.
                inventory.apply_factory_sides(&player.item_slots_in_factory,player.item_only_slot_in_factory);
                walk.camera_horizontal=[target_yaw.to_radians().sin(),0.,target_yaw.to_radians().cos()];
                *yaw=target_yaw.to_radians().rem_euclid(std::f32::consts::TAU);
                if self.transitions.len()==32 {self.transitions.remove(0);}
                self.transitions.push(serde_json::json!({"map_seed":identity.map_seed,"dungeon_seed":identity.dungeon_seed,
                    "source":source,"destination":destination,"from_unity":root,"to_unity":target_position,
                    "yaw":target_yaw,"inside":now_inside,"held_ids":inventory.slot_ids(),
                    "held_inside_before":sides,"held_inside_after":inventory.factory_sides(),"physics_rooms":identity.original_rooms,
                    "physics_shapes":identity.physical_shapes,"active_postgen_shapes":identity.active_postgen_shapes,"accepted_by_original_door":true}));
                self.notice=if now_inside {"Factory".into()}else{"41 Experimentation".into()};
            }
            Outcome::Idle => {}
        }
        self.held_slot_scratch=player.item_slots_in_factory;
        if self.notice.is_empty() && !busy {
            if self.elapsed < self.blocked_until { self.notice = "The entrance appears to be blocked.".into(); }
            else if step.hover.is_some() {self.notice = if walk.indoor.is_some(){"Exit: hold [E]".into()}else{"Enter: hold [E]".into()};}
        }
        Ok(())
    }
}
enum TerminalMode {
    ShipOnly(Session),
    Mission(Box<LiveMission>),
}
impl TerminalMode {
    fn credits(&self) -> i32 {
        match self {
            Self::ShipOnly(s) => s.credits(),
            Self::Mission(m) => {
                #[cfg(feature = "live-return")]
                if let Some(credits) = m.returning_credits() {
                    return credits;
                }
                m.session.credits()
            }
        }
    }
    fn ordered(&self) -> usize {
        match self {
            Self::ShipOnly(s) => s.ordered_count(),
            Self::Mission(m) => m.session.outstanding_item_count(),
        }
    }
    fn amount(&self) -> i32 {
        match self {
            Self::ShipOnly(s) => s.amount(),
            Self::Mission(m) => m.session.terminal_amount(),
        }
    }
    fn buying_rate(&self) -> f32 {
        match self {
            Self::ShipOnly(s) => s.buying_rate(),
            Self::Mission(m) => m.session.quota().buying_rate,
        }
    }
    fn in_orbit(&self) -> bool {
        match self {
            Self::ShipOnly(s) => s.ship.in_orbit,
            Self::Mission(m) => m.session.crew().in_ship_phase,
        }
    }
    fn present(&mut self, node: &str) -> Result<(), String> {
        match self {
            Self::ShipOnly(s) => s.present_node(node),
            Self::Mission(m) => m.session.present_terminal_node(node),
        }
    }
    fn dispatch(&mut self, input: &str) -> Result<Value, String> {
        match self {
            Self::ShipOnly(s) => s.dispatch(input),
            Self::Mission(m) => m.session.submit_terminal_checked(input, |p| m.supply.supports_delivery(p)),
        }
    }
    fn terminal_enabled(&self) -> bool {
        match self {
            Self::ShipOnly(_) => true,
            #[cfg(feature="live-return")]
            Self::Mission(m) if m.return_lane.as_ref().is_some_and(|r|r.stable())=>true,

            Self::Mission(m) => m.session.phase() == Phase::OrbitTerminal,
        }
    }
    fn locks_movement(&self) -> bool {
        match self {
            Self::ShipOnly(_) => false,
            Self::Mission(m) => m.locks_player_movement(),
        }
    }
}
use lre_original_terminal::display::{Context, DisplayGraph, Screen, Stock};

#[derive(Clone, Copy, Debug, Default)]
pub struct Input {
    pub forward: f32,
    pub right: f32,
    pub yaw_delta_deg: f32,
    pub pitch_delta_deg: f32,
}
#[derive(Clone, Copy, Debug)]
pub struct View {
    pub eye: Vec3,
    pub look: Vec3,
    pub fov: f32,
    pub can_use_terminal: bool,
    pub terminal_open: bool,
}
/// Read-only authored TimeOfDay evidence. Weather, shader selection and
/// elapsed wall time are deliberately not inferred from these two fields.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SourceDaylightClock {
    /// Actual moon time divided by the source day length, without clamping.
    pub normalized: f32,
    pub global_time: f32,
}
impl SourceDaylightClock {
    pub(crate) fn from_times(normalized: f32, global_time: f32) -> Option<Self> {
        (normalized.is_finite() && global_time.is_finite()).then_some(Self {
            normalized,
            global_time,
        })
    }
}
#[cfg(test)] #[path="vitals_world_qa.rs"] mod vitals_world_qa;
pub struct LiveShip {
    walking: Walk,
    session: TerminalMode,
    graph: DisplayGraph,
    screen: Screen,
    yaw: f32,
    pitch: f32,
    view: View,
    interact_open: bool,
    used: bool,
    used_session: bool,
    notice: String,
    last: Option<Value>,
    // Last successful terminal display, not the last keypress or transaction result.
    media_terminal_presented: Option<(u64, String)>,
    main_entrance: Option<MainEntrance>,
    apparatus:crate::apparatus_live::Runtime,
    company: super::company_live::CompanyLive,
    weather:weather_actors::Runtime,
    ship_presence:(bool,bool),
    cost: Option<i32>,
    day: Option<String>,
}
impl LiveShip {
    pub fn load(root: &Path) -> F<Self> {
        Self::load_mode(root, false)
    }
    pub fn load_mission(root: &Path) -> F<Self> {
        Self::load_mode(root, true)
    }
    #[cfg(feature = "live-return")]
    pub fn load_mission_with_return(root: &Path) -> F<Self> {
        let mut ship = Self::load_mode(root, true)?;
        match &mut ship.session {
            TerminalMode::Mission(m) => m.enable_return()?,
            _ => return Err("live return needs the original mission".into()),
        }
        Ok(ship)
    }
    #[cfg(feature = "live-return")]
    pub fn return_hull_frame(
        &self,
    ) -> Option<&lre_original_physics::departure::DepartureHullFrame> {
        match &self.session {
            TerminalMode::Mission(m) => m.return_hull_frame(),
            _ => None,
        }
    }
    #[cfg(feature = "live-return")]
    pub fn return_phase(&self) -> Option<lre_original_mission_session::departure::ReturnPhase> {
        match &self.session {
            TerminalMode::Mission(m) => m.returning_phase(),
            _ => None,
        }
    }
    #[cfg(feature="live-return")]
    pub fn return_clearance_waiting(&self)->bool{
        match &self.session {TerminalMode::Mission(m)=>m.return_lane.as_ref().is_some_and(|r|r.awaiting_clearance_position()),_=>false}
    }
    #[cfg(feature="live-return")]
    pub fn return_clearance_receipt(&self)->Value{
        match &self.session{TerminalMode::Mission(m)=>m.return_lane.as_ref().map_or(Value::Null,|r|r.clearance_receipt()),_=>Value::Null}
    }
    #[cfg(feature = "live-return")]
    pub fn return_scene_detach_request(&self) -> Option<&super::ReturnSceneDetach> {
        match &self.session {
            TerminalMode::Mission(m) => m.return_detach_request(),
            _ => None,
        }
    }
    #[cfg(feature = "live-return")]
    pub fn acknowledge_return_scene_detached(
        &mut self,
        receipt: &super::ReturnSceneDetach,
    ) -> F<()> {
        let TerminalMode::Mission(m) = &mut self.session else {
            return Err("no live original return".into());
        };
        let frame=if m.return_lane.as_ref().is_some_and(|l|l.paid.campaign_selected()){Some(m.campaign_frame()?)}else{None};
        m.acknowledge_return_gpu_detach(receipt, &mut self.walking)?;
        if let Some(frame)=frame{self.apparatus.detach_to_actual_ship(&frame)}else{self.apparatus.detach();}
        if let Some(d)=self.main_entrance.as_mut(){
            d.link=lre_original_dungeon::placement::entrance::EntranceScene::new(&d.source);
            d.layout=Default::default();d.identity=None;d.transitions.clear();d.blocked_until=0.;d.synced_entrance_at=None;d.lamp_registration=None;d.lamp_power=None;d.notice.clear();
        }
        self.walking.indoor=None;
        self.refresh_view()
    }
    #[cfg(feature = "live-return")]
    pub fn stable_orbit_checkpoint(
        &self,
    ) -> Option<lre_original_mission_session::departure::StableOrbit> {
        match &self.session {
            TerminalMode::Mission(m) => m.checkpoint(),
            _ => None,
        }
    }
    #[cfg(feature="live-return")]
    pub fn choose_campaign(&mut self,label:&str,continue_saved:bool)->F<()>{
        let TerminalMode::Mission(m)=&mut self.session else{return Err("campaign needs the native mission".into())};
        let (serial,stats)=m.choose_campaign(label,continue_saved,&mut self.apparatus)?;
        self.company.restore_campaign_ledger(serial,stats);
        self.refresh_view()
    }
    #[cfg(feature="live-return")]
    pub fn campaign_slot_summary(root:&Path,label:&str)->F<Option<(i32,i32,i32)>>{
        let slot=lre_original_gordion_return::native_paid_slot::PaidOrbitSlot::selected(root,label)?;
        let s=slot.resume(&root.join("assets"))?;
        Ok(s.map(|s|(s.credits,s.profit_quota,s.days_left)))
    }
    fn load_mode(root: &Path, mission: bool) -> F<Self> {
        let source = Arc::new(Source::load(root)?);
        let catalogue = root.join("assets/original-gameplay-serialized.json");
        let game = Game::load(&catalogue)?;
        check(
            game.source_ids()["terminal"] == source.terminal_id,
            "live Terminal does not match the ship",
        )?;
        let graph = DisplayGraph::load(&source::json_file(&catalogue)?)?;
        let mut walk = Walk::new(source)?;
        walk.use_source_step = mission;
        if mission {walk.local_hp=Some(super::local_health::LocalHealth::new(walk.jump.meter)?);}
        let yaw = walk.camera_horizontal[0].atan2(walk.camera_horizontal[2]);
        let camera = walk.s.camera_forward;
        let pitch = camera[1].clamp(-1., 1.).asin();
        let fov = walk.s.config["fov"].as_f64().ok_or("missing source fov")? as f32;
        let eye = walk.eye();
        let session = if mission {
            TerminalMode::Mission(Box::new(LiveMission::load(root, &walk)?))
        } else {
            TerminalMode::ShipOnly(game.session(0))
        };
        let mut live = Self {
            walking: walk,
            session,
            graph,
            screen: Screen::default(),
            yaw,
            pitch,
            view: View {
                eye,
                look: eye,
                fov,
                can_use_terminal: false,
                terminal_open: false,
            },
            interact_open: false,
            used: false,
            used_session: false,
            notice: String::new(),
            last: None,
            media_terminal_presented: None,
            apparatus:Default::default(),
            main_entrance: if mission {Some(MainEntrance::load(root)?)} else {None},
            ship_presence:(true,true),
            company:super::company_live::CompanyLive::new(root),
            weather:Default::default(),
            cost: None,
            day: weekday(),
        };
        live.refresh_view()?;
        Ok(live)
    }
    /// Accepted upward contact difference from the most recent signed movement step.
    /// The reported view always uses the physical capsule, so callers may smooth only presentation.
    pub fn last_walk_step_rise(&self) -> f32 {
        self.walking.last_step_rise
    }
    /// Original player's physical root in Unity metres and body yaw in radians.
    /// During ladder motion the body heading excludes the independently clamped camera look.
    pub fn player_body_pose(&self) -> (Vec3, f32) {
        let forward = self.walking.camera_horizontal;
        #[cfg(feature = "live-return")]
        if let Some((landed, transform)) = self.return_actor_basis() {
            let carried_forward = transform.direction(forward);
            return (
                transform.point(landed),
                carried_forward[0].atan2(carried_forward[2]),
            );
        }
        (self.walking.origin(), forward[0].atan2(forward[2]))
    }
    /// Original upright landed reference actor before application of the
    /// return hull matrix. For the renderer's held-bone and visor composition.
    #[cfg(feature = "live-return")]
    pub fn return_boarded_landed_body_pose(&self) -> Option<(Vec3, f32)> {
        let (root, _) = self.return_actor_basis()?;
        let dir = self.walking.camera_horizontal;
        Some((root, dir[0].atan2(dir[2])))
    }

    /// Absolute authored hull up while the actor is parented. View.eye/look
    /// already use the same matrix; never move them a second time.
    #[cfg(feature = "live-return")]
    pub fn return_camera_up(&self) -> Option<Vec3> {
        Some(self.return_actor_basis()?.1.direction(UP))
    }

    #[cfg(feature = "live-return")]
    fn return_actor_basis(
        &self,
    ) -> Option<(Vec3, lre_original_physics::departure::BoardedTransport)> {
        let TerminalMode::Mission(m) = &self.session else {
            return None;
        };
        m.return_lane.as_ref()?.carried_basis(&self.walking)
    }

    pub fn view(&self) -> View {
        self.view
    }
    pub fn credits(&self) -> i32 {
        self.session.credits()
    }
    pub fn ordered_count(&self) -> usize {
        self.session.ordered()
    }
    /// Display/audio observers must distinguish a committed action from a held key.
    pub fn lever_animation_active(&self) -> bool {
        #[cfg(feature = "live-return")]
        if let Some(phase) = self.return_phase() {
            return phase == lre_original_mission_session::departure::ReturnPhase::DepartureLeverSpecial;
        }
        matches!(&self.session, TerminalMode::Mission(m)
            if m.session.phase() == Phase::LeverSpecialAnimation)
    }

    pub fn can_use_lever(&self) -> bool {
        if self.interact_open || self.ladder_active() {
            return false;
        }
        match &self.session {
            TerminalMode::Mission(m) => {
                m.can_hold(&self.walking)
                    && m.ray_hits_lever(&self.walking, self.view.look)
                        .unwrap_or(false)
            }
            TerminalMode::ShipOnly(_) => false,
        }
    }
    pub fn mission_tick(&mut self, dt: f32, lever_held: bool) -> F<()> {
        let lever_held=lever_held && !self.local_player_dead();
        if let (TerminalMode::Mission(m),Some(h))=(&self.session,self.walking.local_hp.as_mut()){
            let phase=m.session.phase();let crew=m.session.crew();
            h.observe_round(!crew.in_ship_phase, !crew.leaving && matches!(phase,lre_original_mission_session::Phase::ClockReadyCallback|lre_original_mission_session::Phase::CrewLandedCallback),dt);
            h.recover(dt);
        }
        let lever_was_active=self.lever_animation_active();
        let lever_hit = self.can_use_lever();
        if let TerminalMode::Mission(m) = &mut self.session {
            m.tick(dt, lever_held, lever_hit, &mut self.walking)?;
            #[cfg(feature="live-return")]
            m.finish_campaign_cargo(&self.apparatus);
        }
        if self.lever_animation_active() {
            if let TerminalMode::Mission(m)=&self.session {
                if let Some(pose)=m.lever_pose {pose.advance(&mut self.walking,dt)?;}
            }
        }
        if lever_was_active && !self.lever_animation_active() {
            if let TerminalMode::Mission(m)=&mut self.session {
                if let Some(pose)=m.lever_pose {
                    pose.release(&mut self.walking)?;
                    #[cfg(feature="live-return")]
                    if let Some(r)=m.return_lane.as_mut(){r.recapture_lever_release(&self.walking)?;}
                }
            }
        }
        self.refresh_view()?;
        if self.landed_scene() && self.walking.grounded {
            let at=self.walking.origin();
            let test=|id:&str,pos:Vec3|->bool{self.walking.s.world.world_bounds(id).is_some_and(|[lo,hi]|(0..3).all(|a|pos[a]>=lo[a]&&pos[a]<=hi[a]))};
            let raised=add(at,[0.,0.25,0.]);let outer=test("level3:4288",raised);
            if self.ship_presence.0!=outer {self.ship_presence.0=outer;if !outer{self.ship_presence.1=false}}
            else if outer {self.ship_presence.1=test("level3:4211",raised)}
        }
        if self.landed_scene() && self.present_destination().is_some_and(|d|d.level_asset_ref=="sharedassets3.assets:34522" && d.serialized_scene=="level7"){
            if let TerminalMode::Mission(m)=&mut self.session {
                self.company.advance(&mut self.walking,dt,&mut m.session,&mut self.apparatus)?;
                #[cfg(feature="live-return")] if let (Some(lane),Some(v))=(m.return_lane.as_mut(),self.company.paid_visit()){
                    if let Some(p)=self.company.take_paid_for_return(v){lane.paid.offer(v,p)?;}
                }
            }
        }else{self.company.reset();}
        if self.landed_scene() && self.present_destination().is_some_and(|d|d.serialized_scene=="level4") {
            let busy = self.interact_open || self.ladder_active() || self.session.locks_movement();
            if let (Some(door),TerminalMode::Mission(m)) = (self.main_entrance.as_mut(),&mut self.session) {
                door.tick(&mut self.walking,self.view,&mut self.yaw,lever_held,dt,busy,m.supply.held_items_mut())?;
                self.refresh_view()?;
            }
        } else if let Some(door) = self.main_entrance.as_mut() { door.notice.clear(); }
        self.tick_weather(dt)?;
        Ok(())
    }
    pub fn configure_factory_seed_override(&mut self,seed:i32)->F<()>{
        let d=self.main_entrance.as_mut().ok_or("Factory requires an actual orbital mission")?;
        if d.override_seed.is_some()||self.walking.outdoor.is_some(){return Err("seed override must precede launch".into())}
        // No default 139, no inference from the save slot. Same explicit override choice as StartOfRound.StartGame.
        d.override_seed=Some(seed); Ok(())
    }
    pub fn factory_scene_request(&self)->Option<i32>{
        if !self.landed_scene() || self.present_destination()?.serialized_scene!="level4"{return None}
        let d=self.main_entrance.as_ref()?; if d.identity.is_none(){d.override_seed}else{None}
    }
    /// Atomic main-thread reception of the verified work packet. The caller
    /// has already compared the worker's original renderer identity/counts.
    /// A fresh source entrance is validated in temporary storage first; the
    /// ordinary interaction path cannot see a half-installed counterpart.
    pub fn admit_prepared_factory(&mut self,prepared:crate::PreparedFactoryFloor,seed:i32,rooms:usize,shapes:usize)->F<crate::FloorIdentity>{
        use lre_original_dungeon::placement::entrance::{EntranceScene,Lifecycle};
        if self.factory_scene_request()!=Some(seed){return Err("stale or unrequested native Factory packet".into())}
        let crate::PreparedFactoryFloor{floor,apparatus}=prepared;
        let identity=floor.identity.clone();
        let d=self.main_entrance.as_mut().ok_or("missing source door")?;
        if identity.map_seed!=seed || identity.original_rooms!=rooms || identity.physical_shapes!=shapes ||
            d.identity.is_some() || d.link.spawned.is_some() || self.apparatus.pending.is_some(){
            return Err("Factory atomic admission mismatched source identity or existing floor".into())
        }
        let mut link=EntranceScene::new(&d.source);
        link.apply(Lifecycle::SpawnSyncedProps,&d.source,&floor.geometry)?.ok_or("missing authenticated main exit")?;
        let lamp=floor.lamp_registration.and_then(|r|crate::factory_lamp_live::LocalPower::start(r,&floor.geometry,&link).ok());
        // Validate the actual round's existing item allocator and existing
        // actors before making its one real allocation/source spawn.
        if let Some(spec)=apparatus{
            let TerminalMode::Mission(m)=&mut self.session else{return Err("no local host for spawned apparatus".into())};
            let id=m.supply.preview_synced_prop_id()?;
            check(self.apparatus.can_spawn_synced(id),"duplicate live apparatus at Factory commit")?;
            let allocated=m.supply.allocate_synced_prop()?;
            check(allocated==id,"native item allocator changed during admission")?;
            self.apparatus.spawn(allocated,spec)?;
        }
        d.layout=floor.geometry;
        d.identity=Some(identity.clone());d.link=link;d.lamp_registration=None;d.lamp_power=lamp;
        d.synced_entrance_at=Some(d.elapsed);d.notice.clear();
        Ok(identity)
    }
    pub fn prepare_factory_physics(&mut self,root:&Path,seed:i32)->F<crate::FloorIdentity>{
        if self.factory_scene_request()!=Some(seed){return Err("unrequested native level4 Factory floor".into())}
        let floor=crate::factory_floor::CertifiedFloor::from_source_override(root,seed)?;
        let identity=floor.identity.clone();
        self.apparatus.pending=crate::apparatus_live::Spec::load(root,&floor.geometry)?;
        let d=self.main_entrance.as_mut().ok_or("missing source door")?;
        d.layout=floor.geometry; d.identity=Some(floor.identity);d.lamp_registration=floor.lamp_registration; Ok(identity)
    }
    pub fn acknowledge_factory_renderer(&mut self,seed:i32,rooms:usize,shapes:usize)->F<()>{
        use lre_original_dungeon::placement::entrance::Lifecycle;
        let d=self.main_entrance.as_mut().ok_or("missing source door")?;
        let i=d.identity.as_ref().ok_or("physical floor is not ready")?;
        if i.map_seed!=seed || i.original_rooms!=rooms || i.physical_shapes!=shapes || d.link.spawned.is_some(){
            return Err("mismatched Factory geometry or repeated generation".into())}
        // Authenticated StartRoom entrance and, when its source room survives, the docked LungApparatus.
        // No scrap/AI/nav completion is asserted or fabricated.
        d.link.apply(Lifecycle::SpawnSyncedProps,&d.source,&d.layout)?.ok_or("missing authenticated main exit")?;
        if let Some(spec)=self.apparatus.pending.take(){let TerminalMode::Mission(m)=&mut self.session else{return Err("no local host for spawned apparatus".into())};let id=m.supply.allocate_synced_prop()?;self.apparatus.spawn(id,spec)?;}
        d.synced_entrance_at=Some(d.elapsed);
        // Both the authenticated floor and real main-entrance spawn are now available.
        // Only the registered StartRoom lamp is supported, with native fixed-frame timing;
        // unknown/missing source state is never forced to On.
        d.lamp_power=d.lamp_registration.take().and_then(|r|crate::factory_lamp_live::LocalPower::start(r,&d.layout,&d.link).ok());
        Ok(())
    }
    pub fn factory_start_lamp_sample(&self)->Option<bool>{if self.apparatus.factory_power_off{return Some(false)}self.main_entrance.as_ref()?.lamp_power.as_ref()?.sample()}
    pub fn factory_start_lamp_receipt(&self)->serde_json::Value{
        self.main_entrance.as_ref().and_then(|d|d.lamp_power.as_ref()).map_or(serde_json::Value::Null,|p|p.receipt())
    }
    pub fn factory_seconds_since_spawn(&self)->Option<f32>{
        let d=self.main_entrance.as_ref()?; Some((d.elapsed-d.synced_entrance_at?).max(0.))
    }
    pub fn is_inside_factory(&self)->bool { self.walking.indoor.is_some() }
    pub fn factory_floor_identity(&self)->Option<&crate::FloorIdentity>{self.main_entrance.as_ref()?.identity.as_ref()}
    pub fn factory_transitions(&self)->&[serde_json::Value]{self.main_entrance.as_ref().map_or(&[],|d|d.transitions.as_slice())}
    pub fn main_entrance_notice(&self) -> Option<&str> {
        self.main_entrance.as_ref().map(|d|d.notice.as_str()).filter(|s|!s.is_empty())
    }
    /// Source StartOfRound.openingDoorsSequence's introAnimation trigger clock.
    /// It begins at zero after the original five-second wait after opening the hatch.
    pub fn planet_intro_elapsed(&self) -> Option<f32> {
        match &self.session {
            TerminalMode::Mission(m) => m.planet_intro_elapsed,
            _ => None,
        }
    }
    /// Displayed source orbit or the most recent validated terminal route, not a loaded-world claim.
    pub fn present_destination(&self) -> Option<&Destination> {
        match &self.session { TerminalMode::Mission(m)=>Some(m.session.present_destination()), _=>None }
    }
    pub fn arrival_request(&self) -> Option<&ArrivalRequest> {
        match &self.session {
            TerminalMode::Mission(m) => m.arrival.as_ref(),
            _ => None,
        }
    }
    pub fn renderer_scene_ready(&mut self, result: &Destination) -> F<()> {
        let TerminalMode::Mission(m) = &mut self.session else {
            return Err("no enabled local mission".into());
        };
        m.renderer_scene_ready(result)
    }
    pub fn renderer_scene_ready_with_terrain(&mut self,result:&Destination,terrain:ShipCollision)->F<()>{
        let TerminalMode::Mission(m)=&mut self.session else{return Err("no enabled local mission".into())};
        m.renderer_scene_ready_with_terrain(result,terrain)
    }
    /// The exact world matrices applied by the collision solver on this same tick.
    /// Grounded room bounds in StartOfRound.LateUpdate order, using the active native collision state.
    /// (outer +.25, inner +.25, outer at root, inner at root). Ground contact belongs to the caller.
    pub fn ship_sound_membership(&self)->Option<[bool;4]>{
        let p=self.player_body_pose().0; let high=[p[0],p[1]+0.25,p[2]];
        let hit=|id:&str,point:[f32;3]|->Option<bool>{let [lo,hi]=self.walking.s.world.world_bounds(id)?;Some((0..3).all(|i|point[i]>=lo[i]&&point[i]<=hi[i]))};
        Some([hit("level3:4288",high)?,hit("level3:4211",high)?,hit("level3:4288",p)?,hit("level3:4211",p)?])
    }
    pub fn crew_sound_hatch(&self)->Option<(bool,bool)>{match &self.session {TerminalMode::Mission(m)=>Some((m.door.logically_open(),m.opening_alarm_active())),_=>None}}
    pub fn door_collision_frame(&self) -> Option<&lre_original_physics::door::DoorCollisionFrame> {
        match &self.session {
            TerminalMode::Mission(m) => m.door.frame(),
            _ => None,
        }
    }
    /// Original player's current nearest interact-layer hit across both attached worlds.
    pub fn current_interact_source(&self) -> F<Option<(String,f32)>> {
        if let Some(factory)=self.walking.indoor.as_ref(){
            return Ok(factory.raycast_with_triggers(self.view.eye,sub(self.view.look,self.view.eye),
                self.walking.s.grab_distance,self.walking.s.interact_mask,None,true)?.map(|h|(h.original_collider,h.distance_m)));
        }
        Ok(self.walking.interact_ray(self.view.look)?.map(|h|(h.source.collider_id.clone(),h.distance_m)))
    }
    pub fn current_floor_source(&self) -> Option<&str> {
        self.walking.floor.as_deref()
    }
    pub fn local_health_percent(&self)->Option<u8>{self.walking.local_hp.as_ref().map(|h|h.state.health as u8)}
    pub fn local_player_dead(&self)->bool {self.walking.local_hp.as_ref().is_some_and(|h|h.state.is_dead)}
    pub fn local_health_receipt(&self)->Option<Value>{self.walking.local_hp.as_ref().map(|h|json!({"health":h.state.health,"dead":h.state.is_dead,"critical":h.state.critically_injured,"physicalHits":h.hits,"lastImpact":h.cause,"doorsEnabled":h.doors_live}))}
    pub fn on_ground(&self) -> bool {
        self.walking.grounded
    }
    pub fn supply_render_frame(&self) -> Option<&SupplyRenderFrame> {
        match &self.session {
            TerminalMode::Mission(m) => m.supply.frame(),
            _ => None,
        }
    }
    pub fn flashlight_placements(&self) -> &[FlashlightPlacement] {
        match &self.session {
            TerminalMode::Mission(m) => m.supply.placements(),
            _ => &[],
        }
    }
    pub fn can_open_supply(&self) -> bool {
        if self.interact_open || self.ladder_active() {
            return false;
        }
        matches!(&self.session,TerminalMode::Mission(m) if m.supply.can_open_flashlight_order(&m.session)
            && self.walking.interact_ray(self.view.look).ok().flatten().is_some_and(|h|h.source.collider_id=="level4:4612"))
    }
    /// The order can only open at the original 3m ray hit. Returns number placed, not picked up.
    pub fn company_sale_receipt(&self)->Option<&Value>{self.company.sale_receipt()}
    pub fn ack_company_model_ready(&mut self,ready:bool)->F<()>{self.company.set_model_ready(ready)}
    pub fn company_desk_frame(&self)->Option<super::CompanyDeskFrame>{self.company.frame()}
    pub fn company_bell_receipt(&self)->Option<(u64,bool)>{let f=self.company.frame()?;(f.seq!=0).then_some((f.seq,f.last_press_opened))}
    pub fn interact_company_bell(&mut self)->F<bool>{
        if self.interact_open||self.ladder_active()||self.session.locks_movement()||!self.landed_scene(){return Ok(false)}
        let closed=match &self.session{TerminalMode::Mission(m)=>!m.door.logically_open(),_=>return Ok(false)};
        self.company.press(&self.walking,self.view.eye,sub(self.view.look,self.view.eye),true,self.apparatus_held(),closed)
    }
    pub fn interact_supply(&mut self) -> F<usize> {
        if !self.can_open_supply() {
            return Ok(0);
        }
        let TerminalMode::Mission(m) = &mut self.session else {
            return Ok(0);
        };
        let (world, _) = self
            .walking
            .outdoor
            .as_mut()
            .ok_or("source Experimentation collision missing")?;
        let n = m.supply.open_after_ray(&mut m.session, world)?;
        m.notice = format!("Р“СЂСѓР· РѕС‚РєСЂС‹С‚: РІС‹Р»РѕР¶РµРЅРѕ РїСЂРµРґРјРµС‚РѕРІ {n}.");
        Ok(n)
    }
    pub fn active_flashlight_beam(&self) -> Option<FlashlightBeam> {
        match &self.session {
            TerminalMode::Mission(m) => m.supply.active_beam(),
            _ => None,
        }
    }
    pub fn equipped_flashlight(&self) -> Option<EquippedFlashlight> {
        match &self.session {
            TerminalMode::Mission(m) => m.supply.equipped(),
            _ => None,
        }
    }
    /// Original utility slot 50 is independent of the currently equipped hand.
    pub fn utility_flashlight_item(&self) -> Option<&'static str> {
        match &self.session {
            TerminalMode::Mission(m) => m.supply.utility_item(),
            _ => None,
        }
    }
    /// Factor used by movement. The currently supported ordinary flashlight has
    /// original weight 1.0, so no additional carry-weight adjustment occurs.
    pub fn set_pro_presentation(&mut self,ready:bool){if let TerminalMode::Mission(m)=&mut self.session{m.supply.set_pro_presentation(ready)}}
    pub fn pro_slot_mask(&self)->u8{match &self.session{TerminalMode::Mission(m)=>m.supply.pro_slots(),_=>0}}
    pub fn player_carry_weight(&self) -> f32 {
        (self.walking.s.settings.carry_weight+self.walking.carried_extra).clamp(1.,10.)
    }
    pub fn flashlight_charge(&self) -> Option<f32> {
        match &self.session {
            TerminalMode::Mission(m) => m.supply.selected_charge(),
            _ => None,
        }
    }
    pub fn take_flashlight_event(&mut self) -> Option<FlashlightEvent> {
        match &mut self.session {
            TerminalMode::Mission(m) => m.supply.flashlight_event(),
            _ => None,
        }
    }
    fn change_inventory_slot(
        &mut self,
        select: impl FnOnce(&mut crate::supply_delivery::LiveSupply) -> Option<u8>,
    ) -> Option<u8> {
        if self.interact_open || self.ladder_active() || self.session.locks_movement() || self.apparatus_held() {
            return None;
        }
        let previous = self.selected_flashlight_instance();
        let TerminalMode::Mission(m) = &mut self.session else { return None };
        let slot = select(&mut m.supply)?;
        self.item_slot_edge(previous, true);
        Some(slot)
    }
    pub fn toggle_flashlight_utility_slot(&mut self) -> Option<u8> {
        self.change_inventory_slot(|s| s.switch_utility())
    }
    pub fn scroll_flashlight_slot(&mut self, forward: bool) -> Option<u8> {
        self.change_inventory_slot(|s| s.scroll_item(forward))
    }
    /// Zero-based normal slot. The dedicated utility slot remains accessible through Tab.
    pub fn select_inventory_slot(&mut self, slot: u8) -> Option<u8> {
        self.change_inventory_slot(|s| s.select_inventory_slot(slot))
    }
    /// Actual remaining battery fractions, including pocketed items, for the four normal slots.
    pub fn inventory_charges(&self) -> [Option<f32>; 4] {
        match &self.session {
            TerminalMode::Mission(m) => m.supply.inventory_charges(),
            _ => [None; 4],
        }
    }
    pub fn use_flashlight(&mut self) -> F<bool> {
        if self.interact_open || self.ladder_active() || self.session.locks_movement() {
            return Ok(false);
        }
        let TerminalMode::Mission(m) = &mut self.session else {
            return Ok(false);
        };
        Ok(m.supply.activate_flashlight())
    }
    /// Stable local instance identity in the four genuine normal slots and utility slot 50.
    pub fn selected_inventory_slot(&self)->Option<u8>{
        match &self.session{TerminalMode::Mission(m)=>m.supply.selected_slot(),_=>None}
    }
    pub fn flashlight_slots(&self)->[Option<u64>;5]{match &self.session{TerminalMode::Mission(m)=>m.supply.slot_ids(),_=>[None;5]}}
    /// Actual item identity for every HUD slot. A reservation without a verified actor
    /// stays unbound rather than receiving some unrelated item's sprite.
    pub fn inventory_item_sources(&self)->[Option<&'static str>;5]{
        let TerminalMode::Mission(m)=&self.session else{return [None;5]};
        let mut items=m.supply.slot_item_sources();
        if let Some((id,slot,_,_))=self.apparatus.selected(){
            if slot<4 && m.supply.slot_ids()[usize::from(slot)]==Some(id){
                items[usize::from(slot)]=Some("sharedassets1.assets:17515");
            }
        }
        items
    }
    pub fn held_flashlights(&self) -> usize {
        match &self.session {
            TerminalMode::Mission(m) => m.supply.held(),
            _ => 0,
        }
    }
    /// Reports only a currently reachable, exact source Flashlight instance.
    pub fn loose_flashlight_beam(&self)->Option<(FlashlightBeam,[f32;3],[f32;4])>{
        match &self.session {TerminalMode::Mission(m)=>m.supply.loose_beam(self.is_inside_factory()),_=>None}
    }
    pub fn ship_presence_flags(&self)->(bool,bool){self.ship_presence}
    fn item_slot_edge(&mut self,old:Option<u64>,accepted:bool){let new=self.selected_flashlight_instance();if accepted && old!=new{let item=lre_original_player_animator::ItemAnimation::default();lre_original_player_animator::item_slot_switch(old.map(|_|item),new.map(|_|item),|w|self.walking.pending_stance_writes.push(w));}}
    pub fn selected_flashlight_instance(&self)->Option<u64>{
        match &self.session {TerminalMode::Mission(m)=>m.supply.selected_instance(),_=>None}
    }
    /// G: actual player's skinned localItemHolder plus original camera, original downray, no arbitrary spawn.
    pub fn discard_flashlight(&mut self,world_pos:[f32;3],rotation:[f32;4])->F<Option<u64>> {
        if self.interact_open || self.ladder_active() || self.session.locks_movement(){return Ok(None)}
        let TerminalMode::Mission(m)=&self.session else{return Ok(None)};
        if !m.landed() || m.supply.selected_instance().is_none(){return Ok(None)}
        let Some(offset)=m.supply.drop_offset()else{return Ok(None)};
        if !world_pos.iter().all(|n|n.is_finite())||length(sub(world_pos,self.view.eye))>3.{return Ok(None)}
        let forward=unit(sub(self.view.look,self.view.eye))?;
        let root=self.walking.origin();
        // Positive Unity cameraUp pitches down; Unity Y at a held item is the player's body heading.
        let camera_up=-self.pitch.to_degrees();
        let fallback=add(world_pos,[0.,0.15,0.]);
        let outside_ship=!self.ship_presence.0;
        let start=if outside_ship && camera_up<56. {
            let from=add(root,[0.,0.4,0.]);
            let ahead=self.walking.drop_ray(from,forward,1.7,268438273)?.map_or(1.7,|(_,d,_)|(d-0.3).clamp(0.01,2.));
            add(from,mul(forward,ahead))
        }else if camera_up>56.{self.view.eye}else{fallback};
        let mut hit=self.walking.drop_ray(start,DOWN,80.,268437761)?;
        if hit.is_none() && outside_ship && camera_up<56.{hit=self.walking.drop_ray(fallback,DOWN,80.,268437761)?}
        // No guessed deck height or spawn into unverified void.
        let Some((point,_,_))=hit else{return Ok(None)};
        let target=add(point,[0.,0.04+offset,0.]);let inside=self.is_inside_factory();
        let TerminalMode::Mission(m)=&mut self.session else{return Ok(None)};
        let previous_gear=m.supply.pro_weight();let dropped=m.supply.drop_at_floor(world_pos,rotation,target,self.yaw.to_degrees(),inside);if dropped.is_some(){self.walking.carried_extra=(self.walking.carried_extra+m.supply.pro_weight()-previous_gear).max(0.);use lre_original_player_animator::Write;self.walking.pending_stance_writes.extend([Write::Bool("Grab",false),Write::Bool("cancelHolding",true),Write::Trigger("Throw")]);}Ok(dropped)
    }
    pub fn targeted_flashlight(&self) -> Option<usize> {
        if self.interact_open || self.ladder_active() {
            return None;
        }
        let TerminalMode::Mission(m) = &self.session else {
            return None;
        };
        let obstacle=self.current_interact_source().ok()?.map(|(_,d)|d);
        m.supply.flashlight_hit(
            self.is_inside_factory(),self.view.eye,
            sub(self.view.look, self.view.eye),
            self.walking.s.grab_distance,
            obstacle,
        )
    }
    pub fn interact_flashlight(&mut self) -> F<Option<u8>> {
        let Some(index) = self.targeted_flashlight() else {
            return Ok(None);
        };
        let TerminalMode::Mission(m) = &mut self.session else {
            return Ok(None);
        };
        if m.supply.available_slot().is_none() {
            return Ok(None);
        }
        let item = &m.supply.placements()[index];
        let mut world = item.world_position.map(|n| n as f32);
        // Original PlayerControllerB.BeginGrabObject separately linecasts to the object's
        // transform plus body-up *.16 on layer 30, ignoring triggers.
        world[1] += 0.16;
        if self.walking.line_blocked(self.view.eye, world, 1 << 30)? {
            return Ok(None);
        }
        let previous_gear=m.supply.pro_weight();let previous=m.supply.selected_instance();let slot = m.supply.grab_after_rays(index)?;
        if let Some(slot) = slot {
            self.walking.carried_extra+=m.supply.pro_weight()-previous_gear;
            let item=lre_original_player_animator::ItemAnimation::default();lre_original_player_animator::item_begin(item,|w|self.walking.pending_stance_writes.push(w));lre_original_player_animator::item_equip_slot(previous.map(|_|item),Some(item),|w|self.walking.pending_stance_writes.push(w));
            m.notice = if slot == 50 {
                "Р¤РѕРЅР°СЂСЊ РїРѕРґРѕР±СЂР°РЅ РІ СЃР»РѕС‚ РЅР° РїРѕСЏСЃРµ.".into()
            } else {
                format!("Р¤РѕРЅР°СЂСЊ РїРѕРґРѕР±СЂР°РЅ РІ СЃР»РѕС‚ {}.", slot + 1)
            };
        }
        Ok(slot)
    }
    pub fn ladder_active(&self) -> bool {
        matches!(&self.session,TerminalMode::Mission(m) if m.ladder.active())
    }
    pub fn active_exterior_ladder(&self) -> bool {
        matches!(&self.session, TerminalMode::Mission(m) if m.ladder.active_exterior_ladder())
    }
    pub fn source_ladder_stage(&self) -> LadderStage {
        match &self.session { TerminalMode::Mission(m)=>m.ladder.stage(), _=>LadderStage::Idle }
    }
    pub fn ladder_phase(&self) -> Option<String> {
        match &self.session {
            TerminalMode::Mission(m) => Some(format!("{:?}", m.ladder.stage())),
            _ => None,
        }
    }
    pub fn can_use_ladder(&self) -> bool {
        !self.interact_open
            && matches!(&self.session,TerminalMode::Mission(m) if m.landed()
            && m.ladder.can_tap(&self.walking,self.view.look).unwrap_or(false))
    }
    pub fn interact_ladder(&mut self) -> F<bool> {
        if !self.can_use_ladder() {
            return Ok(false);
        }
        let TerminalMode::Mission(m) = &mut self.session else {
            return Ok(false);
        };
        let out = m
            .ladder
            .tap(&mut self.walking, self.view.look, self.yaw, self.pitch)?;
        Ok(matches!(
            out,
            lre_original_ladder_port::PressKind::Started
                | lre_original_ladder_port::PressKind::Cancelled
        ))
    }
    pub fn landed_scene(&self) -> bool {
        matches!(&self.session,TerminalMode::Mission(m) if m.landed())
    }
    /// None before the original daylight clock starts or after the outdoor
    /// scene is really detached. Never substitutes a diagnostic weather.
    pub fn outdoor_source_light_clock(&self) -> Option<SourceDaylightClock> {
        match &self.session {
            TerminalMode::Mission(m) => m.current_daylight(),
            _ => None,
        }
    }

    pub fn crew_landing_clip_time(&self) -> Option<f32> {
        match &self.session {
            TerminalMode::Mission(m) => m.clip_time(),
            _ => None,
        }
    }
    #[cfg(feature="live-return")]
    pub fn campaign_save_notice(&self)->Option<String>{
        match &self.session {TerminalMode::Mission(m)=>m.return_lane.as_ref()?.paid.campaign_save_notice(),_=>None}
    }
    pub fn mission_notice(&self) -> Option<&str> {
        match &self.session {
            TerminalMode::Mission(m) => Some(&m.notice),
            _ => None,
        }
    }
    pub fn mission_state(&self) -> Option<Value> {
        match &self.session {
            TerminalMode::Mission(m) => Some(m.state_json()),
            _ => None,
        }
    }
    pub fn terminal_text(&self) -> &str {
        &self.screen.text
    }
    pub fn terminal_notice(&self) -> &str {
        &self.notice
    }
    pub fn media_terminal_node(&self) -> Option<(u64, &str)> {
        self.media_terminal_presented.as_ref().map(|(seq, id)| (*seq, id.as_str()))
    }
    pub fn last_terminal_action(&self) -> Option<&Value> {
        self.last.as_ref()
    }
    pub fn max_terminal_input(&self) -> usize {
        self.screen
            .current
            .as_deref()
            .and_then(|x| self.graph.nodes.get(x))
            .and_then(|n| usize::try_from(n.max).ok())
            .unwrap_or(0)
    }
    /// One physical key-down edge, never repeat or scripted motion.
    pub fn jump_in_progress(&self) -> bool {self.walking.jump_frame.is_some()}
    /// Signed vertical velocity used by the physical step; read before the next grounded reset.
    pub fn contact_vertical_speed(&self) -> f32 { self.walking.old_fall }
    pub fn press_jump(&mut self) -> bool {
        if self.local_player_dead() || self.interact_open || self.ladder_active() || self.session.locks_movement() {
            return false;
        }
        self.walking.begin_source_jump()
    }
    /// One authoritative set of original managed animator writes per simulation tick.
    pub fn gait_writes(&self) -> &[lre_original_player_animator::Write<'static>] {
        &self.walking.gait_writes
    }
    /// Called only by the native simulation owner after its local mod capability
    /// and command ordering have been validated. Never a foreign-pointer write.
    pub fn apply_authorized_mod_stamina(&mut self,meter:f32)->Result<(),String>{
        if !(0.0..=1.0).contains(&meter){return Err("invalid mod sprint meter".into())}
        self.walking.jump.meter=meter;Ok(())
    }
    pub fn gait_observation(&self) -> (bool, bool, f32, f32) {
        (self.walking.gait.walking && self.walking.accepted_horizontal > 1e-5,
         self.walking.gait.sprinting, self.walking.sprint_multiplier, self.walking.jump.meter)
    }
    pub fn tick(&mut self, input: Input) -> F<()> { self.tick_with_sprint(input, false) }
    pub fn tick_with_sprint(&mut self, input: Input, sprint_key: bool) -> F<()> {
        if self.local_player_dead(){self.walking.gait_writes.clear();self.walking.accepted_horizontal=0.;return Ok(())}
        self.apparatus.tick(DT);
        check(
            [
                input.forward,
                input.right,
                input.yaw_delta_deg,
                input.pitch_delta_deg,
            ]
            .into_iter()
            .all(f32::is_finite),
            "nonfinite input",
        )?;
        self.walking.gait_writes.clear();self.walking.gait_writes.append(&mut self.walking.pending_stance_writes);
        self.walking.accepted_horizontal = 0.;
        let ladder_stage = self.source_ladder_stage();
        let special = ladder_stage != LadderStage::Idle;
        // The original local Update suppresses ordinary walking for special animations,
        // but explicitly allows climbing input, including a signed/paused clip clock.
        let disabled = self.interact_open || self.session.locks_movement();
        let ceiling_blocks_uncrouch=self.walking.gait.crouching && sprint_key && self.walking.stand_ceiling()?;
        self.walking.gait.locomotion(lre_original_player_animator::LocomotionInput {
            ceiling_blocks_uncrouch,
            dt: DT, move_input: [input.right.clamp(-1.,1.),input.forward.clamp(-1.,1.)],
            sprint: if sprint_key {1.} else {0.}, disable_move: disabled,
            sprint_meter: self.walking.jump.meter, slope_modifier: self.walking.slope,
            jumping: self.walking.jump.jumping, terminal: self.interact_open,
            special, entering: ladder_stage == LadderStage::Entering,
            ladder: ladder_stage == LadderStage::Climbing, ..Default::default()
        }, |w| self.walking.gait_writes.push(w));
        if let TerminalMode::Mission(m) = &mut self.session {
            if m.ladder.active() {
                let view = m.ladder.advance(
                    &mut self.walking,
                    input.forward,
                    [input.yaw_delta_deg, input.pitch_delta_deg],
                    DT,
                )?;
                self.yaw = view.yaw;
                self.pitch = view.pitch;
                self.refresh_view()?;
                return Ok(());
            }
            m.ladder.schedule_idle(DT)?;
        }
        if !self.interact_open && !self.session.locks_movement() {
            self.yaw = (self.yaw + input.yaw_delta_deg.rem_euclid(360.).to_radians())
                .rem_euclid(std::f32::consts::TAU);
            self.pitch = (self.pitch + input.pitch_delta_deg.clamp(-180., 180.).to_radians())
                .clamp(-1.53589, 1.53589);
            let dir = [self.yaw.sin(), 0., self.yaw.cos()];
            self.walking.camera_horizontal = dir;
            let f = input.forward.clamp(-1., 1.);
            let r = input.right.clamp(-1., 1.);
            let analog = add(mul(dir, f), mul(cross(UP, dir), r));
            let intent = mul(analog, 1. / length(analog).max(1.));
            self.walking.tick(intent)?;
            self.refresh_view()?;
        }
        Ok(())
    }
    fn refresh_view(&mut self) -> F<()> {
        let eye = self.walking.eye();
        let c = self.pitch.cos();
        let direction = [self.yaw.sin() * c, self.pitch.sin(), self.yaw.cos() * c];
        #[cfg(feature = "live-return")]
        let (eye, direction) = match self.return_actor_basis() {
            Some((landed_root, transform)) => (
                transform.point(add(landed_root, sub(eye, self.walking.origin()))),
                transform.direction(direction),
            ),
            None => (eye, direction),
        };
        self.view.eye = eye;
        self.view.look = add(eye, direction);
        self.view.terminal_open = self.interact_open;
        self.view.can_use_terminal = !self.interact_open
            && self.session.terminal_enabled()
            && self.walking.pick_terminal(self.view.look)?.is_some();
        Ok(())
    }
    pub fn interact(&mut self) -> F<bool> {
        if self.local_player_dead(){return Ok(false)}
        if self.interact_open {
            self.close_terminal();
            return Ok(false);
        }
        self.refresh_view()?;
        if !self.view.can_use_terminal {
            return Ok(false);
        }
        #[cfg(feature="live-return")]
        if let TerminalMode::Mission(m)=&mut self.session {
            if m.return_lane.as_ref().is_some_and(|r|r.stable()) {
                // The actual original terminal ray is already confirmed above.
                let mut door=MainEntrance::load(&m.root_path_for_resume())?;
                door.override_seed=self.main_entrance.as_ref().and_then(|d|d.override_seed);
                m.resume_from_terminal(&mut self.walking)?;
                self.main_entrance=Some(door); self.used_session=false;
            }
        }

        let id = self
            .graph
            .entrance(self.used, self.used_session)
            .to_string();
        self.load_node(&id)?;
        self.used_session = true;
        self.interact_open = true;
        self.walking.force = [0.; 3];
        self.refresh_view()?;
        Ok(true)
    }
    pub fn close_terminal(&mut self) {
        self.interact_open = false;
        self.view.terminal_open = false;
        self.view.can_use_terminal = false;
        self.notice.clear();
    }
    fn context(&self) -> Context {
        // These are actual local round state values. Unimplemented dynamic data remains unavailable,
        // rather than being invented; the logical display renderer reports withheld placeholders.
        Context {
            items: Some(Stock {
                articles: self.graph.items.clone(),
                sales: vec![100; self.graph.items.len()],
            }),
            vehicles: Some(Stock {
                articles: self.graph.vehicles.clone(),
                sales: vec![100; self.graph.vehicles.len()],
            }),
            on_route: Some(self.session.ordered() as i32),
            credits: Some(self.session.credits()),
            amount: Some(self.session.amount()),
            cost: self.cost,
            buying_rate: Some(self.session.buying_rate()),
            day: self.day.clone(),
            in_ship_phase: Some(self.session.in_orbit()),
            ..Default::default()
        }
    }
    fn load_node(&mut self, id: &str) -> F<()> {
        let context = self.context();
        let result = self.screen.load(&self.graph, &context, id)?;
        self.session.present(id)?;
        let seq = self.media_terminal_presented.as_ref().map_or(1, |(n, _)| n.saturating_add(1));
        self.media_terminal_presented = Some((seq, id.to_owned()));
        if result.effect_event.as_deref() == Some("setUpTerminal") {
            self.used = true;
        }
        self.notice = if result.withheld.is_empty() {
            String::new()
        } else {
            format!("РќРµРґРѕСЃС‚СѓРїРЅС‹ РґР°РЅРЅС‹Рµ СЃС†РµРЅС‹: {}", result.withheld.join(", "))
        };
        Ok(())
    }
    pub fn submit(&mut self, text: &str) -> F<()> {
        check(self.interact_open, "С‚РµСЂРјРёРЅР°Р» РЅРµ РѕС‚РєСЂС‹С‚")?;
        if text.is_empty() {
            return Ok(());
        }
        check(
            !text.contains(['\n', '\r', '\0']),
            "Enter РѕС‚РїСЂР°РІР»СЏРµС‚ РѕРґРЅСѓ СЃС‚СЂРѕРєСѓ",
        )?;
        let len = text.encode_utf16().count();
        if len > self.max_terminal_input() {
            return Err("РїСЂРµРІС‹С€РµРЅР° РґР»РёРЅР° РєРѕРјР°РЅРґС‹ РёСЃС…РѕРґРЅРѕРіРѕ С‚РµСЂРјРёРЅР°Р»Р°".into());
        }
        let prev = self
            .screen
            .current
            .as_deref()
            .ok_or("С‚РµСЂРјРёРЅР°Р» РЅРµ Р·Р°РіСЂСѓР·РёР» РЅР°С‡Р°Р»СЊРЅС‹Р№ СЌРєСЂР°РЅ")?;
        let n = &self.graph.nodes[prev];
        if n.accept_anything {
            let next = n
                .options
                .first()
                .and_then(Option::as_ref)
                .ok_or("original onboarding node is missing its next screen")?
                .clone();
            return self.load_node(&next);
        }
        let canonical=lre_original_terminal::localized::normalize(text);
        let result = match self.session.dispatch(&canonical) {
            Ok(x) => x,
            Err(e) if e == "command did not resolve to a node" => {
                self.notice.clear();
                return Ok(());
            }
            Err(e) => {
                self.notice = e;
                return Ok(());
            }
        };
        self.present_terminal_action(result)
    }
    fn present_terminal_action(&mut self, result: Value) -> F<()> {
        let node = result["loadedNode"]
            .as_str()
            .ok_or("terminal action missing real text node")?
            .to_owned();
        let event = &result["event"];
        if let Some(price) = event["cost"].as_i64().and_then(|x| i32::try_from(x).ok()) {
            self.cost = Some(price);
        }
        // The original confirmation page still uses cost/quantity values from the actual confirmed transaction.
        if event["type"] == "itemsQueued" {
            let before = result["before"]["credits"]
                .as_i64()
                .ok_or("missing pre-purchase credits")?;
            let after = result["after"]["credits"]
                .as_i64()
                .ok_or("missing post-purchase credits")?;
            self.cost = Some(i32::try_from(before - after)?);
        }
        self.load_node(&node)?;
        if event["type"] == "travelRequest" {
            self.notice =
                "Р—Р°РїСЂРѕСЃ РјР°СЂС€СЂСѓС‚Р° РїСЂРёРЅСЏС‚. Р¤РёР·РёС‡РµСЃРєРёР№ РїРµСЂРµР»С‘С‚ Рё РїРѕСЃР°РґРєР° РµС‰С‘ РЅРµ РїРѕРґРєР»СЋС‡РµРЅС‹.".into();
        }
        self.last = Some(result);
        Ok(())
    }
}
#[cfg(windows)]
fn weekday() -> Option<String> {
    #[repr(C)]
    struct SystemTime {
        year: u16,
        month: u16,
        weekday: u16,
        day: u16,
        hour: u16,
        minute: u16,
        second: u16,
        millis: u16,
    }
    #[link(name = "kernel32")]
    extern "system" {
        fn GetLocalTime(out: *mut SystemTime);
    }
    let mut t = SystemTime {
        year: 0,
        month: 0,
        weekday: 0,
        day: 0,
        hour: 0,
        minute: 0,
        second: 0,
        millis: 0,
    };
    // Win32 writes one SYSTEMTIME into a correctly aligned and sized local record.
    unsafe { GetLocalTime(&mut t) };
    [
        "Sunday",
        "Monday",
        "Tuesday",
        "Wednesday",
        "Thursday",
        "Friday",
        "Saturday",
    ]
    .get(t.weekday as usize)
    .map(|d| d.to_string())
}
#[cfg(not(windows))]
fn weekday() -> Option<String> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn shift_and_walk_share_source_controller_velocity_and_energy() -> F<()> {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
        let mut a=LiveShip::load(root)?;
        let mut b=LiveShip::load(root)?;
        let input=Input{forward:1.,..Default::default()};
        let origin=a.view().eye;
        let replay=crate::source::json_file(&root.join("ship-walk/private-output/walk-report.json"))?;
        let tgt=&replay["frames"].as_array().unwrap().last().unwrap()["look"];
        let dvx=tgt[0].as_f64().unwrap() as f32 - origin[0];
        let dvz=tgt[2].as_f64().unwrap() as f32 - origin[2];
        let turn=Input{yaw_delta_deg:(dvx.atan2(dvz)-a.yaw).to_degrees(),..Default::default()};
        a.tick(turn)?; b.tick(turn)?;
        for _ in 0..21 {a.tick_with_sprint(input,true)?; b.tick(input)?;}
        let (moving, sprinting, scale, meter)=a.gait_observation();
        assert!(moving && sprinting && scale>1.2 && meter<1.,"gait moving={moving} sprint={sprinting} factor={scale} meter={meter}");
        assert!(!b.gait_observation().1 && b.gait_observation().2==1.);
        let da=length(sub(a.view().eye,origin));let db=length(sub(b.view().eye,origin));
        assert!(da>db+0.02,"accepted run distance {da} / walk {db}");
        for _ in 0..6 { a.tick_with_sprint(Input::default(),true)?; }
        assert!(!a.gait_observation().0 && !a.gait_observation().1 && a.gait_observation().3>meter);
        Ok(())
    }
    // Mid-route witness only: the initial bridge pose comes from the earlier ladder traversal.
    // From there every frame below uses the normal LiveShip movement path; no pose is injected again.
    #[test]
    fn original_bridge_space_to_factory_ray() -> F<()> {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let mut s = LiveShip::load_mission(&root)?;
        let witness = source::json_file(&root.join("dungeon-port/private/bridge-to-factory-entrance.json"))?;
        assert_eq!(witness["start_support"], "level4:4255");
        let world = ShipCollision::load_experimentation(root.join("assets/experimentation-world-fixture/collision-manifest.json"))?;
        s.walking.center = serde_json::from_value(witness["start"].clone())?;
        s.walking.attach_outdoor(world)?;
        assert_eq!(s.current_floor_source(), Some("level4:4255"));
        let start = s.walking.center;
        let mut jumps = 0;
        let mut peak = start[1];
        for i in 0..220 {
            if jumps < 3 && s.press_jump() {
                jumps += 1;
                assert!(!s.press_jump(), "second edge during an active jump");
            }
            s.tick(Input {
                forward: 1., yaw_delta_deg: if i == 0 {-90. - s.yaw.to_degrees()} else {0.},
                ..Default::default()
            })?;
            peak = peak.max(s.walking.center[1]);
        }
        println!("original bridge prefix: {:?}, floor {:?}, jumps {jumps}, peak {peak:.3}", s.walking.center, s.current_floor_source());
        assert_eq!(jumps, 3);
        assert!(peak > start[1] + 0.6);
        assert_eq!(s.current_floor_source(), Some("level4:4325"));
        let ways: Vec<Vec3> = serde_json::from_value(witness["waypoints"].clone())?;
        for way in ways {
            for _ in 0..800 {
                let d = sub(way, s.walking.center);
                let dist = d[0].hypot(d[2]);
                if dist < 0.15 { break; }
                let angle = d[0].atan2(d[2]).to_degrees() - s.yaw.to_degrees();
                s.tick(Input { forward: (dist*4.).min(1.), yaw_delta_deg: angle, ..Default::default() })?;
            }
        }
        for _ in 0..18 { s.tick(Input::default())?; }
        let terrain = &s.walking.outdoor.as_ref().unwrap().0;
        let bounds = terrain.world_bounds("level4:4525").ok_or("missing source entrance")?;
        let mid = mul(add(bounds[0],bounds[1]),0.5);
        let direction = unit(sub(mid,s.view().eye))?;
        let turn = direction[0].atan2(direction[2]).to_degrees() - s.yaw.to_degrees();
        let incline = direction[1].asin().to_degrees() - s.pitch.to_degrees();
        s.tick(Input { yaw_delta_deg: turn, pitch_delta_deg: incline, ..Default::default() })?;
        let hit = s.walking.interact_ray(s.view().look)?.ok_or("no foreground under source camera")?;
        println!("original bridge --> ordinary controller eye {:?}, nearest {} at {:.3} m floor {:?}", s.view().eye, hit.source.collider_id,hit.distance_m,s.current_floor_source());
        assert_eq!(s.current_floor_source(), Some("level4:4286"));
        assert_eq!(hit.source.collider_id, "level4:4525");
        assert!(hit.distance_m <= s.walking.s.grab_distance);
        let mut door = s.main_entrance.take().unwrap();
        let mut inventory=crate::flashlight_inventory::HeldFlashlights::default();
        let start = s.player_body_pose();
        for _ in 0..45 {
            let view=s.view();door.tick(&mut s.walking,view,&mut s.yaw,true,DT,false,&mut inventory)?;
            assert!(!door.notice.contains("blocked"));
        }
        let view=s.view();door.tick(&mut s.walking,view,&mut s.yaw,false,DT,false,&mut inventory)?;
        assert_eq!(door.notice,"Enter: hold [E]");
        let mut blocked_frame = None;
        for i in 1..=94 {
            s.tick(Input::default())?;
            let view=s.view();door.tick(&mut s.walking,view,&mut s.yaw,true,DT,false,&mut inventory)?;
            if door.notice == "The entrance appears to be blocked." { blocked_frame=Some(i); break; }
        }
        assert!(matches!(blocked_frame,Some(90..=92)), "source hold complete on {blocked_frame:?}");
        assert_eq!(s.player_body_pose(),start);
        println!("released half-hold canceled; original missing-counterpart outcome {:02?}; no scene switch or teleport",blocked_frame);
        Ok(())
    }

    #[test]
    fn live_input_reaches_and_uses_original_terminal() -> F<()> {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let mut world = LiveShip::load(&root)?;
        assert!(!world.interact()?);
        assert!(world.submit("buy flashlight 2").is_err());
        let origin = world.view().eye;
        let target = world
            .walking
            .s
            .world
            .source(&world.walking.s.keyboard)
            .ok_or("no real keyboard")?
            .0
            .box_center()
            .ok_or("not a box")?;
        for _ in 0..12 {
            world.tick(Input::default())?;
        }
        for _ in 0..130 {
            let delta = sub(target, world.view().eye);
            let yaw = delta[0].atan2(delta[2]);
            let pitch = delta[1].atan2(
                [delta[0], 0., delta[2]]
                    .into_iter()
                    .map(|x| x * x)
                    .sum::<f32>()
                    .sqrt(),
            );
            world.tick(Input {
                yaw_delta_deg: (yaw - world.yaw).to_degrees(),
                pitch_delta_deg: (pitch - world.pitch).to_degrees(),
                forward: 1.,
                ..Default::default()
            })?;
            if world.view().can_use_terminal {
                break;
            }
        }
        assert!(length(sub(origin, world.view().eye)) > 2.);
        assert!(world.interact()?);
        assert!(world.terminal_text().contains("favorite animal"));
        let pos = world.view().eye;
        world.tick(Input {
            forward: 1.,
            ..Default::default()
        })?;
        assert_eq!(world.view().eye, pos);
        world.submit("otter")?;
        assert!(world.terminal_text().contains("team dynamic"));
        world.submit("Navigator")?;
        world.submit("help")?;
        assert!(world.terminal_text().contains(">MOONS"));
        world.submit("store")?;
        assert!(world.terminal_text().contains("Flashlight"));
        assert!(world.terminal_text().contains("Cruiser"));
        world.submit("buy cruiser")?;
        assert_eq!(
            world.last_terminal_action().unwrap()["event"]["reason"],
            "TooExpensive"
        );
        world.submit("buy flashlight 2")?;
        assert_eq!(world.credits(), 60);
        assert!(world.terminal_text().contains("$30"));
        world.submit("confirm")?;
        assert_eq!(world.ordered_count(), 2);
        assert_eq!(world.credits(), 30);
        let (seq, node) = world.media_terminal_node().unwrap();
        assert_eq!(node, "sharedassets3.assets:34816");
        assert!(world.submit("\n").is_err());
        assert_eq!(world.media_terminal_node(), Some((seq, "sharedassets3.assets:34816")));
        world.close_terminal();
        assert!(!world.view().terminal_open);
        assert!(world.interact()?);
        assert!(!world.terminal_text().contains("favorite animal"));
        world.submit("route adamance")?;
        world.submit("confirm")?;
        assert_eq!(world.last_terminal_action().unwrap()["event"]["level"], 5);
        assert!(!world.terminal_notice().is_empty());
        Ok(())
    }

    fn steer(world: &mut LiveShip, target: Vec3, forward: f32) -> F<()> {
        let delta = sub(target, world.view().eye);
        let yaw = delta[0].atan2(delta[2]);
        let pitch = delta[1].atan2((delta[0] * delta[0] + delta[2] * delta[2]).sqrt());
        world.tick(Input {
            yaw_delta_deg: (yaw - world.yaw).to_degrees(),
            pitch_delta_deg: (pitch - world.pitch).to_degrees(),
            forward,
            ..Default::default()
        })
    }

    #[test]
    fn smart_cart_uses_live_keyboard_and_physical_delivery_guard() -> F<()> {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let mut world = LiveShip::load_mission(&root)?;
        assert!(!world.smart_ready());
        assert!(world.smart_checkout(&[(1, 1, 15)]).is_err());
        let keyboard = world.walking.s.world.source(&world.walking.s.keyboard)
            .ok_or("missing keyboard")?.0.box_center().ok_or("missing keyboard collider")?;
        for _ in 0..12 {
            world.tick(Input::default())?;
            world.mission_tick(DT, false)?;
        }
        for _ in 0..150 {
            steer(&mut world, keyboard, 1.)?;
            world.mission_tick(DT, false)?;
            if world.view().can_use_terminal { break }
        }
        assert!(world.interact()?);
        assert!(!world.smart_ready());
        assert!(!world.smart_unknown("xyzzy"));
        assert!(world.smart_route(0, 0).is_err());
        world.submit("otter")?;
        assert!(!world.smart_ready());
        world.submit("Navigator")?;
        assert!(world.smart_ready());
        assert!(!world.smart_pending());
        assert!(world.smart_unknown("xyzzy"));
        for text in ["", "store", "buy", "route", "route xyzzy", "buy flashlight 2",
                     "help", "confirm", "deny", "buy 999999999999999", "xyzzy\n"] {
            assert!(!world.smart_unknown(text), "{text}");
        }
        let items = world.smart_items();
        let moons = world.smart_moons();
        assert_eq!(items.len(), 15);
        assert_eq!((items[1].name.as_str(), items[1].price), ("Flashlight", 15));
        assert_eq!(items.iter().filter(|r| r.available).map(|r| r.id).collect::<Vec<_>>(), [1], "{items:?}");
        assert_eq!(moons.len(), 13);
        assert!(moons[0].available && !moons[1].available && moons[3].available, "{moons:?}");
        assert_eq!(moons[6].price, 550);
        assert!(!moons[6].available);
        assert!(!moons[11].available);
        world.submit("buy flashlight")?;
        assert!(world.smart_pending());
        assert!(!world.smart_unknown("xyzzy"));
        assert!(world.smart_checkout(&[(1, 1, 15)]).is_err());
        assert!(world.smart_route(0, 0).is_err());
        world.submit("deny")?;
        assert!(!world.smart_pending());
        let before = world.mission_state().unwrap();
        let screen = world.terminal_text().to_owned();
        assert!(world.smart_checkout(&[(1, 1, 15), (0, 1, 10)]).is_err());
        assert!(world.smart_checkout(&[(1, 1, 15), (1, 1, 14)]).is_err());
        assert!(world.smart_route(1, 0).is_err());
        assert!(world.smart_route(0, 1).is_err());
        assert_eq!(world.mission_state().unwrap(), before);
        assert_eq!(world.terminal_text(), screen);
        world.smart_checkout(&[(1, 1, 15), (1, 1, 15)])?;
        assert_eq!((world.credits(), world.ordered_count()), (30, 2));
        assert!(!world.smart_moons()[3].available);
        assert!(world.smart_route(3, 0).is_err());
        assert!(world.smart_checkout(&[(1, 3, 15)]).is_err());
        assert_eq!((world.credits(), world.ordered_count()), (30, 2));
        world.smart_route(0, 0)?;
        assert_eq!(world.last_terminal_action().unwrap()["event"],
            json!({"type":"travelRequest", "level":0, "credits":30}));
        assert!(world.smart_route(0, 0).is_err());
        assert!(world.smart_checkout(&[(1, 1, 15)]).is_err());
        assert_eq!((world.credits(), world.ordered_count()), (30, 2));
        world.close_terminal();
        assert!(!world.smart_ready());
        Ok(())
    }

    #[test]
    fn original_lever_hold_loads_adjoins_and_retains_landed_capsule_and_paid_balance() -> F<()> {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let mut world = LiveShip::load_mission(&root)?;
        let keyboard = world
            .walking
            .s
            .world
            .source(&world.walking.s.keyboard)
            .ok_or("no verified original keyboard")?
            .0
            .box_center()
            .ok_or("keyboard is not a box")?;
        for _ in 0..12 {
            world.tick(Input::default())?;
            world.mission_tick(DT, false)?;
        }
        for _ in 0..150 {
            steer(&mut world, keyboard, 1.)?;
            world.mission_tick(DT, false)?;
            if world.view().can_use_terminal {
                break;
            }
        }
        assert!(
            world.interact()?,
            "walked original keyboard is out of reach"
        );
        for input in [
            "otter",
            "Navigator",
            "buy flashlight 2",
            "confirm",
            "route experimentation",
            "confirm",
        ] {
            world.submit(input)?;
        }
        assert_eq!(world.credits(), 30);
        assert_eq!(world.ordered_count(), 2);
        assert_eq!(
            world.last_terminal_action().unwrap()["event"],
            json!({"type":"travelRequest","level":0,"credits":30})
        );
        world.close_terminal();
        let lever = world
            .walking
            .s
            .world
            .source("level3:4268")
            .ok_or("missing original lever")?
            .0
            .box_center()
            .ok_or("lever is not a box")?;
        // Steer around the original terminal cabinet/inside mesh into the central aisle.
        println!("After terminal eye {:?}", world.view().eye);
        let mut max_step_rise = 0.0f32;
        let aisle = [world.view().eye[0], world.view().eye[1], -14.4];
        for _ in 0..115 {
            if (world.view().eye[2] - aisle[2]).abs() < 0.2 {
                break;
            }
            steer(&mut world, aisle, 0.7)?;
            max_step_rise = max_step_rise.max(world.last_walk_step_rise());
            world.mission_tick(DT, false)?;
        }
        println!("Aisle eye {:?}", world.view().eye);
        assert!(
            max_step_rise > 0.001 && max_step_rise < 0.035,
            "original trim should require a small swept rise, measured {max_step_rise:.6} m"
        );

        let ledge = [8.1, world.view().eye[1], -14.4];
        for _ in 0..115 {
            let at = world.view().eye;
            if (at[0] - ledge[0]).abs() < 0.24 {
                break;
            }
            steer(&mut world, ledge, 0.7)?;
            world.mission_tick(DT, false)?;
        }
        println!("At lever approach eye {:?}", world.view().eye);
        for _ in 0..200 {
            steer(&mut world, lever, 0.8)?;
            world.mission_tick(DT, false)?;
            if world.can_use_lever() {
                break;
            }
        }
        assert!(
            world.can_use_lever(),
            "physical walk could not reach original lever ray: position {:?} wall {:?}",
            world.view().eye,
            world.walking.wall
        );
        assert!(world.mission_state().unwrap()["phase"] == "RouteApplied");
        for _ in 0..30 {
            world.mission_tick(DT, true)?;
        }
        world.mission_tick(DT, false)?;
        for _ in 0..14 {
            world.mission_tick(DT, true)?;
        }
        assert!(
            world.mission_state().unwrap()["phase"] == "RouteApplied",
            "released lever hold carried over across the current interaction"
        );
        for _ in 0..250 {
            world.mission_tick(DT, true)?;
            if world.arrival_request().is_some() {
                break;
            }
        }
        let req = world
            .arrival_request()
            .ok_or("original hold did not emit arrival request")?
            .clone();
        assert_eq!(req.destination.serialized_scene, "level4");
        assert!(!world.landed_scene());
        let crew_before = world.walking.center;
        let eye_before = world.view().eye;
        let mut wrong = req.destination.clone();
        wrong.serialized_scene = "level5".into();
        assert!(world.renderer_scene_ready(&wrong).is_err());
        assert_eq!(world.mission_state().unwrap()["phase"], "CrewLoadRequested");
        world.renderer_scene_ready(&req.destination)?;
        assert!(world.renderer_scene_ready(&req.destination).is_err());

        let mut saw_clip = false;
        let mut opened_at = None;
        for _ in 0..1550 {
            world.mission_tick(DT, false)?;
            saw_clip |= world.crew_landing_clip_time().is_some_and(|x| x > 0.);
            let f = world
                .door_collision_frame()
                .expect("verified render/physics door frame");
            if opened_at.is_none() && f.source_clip == "sharedassets3.assets:1272" {
                assert_eq!(f.sampled_seconds, 0.);
                opened_at = world.crew_landing_clip_time();
            }
            if world.landed_scene() {
                break;
            }
        }
        assert!(
            saw_clip && world.landed_scene(),
            "nominal original timeline did not complete"
        );
        let opened_at = opened_at.expect("door did not receive bound landing coroutine command");
        assert!(
            (1.05..1.15).contains(&opened_at),
            "OpenShip delay mismatch: {opened_at}"
        );
        let f = world.door_collision_frame().expect("finished door frame");
        assert_eq!(f.source_clip, "sharedassets3.assets:1272");
        assert!((f.sampled_seconds - 0.6833333373069763).abs() < 0.001);
        assert!(world.mission_state().unwrap()["hangarDoorLogicallyOpen"] == true);
        assert_eq!(world.walking.center, crew_before);
        assert_eq!(world.view().eye, eye_before);
        assert_eq!(
            world.walking.outdoor.as_ref().unwrap().0.source_scene,
            "level4"
        );
        assert_eq!(world.credits(), 30);
        assert_eq!(world.ordered_count(), 2);
        let landed_eye = world.view().eye;
        for _ in 0..12 {
            world.tick(Input {
                forward: -0.35,
                ..Default::default()
            })?;
            world.mission_tick(DT, false)?;
        }
        assert!(
            length(sub(world.view().eye, landed_eye)) > 0.02,
            "retained capsule could not move on landed ship"
        );
        println!(
            "Original lever {:?}; retained eye {:?} at landed; moved to {:?}; status={}",
            lever,
            eye_before,
            world.view().eye,
            world.mission_state().unwrap()
        );
        Ok(())
    }
}

#[cfg(all(test, feature = "live-return"))]
mod original_return_native_test {
    use super::*;
    use lre_original_mission_session::departure::ReturnPhase;
    fn steer(ship: &mut LiveShip, target: Vec3, velocity: f32) -> F<()> {
        let d = sub(target, ship.view().eye);
        let y = d[0].atan2(d[2]);
        let p = d[1].atan2((d[0] * d[0] + d[2] * d[2]).sqrt());
        ship.tick(Input {
            yaw_delta_deg: (y - ship.yaw).to_degrees(),
            pitch_delta_deg: (p - ship.pitch).to_degrees(),
            forward: velocity,
            ..Default::default()
        })?;
        ship.mission_tick(DT, false)
    }
    #[test]
    fn original_return_carries_grounded_crew_and_requires_matching_actual_world_detach() -> F<()> {
        let project = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let mut ship = LiveShip::load_mission_with_return(&project)?;
        assert!(ship.outdoor_source_light_clock().is_none());
        let keyboard = ship
            .walking
            .s
            .world
            .source(&ship.walking.s.keyboard)
            .ok_or("missing source terminal")?
            .0
            .box_center()
            .ok_or("terminal not a box")?;
        let lever = ship
            .walking
            .s
            .world
            .source("level3:4268")
            .ok_or("missing source lever")?
            .0
            .box_center()
            .ok_or("lever not a box")?;
        for _ in 0..12 {
            ship.tick(Input::default())?;
            ship.mission_tick(DT, false)?;
        }
        for _ in 0..150 {
            steer(&mut ship, keyboard, 1.)?;
            if ship.view().can_use_terminal {
                break;
            }
        }
        assert!(ship.interact()?);
        for cmd in [
            "otter",
            "Navigator",
            "buy flashlight 2",
            "confirm",
            "route experimentation",
            "confirm",
        ] {
            ship.submit(cmd)?;
        }
        ship.close_terminal();
        let aisle = [ship.view().eye[0], ship.view().eye[1], -14.4];
        for _ in 0..115 {
            if (ship.view().eye[2] - aisle[2]).abs() < 0.2 {
                break;
            }
            steer(&mut ship, aisle, 0.7)?;
        }
        let ledge = [8.1, ship.view().eye[1], -14.4];
        for _ in 0..115 {
            if (ship.view().eye[0] - ledge[0]).abs() < 0.24 {
                break;
            }
            steer(&mut ship, ledge, 0.7)?;
        }
        for _ in 0..200 {
            steer(&mut ship, lever, 0.8)?;
            if ship.can_use_lever() {
                break;
            }
        }
        assert!(ship.can_use_lever());
        for _ in 0..250 {
            ship.mission_tick(DT, true)?;
            if ship.arrival_request().is_some() {
                break;
            }
        }
        let destination = ship
            .arrival_request()
            .ok_or("no real native scene arrival request")?
            .destination
            .clone();
        ship.renderer_scene_ready(&destination)?;
        assert!(ship.outdoor_source_light_clock().is_none());
        let mut saw_intro = false;
        for _ in 0..500 {
            ship.mission_tick(0.05, false)?;
            saw_intro |= ship.planet_intro_elapsed() == Some(0.);
            if ship.landed_scene() {
                break;
            }
        }
        assert!(ship.landed_scene() && saw_intro);
        let landing_light = ship
            .outdoor_source_light_clock()
            .expect("active original TimeOfDay");
        steer(&mut ship,lever,0.)?;
        assert!(
            ship.can_use_lever(),
            "actual lever and source boarding bounds require a grounded actor"
        );
        let mut eye = ship.view().eye;
        for _ in 0..8 {
            ship.mission_tick(0.05, true)?;
        }
        assert!(ship.return_phase().is_none());
        ship.mission_tick(0.05, false)?;
        for _ in 0..15 {
            ship.mission_tick(0.05, true)?;
        }
        assert_eq!(
            ship.return_phase(),
            Some(ReturnPhase::DepartureLeverSpecial)
        );
        let anchor=match &ship.session{TerminalMode::Mission(m)=>m.lever_pose.map(|p|p.anchor()),_=>None};
        if let Some(anchor)=anchor {
            assert!(length(sub(ship.player_body_pose().0,anchor))<0.005);
        }else{
            assert_eq!(ship.view().eye,eye);
        }
        let mut highest = 0.0_f32;
        let mut actual_source_ascent = false;
        let mut source_camera_roll = false;
        let mut actual_orbit_idle = false;
        for _ in 0..420 {
            let was_special=ship.lever_animation_active();
            ship.mission_tick(0.05, false)?;
            if was_special && !ship.lever_animation_active() {eye=ship.view().eye;}
            if let Some(frame) = ship.return_hull_frame() {
                if frame.clip_source_id == "sharedassets3.assets:1298" {
                    highest = highest.max(ship.view().eye[1]);
                    actual_source_ascent |= frame.time_s > 7.;
                    let transform = frame.boarded_transport()?;
                    let target = transform.point(eye);
                    for i in 0..3 {
                        assert!((ship.view().eye[i] - target[i]).abs() < 0.00005);
                    }
                    let up = ship.return_camera_up().expect("carried original camera up");
                    assert_eq!(up, transform.direction(UP));
                    source_camera_roll |= (up[0].abs() + up[2].abs()) > 0.001;
                    assert!(ship.on_ground());
                }
                if frame.clip_source_id == "sharedassets3.assets:1297" {
                    actual_orbit_idle = true;
                }
            }
            if ship.return_scene_detach_request().is_some() {
                break;
            }
        }
        assert!(
            actual_source_ascent && source_camera_roll && actual_orbit_idle && highest > 40.,
            "did not see genuine source world ascent and idle"
        );
        assert_eq!(
            ship.walking.outdoor.as_ref().unwrap().0.source_scene,
            "level4"
        );
        assert!(ship.stable_orbit_checkpoint().is_none());
        assert!(ship
            .outdoor_source_light_clock()
            .is_some_and(|c| c.global_time > landing_light.global_time));
        let request = ship
            .return_scene_detach_request()
            .ok_or("no source scene detach request")?
            .clone();
        assert_eq!(request.destination, destination);
        let mut wrong = request.clone();
        wrong.nonce += 1;
        assert!(ship.acknowledge_return_scene_detached(&wrong).is_err());
        assert!(ship.walking.outdoor.is_some());
        // The native isolated test observes the request through the public
        // handoff. The next renderer lane must provide the real GPU detach.
        ship.acknowledge_return_scene_detached(&request)?;
        assert!(ship.outdoor_source_light_clock().is_none());
        assert!(ship.walking.outdoor.is_none());
        assert!(ship.acknowledge_return_scene_detached(&request).is_err());
        for _ in 0..500 {
            ship.mission_tick(0.05, false)?;
            if ship.stable_orbit_checkpoint().is_some() {
                break;
            }
        }
        let stable = ship
            .stable_orbit_checkpoint()
            .ok_or("native return did not reach actual stable source boundary")?;
        assert_eq!(
            (stable.destination(), stable.quota().credits),
            (&destination, 30)
        );
        assert!(!ship.landed_scene());
        assert_eq!(ship.return_phase(), Some(ReturnPhase::StableOrbit));
        for i in 0..3 {
            assert!((ship.view().eye[i] - eye[i]).abs() < 0.0001);
        }
        let base_delta=ship.return_hull_frame().ok_or("no saved hull frame")?.translation_since_landed()?.map(|v|v as f32);
        let terminal_now=add(keyboard,base_delta);
        for _ in 0..8 {ship.tick(Input::default())?;ship.mission_tick(DT,false)?;}
        for _ in 0..260 {steer(&mut ship,terminal_now,0.7)?;if ship.view().can_use_terminal {break}}
        assert!(ship.view().can_use_terminal, "returned terminal not reachable: eye={:?},target={:?}, floor={:?}",ship.view().eye,terminal_now,ship.current_floor_source());
        let before=ship.player_body_pose().0;let quota_before=ship.stable_orbit_checkpoint().unwrap().quota();
        assert!(ship.interact()?);
        assert!(ship.return_phase().is_none());
        let after=ship.player_body_pose().0;
        assert!(length(sub(sub(before,base_delta),after))<0.001);
        assert_eq!(ship.credits(),quota_before.credits);
        ship.submit("moons")?;ship.close_terminal();
        for _ in 0..150 {
            let aisle=[ship.view().eye[0],ship.view().eye[1],-14.4];
            if (ship.view().eye[2]-aisle[2]).abs()<0.2 {break}
            steer(&mut ship,aisle,0.7)?;
        }
        for _ in 0..150 {
            let ledge=[8.1,ship.view().eye[1],-14.4];
            if (ship.view().eye[0]-ledge[0]).abs()<0.24 {break}
            steer(&mut ship,ledge,0.7)?;
        }
        for _ in 0..200 {steer(&mut ship,lever,0.8)?;if ship.can_use_lever(){break}}
        assert!(ship.can_use_lever(),"day 2 lever not available; eye={:?}",ship.view().eye);
        for _ in 0..600 {ship.mission_tick(DT,true)?;if ship.arrival_request().is_some(){break}}
        let req=ship.arrival_request().ok_or("day 2 no actual additive request")?.destination.clone();
        assert_eq!(req,destination);ship.renderer_scene_ready(&req)?;
        for _ in 0..3600 {ship.mission_tick(DT,false)?;if ship.landed_scene(){break}}
        assert!(ship.landed_scene() && ship.walking.outdoor.is_some());
        assert_eq!(ship.credits(),quota_before.credits);
        eprintln!("Day 2: real terminal, preserved credits {}, lever, attached {}, eye {:?}",ship.credits(),req.serialized_scene,ship.view().eye);

        Ok(())
    }
}
impl LiveShip {
    /// Returns only controller inputs. Never writes the live actor, inventory, or the simulation.
    pub fn qa_factory_obstacle_inputs(&self,goals:&[[f32;3]])->Option<(usize,Vec<([f32;3],usize,bool)>)>{
        if std::env::var("LRE_QA_APPARATUS_WALK").as_deref()!=Ok("1")||!self.is_inside_factory()||goals.is_empty()||goals.len()>7{return None}
        crate::factory_walk_steering::corner(&self.walking,goals)
    }
}
