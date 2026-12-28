//! Joins original asset-backed runtime fragments without changing the shipped client.
//! Explicit authored callback replay; no scene, prefab, input, Unity netcode or physics runs.
use lre_original_interactions::trigger::{Actor, Interaction, Trigger};
use lre_original_mission_flow::{
    dropship::{Dropship, Launch, OpenCommand, Orders, TickEvents},
    landing::{CrewShip, Lever, LeverAnimation, StartCommand, StartInput},
};
pub use lre_original_runtime::quota::Quota;
use lre_original_runtime::quota::{Clock,Tick};
use serde::Serialize;
use serde_json::{json, Value};
use std::sync::Arc;
pub mod assets;
mod smart;
use assets::Sources;
pub type Result<T> = std::result::Result<T, String>;

#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
pub struct Destination {
    pub route_index: i32,
    pub serialized_level_id: i32,
    pub level_asset_ref: String,
    pub planet_name: String,
    pub scene_name: String,
    pub unity_project_path: String,
    pub serialized_scene: String,
}
#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
pub struct ArrivalRequest {
    pub destination: Destination,
    pub source_crew_component_ref: String,
    pub source_lever_ref: String,
    /// None means this route has no verified live delivery producer, not an Experimentation prefab.
    pub source_dropship_ref: Option<String>,
    pub additive_request: bool,
    /// Original first-round-only request; nothing calls a lobby service here.
    pub source_requested_lobby_exit: bool,
    /// An asset request, not a claim that the original scene has been loaded.
    pub scene_loaded: bool,
}
#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
pub struct CollectionIntent {
    pub store_slot: i32,
    pub item_asset_ref: String,
    pub prefab_ref: String,
    pub item_name: String,
    pub metadata_item_id: i32,
    pub spawn_slot: u8,
    pub spawn_transform_ref: String,
}
#[derive(Clone, Copy, Debug, Serialize, PartialEq, Eq)]
pub enum Phase {
    OrbitTerminal,
    RouteRequested,
    RouteApplied,
    LeverSpecialAnimation,
    CrewLoadRequested,
    SceneReadyCallback,
    OpeningCallback,
    ClockReadyCallback,
    CrewLandedCallback,
}
#[derive(Clone, Copy, Debug, Serialize, PartialEq, Eq)]
pub enum SupplyPhase {
    Unavailable,
    AwaitingPaidOrder,
    ClipLanding,
    WaitingCollection,
    Opened,
    Departed,
}
#[derive(Clone, Copy, Debug, Serialize, PartialEq)]
pub enum HoldEvent {
    Waiting { fill_seconds: f32 },
    BeginSpecialAnimation { wait_seconds: f32 },
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Frame {
    pub clock: Option<Tick>,
    pub supply: TickEvents,
    pub crew_departure_requested: bool,
    pub missed_paid_order: bool,
}
const MAX_TERMINAL_COMMANDS: usize = 96;
const MAX_INPUT_BYTES: usize = 1024;
enum TerminalAction {
    Present(String),
    Submit(String),
}
pub struct MissionSession {
    source: Arc<Sources>,
    phase: Phase,
    supply_phase: SupplyPhase,
    orbital_commands: Vec<TerminalAction>,
    continued_terminal: Option<continuation::OrbitTerminalOrigin>,
    terminal_amount: i32,
    terminal_node: Option<String>,
    sealed_destination: Option<Destination>,
    quota: Quota,
    queued: Vec<i32>,
    vehicle: Option<i32>,
    paid_count: usize,
    is_game_started: bool,
    crew: CrewShip,
    lever: Lever,
    lever_trigger: Trigger,
    hold_fill: f32,
    clock: Clock,
    crew_departure_requested: bool,
    native_return_authority_claimed: bool,
    dropship: Dropship,
    drop_clip_seconds: f32,
    fast_delivery: bool,
    cargo: Vec<CollectionIntent>,
}
impl MissionSession {
    pub fn new(source: Arc<Sources>) -> Self {
        Self {
            phase: Phase::OrbitTerminal,
            supply_phase: SupplyPhase::Unavailable,
            orbital_commands: vec![],
            continued_terminal: None,
            terminal_amount: 0,
            terminal_node: None,
            sealed_destination: None,
            quota: Quota::new(source.runtime.settings),
            queued: vec![],
            vehicle: None,
            paid_count: 0,
            is_game_started: false,
            crew: source.mission.crew,
            lever: source.mission.lever,
            lever_trigger: source.lever_trigger,
            hold_fill: 0.0,
            clock: Clock::default(),
            crew_departure_requested: false,
            native_return_authority_claimed: false,
            dropship: source.mission.dropship.clone(),
            drop_clip_seconds: 0.0,
            fast_delivery: false,
            cargo: vec![],
            source,
        }
    }
    pub fn new_native(source: Arc<Sources>) -> Self {
        let mut session = Self::new(source);
        session.fast_delivery = true;
        session
    }
    pub fn fast_delivery(&self) -> bool { self.fast_delivery }
    pub fn company_selected(&self) -> bool {
        self.sealed_destination.as_ref()==Some(&self.source.company)
    }
    pub fn march_selected(&self)->bool {
        self.source.march.as_ref().is_some_and(|(d,_)|self.sealed_destination.as_ref()==Some(d))
    }
    pub fn mesh_moon_selected(&self)->bool{self.source.additional_mesh_destinations().any(|d|Some(d)==self.sealed_destination.as_ref())}
    fn current_certified_idle_orbit(&self)->bool{self.phase==Phase::OrbitTerminal && self.continued_terminal.is_none() && self.sealed_destination.is_none() && self.queued.is_empty() && self.vehicle.is_none() && self.source.additional_mesh_destinations().any(|d|d==self.source.orbit())}
    pub fn experimentation_selected(&self)->bool{self.sealed_destination.as_ref()==Some(&self.source.destination)}
    fn selected_timing(&self) -> lre_original_runtime::quota::Planet {
        if let Some((_,l))=self.source.march.as_ref().filter(|_|self.march_selected()){return l.timing}
        if let Some((_,l))=self.source.additional_mesh_moons.iter().find(|(d,_)|Some(d)==self.sealed_destination.as_ref()){return l.timing}
        if self.company_selected() { self.source.company_level.timing } else { self.source.route_level.timing }
    }
    pub fn phase(&self) -> Phase {
        self.phase
    }
    pub fn supply_phase(&self) -> SupplyPhase {
        self.supply_phase
    }
    pub fn credits(&self) -> i32 {
        self.quota.credits
    }
    pub fn paid_slots(&self) -> &[i32] {
        &self.queued
    }
    pub fn outstanding_item_count(&self) -> usize {
        self.queued.len() + self.dropship.payload.len()
    }
    pub fn collected(&self) -> &[CollectionIntent] {
        &self.cargo
    }
    pub fn clock(&self) -> Clock {
        self.clock
    }
    /// Called only after the local Company desk's actual sale receipt and object clear have been observed.
    pub fn synchronize_company_receipt(&mut self,before:Quota,after:Quota)->Result<()>{
        self.expect(Phase::CrewLandedCallback)?;
        if !self.company_selected() || self.quota!=before || after.sold.checked_sub(before.sold).is_none_or(|p|p<0||before.credits.checked_add(p)!=Some(after.credits)) ||
            (Quota{sold:before.sold,credits:before.credits,..after})!=before {return Err("desk receipt does not match this Gordion visit's existing ledger".into())}
        self.quota=after;Ok(())
    }
    pub fn quota(&self) -> Quota {
        self.quota
    }
    pub fn crew(&self) -> CrewShip {
        self.crew
    }
    pub fn present_destination(&self) -> &Destination {
        self.sealed_destination.as_ref().unwrap_or_else(||self.source.orbit())
    }
    pub fn selected_destination(&self) -> Option<&Destination> {
        self.sealed_destination.as_ref()
    }
    fn expect(&self, wanted: Phase) -> Result<()> {
        if self.phase == wanted {
            Ok(())
        } else {
            Err(format!("requires {wanted:?}, currently {:?}", self.phase))
        }
    }
    fn finite_delta(dt: f32) -> Result<()> {
        if dt.is_finite() && dt >= 0.0 {
            Ok(())
        } else {
            Err("invalid elapsed time".into())
        }
    }

    /// Rebuild the unchanged terminal in a bounded in-memory trial before retaining commands.
    /// An unsupported moon or vehicle order is rejected *without* changing retained credits/queue.
    pub fn submit_terminal(&mut self, cmd: &str) -> Result<Value> {
        self.submit_terminal_checked(cmd, |_| true)
    }
    /// Native callers pass actual prefab/interaction support. The catalogue still
    /// shows every original item; an unimplemented checkout must never eat money.
    pub fn submit_terminal_checked(&mut self, cmd: &str, can_deliver: impl Fn(&CollectionIntent)->bool) -> Result<Value> {
        self.expect(Phase::OrbitTerminal)?;
        if cmd.len() > MAX_INPUT_BYTES || self.orbital_commands.len() >= MAX_TERMINAL_COMMANDS {
            return Err("terminal replay bound exceeded".into());
        }
        let mut trial = self.terminal_trial()?;
        let result = trial.dispatch(cmd)?;
        self.commit_terminal(trial, result, vec![cmd.into()], can_deliver)
    }

    fn commit_terminal(&mut self, trial: lre_original_integration::Session, result: Value,
        commands: Vec<String>, can_deliver: impl Fn(&CollectionIntent)->bool) -> Result<Value> {
        if commands.iter().any(|s| s.len() > MAX_INPUT_BYTES)
            || self.orbital_commands.len() + commands.len() > MAX_TERMINAL_COMMANDS {
            return Err("terminal replay bound exceeded".into());
        }
        let amount = assets::integer(&result, "amount")?;
        let node = assets::txt(&result, "loadedNode")?.to_owned();
        let state = trial.snapshot();
        if result["event"]["type"] == "vehicleQueued" {
            return Err("vehicle delivery deliberately outside this Experimentation replay".into());
        }
        let paid = assets::rows(&state, "orderedStoreSlots")?
            .iter()
            .map(|v| {
                v.as_i64()
                    .and_then(|i| i32::try_from(i).ok())
                    .ok_or_else(|| "invalid paid terminal slot".to_owned())
            })
            .collect::<Result<Vec<_>>>()?;
        let credits = assets::integer(&state, "credits")?;
        if result["event"]["type"] == "itemsQueued" {
            // Validate the entire proposed payload before committing the trial.
            for (i,slot) in paid.iter().enumerate() {
                let intent=self.source.collection_intent(*slot,(i%4) as u8)?;
                if !can_deliver(&intent) {
                    return Err(format!("{}: physical delivery is not implemented in this client yet. Credits and existing order unchanged.",intent.item_name));
                }
            }
        }
        if result["event"]["type"] == "travelRequest" {
            let got = &result["source"]["verifiedDestination"];
            let d = if got["asset"] == self.source.company.level_asset_ref {
                if !paid.is_empty() {return Err("Gordion delivery is not bound yet; paid order retained in orbit".into());}
                &self.source.company
            } else if let Some((d,_))=self.source.march.as_ref().filter(|(d,_)|got["asset"]==d.level_asset_ref){
                if !paid.is_empty(){return Err("March delivery is not bound yet; paid order retained in orbit".into())} d
            } else if let Some((d,_))=self.source.additional_mesh_moons.iter().find(|(d,_)|got["asset"]==d.level_asset_ref){
                if !paid.is_empty() || self.vehicle.is_some(){return Err("delivery unbound on this source moon; retaining the paid order in orbit".into())} d
            } else { &self.source.destination };
            if assets::integer(&result["event"], "level")? != d.route_index
                || got["asset"] != d.level_asset_ref
                || got["scene"] != d.scene_name
                || got["name"] != d.planet_name
                || state["creditRpcPending"] != true
                || assets::integer(&result["event"], "credits")? != credits
            {
                return Err(
                    "selected route has no matching validated ItemDropship mission assets".into(),
                );
            }
            for index in &paid {
                self.source.collection_intent(*index, 0)?;
            }
            self.phase = Phase::RouteRequested;
            self.crew.travelling = true;
            self.sealed_destination = Some(d.clone());
            self.paid_count = paid.len();
        }
        else if self.continued_terminal.is_some() {
            for index in &paid {
                self.source.collection_intent(*index, 0)?;
            }
            self.paid_count = paid.len();
        }
        self.quota.credits = credits;
        self.queued = paid;
        self.terminal_amount = amount;
        self.terminal_node = Some(node);
        self.orbital_commands.extend(commands.into_iter().map(TerminalAction::Submit));
        Ok(result)
    }

    fn terminal_origin(&self) -> Result<lre_original_integration::Session> {
        match &self.continued_terminal {
            Some(original) => self.source.game.session_with_observed_orbit(
                original.destination.route_index,
                &original.destination.level_asset_ref,
                original.quota,
                &original.paid_slots,
                original.sales_percentages.as_deref(),
            ),
            None => Ok(self.source.game.session(self.source.orbit.route_index)),
        }
    }

    fn terminal_trial(&self) -> Result<lre_original_integration::Session> {
        let mut trial = self.terminal_origin()?;
        for prev in &self.orbital_commands {
            match prev {
                TerminalAction::Present(id) => trial.present_node(id)?,
                TerminalAction::Submit(cmd) => {
                    trial.dispatch(cmd)?;
                }
            }
        }
        Ok(trial)
    }
    /// Mirrors the existing live terminal's exact onboarding/display node changes, without
    /// opening a second terminal or creating a second wallet.
    pub fn present_terminal_node(&mut self, id: &str) -> Result<()> {
        if self.terminal_node.as_deref() == Some(id) {
            return Ok(());
        }
        self.expect(Phase::OrbitTerminal)?;
        if self.orbital_commands.len() >= MAX_TERMINAL_COMMANDS {
            return Err("terminal replay bound exceeded".into());
        }
        self.terminal_trial()?.present_node(id)?;
        self.orbital_commands
            .push(TerminalAction::Present(id.into()));
        self.terminal_node = Some(id.into());
        Ok(())
    }
    pub fn terminal_amount(&self) -> i32 {
        self.terminal_amount
    }
    pub fn original_lever_hold_seconds_for_return(&self) -> Result<f32> {
        if self.source.lever_trigger.time_to_hold_speed_multiplier != 1.0 {
            return Err("unsupported original lever hold rate for flight".into());
        }
        Ok(self.source.lever_trigger.time_to_hold)
    }
    pub fn lever_animation_wait(&self) -> f32 {
        self.source.lever_animation_seconds
    }
    pub fn crew_departure_pending(&self) -> bool {
        self.crew_departure_requested
    }
    fn ready_route_for_hold(&self) -> bool {
        self.phase == Phase::RouteApplied || self.current_certified_idle_orbit()
            || (self.phase == Phase::OrbitTerminal
                && self.continued_terminal.is_some()
                && self.sealed_destination.is_some())
    }
    pub fn mission_lever_can_hold(&self) -> bool {
        self.ready_route_for_hold()
            && self.lever_trigger.interactable
            && self.lever_trigger.cooldown <= 0.0
    }

    /// Explicit local callback. The underlying terminal's real outbound RPC remains unacknowledged
    /// because no game connection is created; this seals the next authored replay phase.
    pub fn local_route_ready(&mut self, d: &Destination) -> Result<()> {
        self.expect(Phase::RouteRequested)?;
        if Some(d) != self.sealed_destination.as_ref() {
            return Err("route callback refers to a different source level".into());
        }
        self.crew.travelling = false;
        self.phase = Phase::RouteApplied;
        Ok(())
    }
    pub fn advance_lever_cooldown(&mut self, dt: f32) -> Result<()> {
        Self::finite_delta(dt)?;
        if !matches!(
            self.phase,
            Phase::OrbitTerminal | Phase::RouteRequested | Phase::RouteApplied
        ) {
            return Err("no idle lever cooldown in this phase".into());
        }
        self.lever_trigger.update_cooldown(dt);
        Ok(())
    }
    pub fn release_lever_hold(&mut self) -> Result<()> {
        if !self.ready_route_for_hold() {
            return Err("requires a real original route before engaging the lever".into());
        }
        self.hold_fill = 0.0;
        self.lever_trigger.stop_interaction();
        Ok(())
    }
    /// HUDManager.HoldInteractionFill is strict. This source is a special interaction;
    /// Early / LeverAnimation occurs when it begins, not on the first unfilled frame.
    pub fn hold_lever(&mut self, dt: f32) -> Result<HoldEvent> {
        if !self.ready_route_for_hold() {
            return Err("requires a real original route before engaging the lever".into());
        }
        Self::finite_delta(dt)?;
        if self.lever_trigger.cooldown > 0.0 || !self.lever_trigger.interactable {
            return Err("source lever still on cooldown".into());
        }
        let candidate = self.hold_fill + dt * self.lever_trigger.time_to_hold_speed_multiplier;
        if candidate <= self.lever_trigger.time_to_hold {
            self.hold_fill = candidate;
            self.lever_trigger.hold_not_filled(self.hold_fill);
            return Ok(HoldEvent::Waiting {
                fill_seconds: self.hold_fill,
            });
        }
        self.hold_fill = 0.0;
        if self.lever_trigger.interact(Actor::default(), 0) != Interaction::NeedsAnimationPath {
            return Err("source lever did not authorize special interaction".into());
        }
        if self.lever.preview_animation(self.crew, false, 1, 0) != LeverAnimation::PullStart {
            return Err("source lever refused to pull before landing".into());
        }
        // The original terminal cannot sell a trip to the moon already in orbit.
        // Bind its typed identity only on the genuine lever interaction: no fake travel RPC,
        // no debit, no dropping a queued order and no synthetic scene-ready callback.
        if self.current_certified_idle_orbit(){self.sealed_destination=Some(self.source.orbit().clone());}
        self.lever_trigger.interactable = false;
        self.lever_trigger.playing_special_animation = true;
        self.phase = Phase::LeverSpecialAnimation;
        Ok(HoldEvent::BeginSpecialAnimation {
            wait_seconds: self.source.lever_animation_seconds,
        })
    }
    /// The replay uses the original auto-stop wait; the caller acknowledges the callback.
    /// No animator is created and there is no claim about Unity frame scheduling.
    pub fn local_lever_animation_done(&mut self, elapsed: f32) -> Result<ArrivalRequest> {
        self.expect(Phase::LeverSpecialAnimation)?;
        Self::finite_delta(elapsed)?;
        if elapsed < self.source.lever_animation_seconds {
            return Err("source special-animation wait has not elapsed".into());
        }
        let state = StartInput {
            scene_count: 1,
            dungeon_generating: false,
            connected_other_players: 0,
            fully_loaded_players: 1,
            is_server: true,
        };
        if self.lever.start_game(self.crew, state) != StartCommand::BeginLocally {
            return Err("original solo start gate declined locally authored callback".into());
        }
        let d = self.sealed_destination.clone().ok_or("route not sealed")?;
        let mut local_loaded = vec![0];
        let request = self
            .crew
            .begin_landing(
                &mut self.lever,
                true,
                &mut self.is_game_started,
                &mut local_loaded,
                &d.scene_name,
            )
            .ok_or("host begin rejected locally authored callback")?;
        if request.requested_additive_scene != d.scene_name {
            return Err("requested mission differs from route".into());
        }
        self.lever_trigger.playing_special_animation = false;
        self.phase = Phase::CrewLoadRequested;
        let source_dropship_ref = self.experimentation_selected().then(||self.source.delivery.component_ref.clone());
        Ok(ArrivalRequest {
            destination: d,
            source_crew_component_ref: self.source.mission.crew_id.clone(),
            source_lever_ref: self.source.mission.lever_id.clone(),
            source_dropship_ref,
            additive_request: true,
            source_requested_lobby_exit: request.request_lobby_exit,
            scene_loaded: false,
        })
    }
    pub fn local_scene_ready(&mut self, callback: &Destination) -> Result<()> {
        self.expect(Phase::CrewLoadRequested)?;
        if self.sealed_destination.as_ref() != Some(callback) {
            return Err("scene-ready source identity mismatch".into());
        }
        self.phase = Phase::SceneReadyCallback;
        self.supply_phase = if !self.experimentation_selected(){SupplyPhase::Unavailable}else{SupplyPhase::AwaitingPaidOrder};
        Ok(())
    }
    pub fn local_opening_started(&mut self) -> Result<()> {
        self.expect(Phase::SceneReadyCallback)?;
        self.crew.opening_sequence_started();
        self.phase = Phase::OpeningCallback;
        Ok(())
    }
    /// Original openingDoorsSequence sets currentDayTimeStarted before shipHasLanded.
    pub fn local_timed_doors_enabled(&mut self) -> Result<()> {
        self.expect(Phase::OpeningCallback)?;
        let timing=self.selected_timing();
        self.clock.start_day(self.source.runtime.settings,timing);
        self.phase = Phase::ClockReadyCallback;
        Ok(())
    }
    pub fn local_crew_touchdown(&mut self) -> Result<()> {
        self.expect(Phase::ClockReadyCallback)?;
        if self.crew_departure_requested {
            return Err("a crew departure was already requested".into());
        }
        self.crew.opening_sequence_reaches_landed(&mut self.lever);
        self.phase = Phase::CrewLandedCallback;
        Ok(())
    }
    pub fn advance_frame(&mut self, dt: f32) -> Result<Frame> {
        Self::finite_delta(dt)?;
        if !matches!(
            self.phase,
            Phase::SceneReadyCallback
                | Phase::OpeningCallback
                | Phase::ClockReadyCallback
                | Phase::CrewLandedCallback
        ) {
            return Err("source scene-ready callback is required before simulation".into());
        }
        if self.native_return_authority_claimed {
            return Err("original live clock now belongs to the single return authority".into());
        }
        if self.crew_departure_requested {
            return Err("this replay ends at the original crew departure request".into());
        }
        let time = if matches!(
            self.phase,
            Phase::ClockReadyCallback | Phase::CrewLandedCallback
        ) {
            let timing=self.selected_timing();
            let t = self.clock.tick(
                self.source.runtime.settings,
                timing,
                &mut self.quota,
                dt,
                true,
                false,
            );
            if t.request_auto_departure {
                self.crew_departure_requested = true;
            }
            self.quota.refresh_deadline(self.source.runtime.settings);
            Some(t)
        } else {
            None
        };
        // Never advance the Experimentation dropship in the Company scene.
        if !self.experimentation_selected() {
            return Ok(Frame {clock:time,supply:TickEvents::default(),crew_departure_requested:self.crew_departure_requested,missed_paid_order:false});
        }
        let orders = Orders { items: &mut self.queued, vehicle: &mut self.vehicle };
        let e = if self.fast_delivery {
            self.dropship.update_fast_items(true, self.crew.landed, dt, orders)
        } else {
            self.dropship.update(true, self.crew.landed, dt, orders)
        };
        if let Some(launch) = e.launch {
            if launch != Launch::Items {
                return Err("unbound source vehicle launch".into());
            }
            let _notice = self.dropship.apply_item_landing_notice();
            self.supply_phase = SupplyPhase::ClipLanding;
            self.drop_clip_seconds = 0.0;
        }
        let missed_paid_order = if e.leave_notice {
            self.supply_phase = SupplyPhase::Departed;
            self.dropship.apply_leave_notice().notify_unclaimed
        } else {
            false
        };
        Ok(Frame {
            clock: time,
            supply: e,
            crew_departure_requested: self.crew_departure_requested,
            missed_paid_order,
        })
    }
    /// Crossing this timestamp delivers the original named event, not an invented landing pose.
    pub fn local_dropship_clip_time(&mut self, clip_ref: &str, to_seconds: f32) -> Result<bool> {
        if self.supply_phase != SupplyPhase::ClipLanding {
            return Err("no active source landing clip".into());
        }
        Self::finite_delta(to_seconds)?;
        let s = &self.source.delivery;
        if clip_ref != s.animation_clip_ref
            || to_seconds < self.drop_clip_seconds
            || to_seconds > s.clip_end
        {
            return Err("bad clip reference or non-monotonic/out-of-range time".into());
        }
        let crossed = self.drop_clip_seconds < s.landed_at && to_seconds >= s.landed_at;
        self.drop_clip_seconds = to_seconds;
        if crossed {
            self.dropship.landed_in_animation();
            self.supply_phase = SupplyPhase::WaitingCollection;
        }
        Ok(crossed)
    }
    /// Views local paid payload without clearing it, so concrete consumers can verify support
    /// for every prefab in an order before the original open action changes state.
    pub fn preview_supply_items(&self) -> Result<Vec<CollectionIntent>> {
        if self.supply_phase != SupplyPhase::WaitingCollection || self.crew_departure_requested {
            return Err("supply order not available for collection".into());
        }
        self.dropship
            .payload
            .iter()
            .enumerate()
            .map(|(i, &id)| self.source.collection_intent(id, (i % 4) as u8))
            .collect()
    }
    /// Authored delivery of TryOpeningShip from the source trigger, not a raycast/input handler.
    pub fn open_supply(&mut self) -> Result<Vec<CollectionIntent>> {
        if self.supply_phase != SupplyPhase::WaitingCollection || self.crew_departure_requested {
            return Err("supply order not available for collection".into());
        }
        let OpenCommand::SendOpened(spawns) = self.dropship.try_open(true) else {
            return Err("source dropship denied open".into());
        };
        let intents: Vec<_> = spawns
            .iter()
            .map(|p| {
                self.source
                    .collection_intent(p.catalogue_index, p.spawn_slot)
            })
            .collect::<Result<_>>()?;
        self.dropship.apply_open_notice();
        if self.fast_delivery && !intents.is_empty() {
            // Even a last-tick interaction has time for the half-second door clip.
            self.dropship.timer = self.dropship.timer.min(29.0);
        }
        self.supply_phase = SupplyPhase::Opened;
        self.cargo.extend(intents.clone());
        Ok(intents)
    }
    pub fn local_status(&self) -> Value {
        json!({
            "phase":self.phase,"supplyPhase":self.supply_phase,"credits":self.quota.credits,
            "quotaFulfilled":self.quota.sold,"profitQuota":self.quota.target,"quotasPassed":self.quota.fulfilled_count,
            "paidAmount":self.paid_count,"paidQueue":self.queued,"collectedAmount":self.cargo.len(),
            "globalTime":self.clock.global,"deadline":self.quota.time_left,"daysRemaining":self.quota.days_left,
            "crewLanded":self.crew.landed,"supplyLanded":self.dropship.landed,
            "sceneLoadedInUnity":false,"networkAck":false,"destination":self.sealed_destination,
        })
    }
}

pub mod replay;

pub mod continuation;
pub mod departure;
