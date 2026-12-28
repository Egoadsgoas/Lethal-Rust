//! Private exact source boundaries for solo Experimentation return to orbit.
//! Uses explicit observations; does not execute Unity, load worlds, invent
//! survival, or touch a slot until SetShipReadyToLand really occurs in this replay.
use crate::{
    assets::{integer, txt},
    Destination, MissionSession, Phase, Result,
};
use lre_original_integration::market::{SaleCatalogue, SaleRefresh, SourceMonthDay};
use lre_original_mission_flow::landing::{CrewShip, Lever, LeverAnimation};
use lre_original_runtime::quota::{Clock, Phase as DayPhase, Planet, Quota, Settings, Tick};
use serde::Serialize;
use serde_json::Value;
use std::path::Path;

#[derive(Clone, Debug)]
pub struct DepartureSource {
    animator_ref: String,
    controller_ref: String,
    clip_ref: String,
    callback_seconds: f32,
    clip_end_seconds: f32,
    handler_ref: String,
    nominal_visual_exit_seconds: f32,
}
impl DepartureSource {
    pub fn clip_ref(&self) -> &str {
        &self.clip_ref
    }
    pub fn callback_seconds(&self) -> f32 {
        self.callback_seconds
    }
    pub fn nominal_visual_exit_seconds(&self) -> f32 {
        self.nominal_visual_exit_seconds
    }
    pub fn clip_end_seconds(&self) -> f32 {
        self.clip_end_seconds
    }
    pub fn load(path: impl AsRef<Path>) -> Result<Self> {
        let file = std::fs::File::open(path.as_ref())
            .map_err(|e| format!("{}: {e}", path.as_ref().display()))?;
        let root: Value = serde_json::from_reader(file).map_err(|e| e.to_string())?;
        let d = &root["departure"];
        let sec = |key: &str| {
            d[key]
                .as_f64()
                .map(|n| n as f32)
                .filter(|n| n.is_finite() && *n > 0.)
                .ok_or_else(|| format!("invalid source departure timing {key}"))
        };
        let source = Self {
            animator_ref: txt(&root, "crew_animator_ref")?.into(),
            controller_ref: txt(&root["crew_animator_native_fields"]["m_Controller"], "ref")?
                .into(),
            clip_ref: txt(d, "clip_ref")?.into(),
            callback_seconds: sec("callback_seconds")?,
            clip_end_seconds: sec("clip_end_seconds")?,
            handler_ref: txt(d, "handler_object_ref")?.into(),
            nominal_visual_exit_seconds: sec(
                "nominal_source_clip_time_at_normalized_exit_seconds",
            )?,
        };
        if integer(&root, "schema")? != 1
            || source.animator_ref != "level3:4574"
            || source.controller_ref != "sharedassets3.assets:1865"
            || source.clip_ref != "sharedassets3.assets:1298"
            || source.handler_ref != "level3:7498"
            || txt(d, "callback_name")? != "ElevatorFullyRunning"
            || txt(d, "handler_method")? != "ElevatorFullyRunning"
            || source.callback_seconds != 12.899999618530273_f64 as f32
            || source.clip_end_seconds != 14.983333587646484_f64 as f32
            || source.callback_seconds >= source.nominal_visual_exit_seconds
            || source.nominal_visual_exit_seconds >= source.clip_end_seconds
            || root["crew_animator_owner_ref"] != "level3:1185"
            || root["crew_animator_native_fields"]["m_GameObject"]["ref"] != "level3:1185"
            || root["crew_root_transform"] != "level3:2750"
            || root["start_of_round_source_id"] != "level3:6899"
            || d["handler_owner_game_object_ref"] != "level3:1185"
            || d["managed_handoff_chain"]
                != serde_json::json!([
                    "level3:7498.ElevatorFullyRunning",
                    "level3:6947.DetectElevatorIsRunning",
                    "level3:6899.ShipHasLeft"
                ])
            || d["state_before"]["clip_ref"] != "sharedassets3.assets:1276"
            || d["state"]["index"] != 2
            || d["entry_transition"]["conditions_in_source_order"][0]["parameter"] != "ShipLeave"
            || d["state_after"]["clip_ref"] != "sharedassets3.assets:1297"
        {
            return Err(
                "unexpected native crew departure clip, animation event, or receiver".into(),
            );
        }
        Ok(source)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
pub enum ReturnPhase {
    Landed,
    DepartureLeverSpecial,
    ShipLeavePlaying,
    BeforeUnload,
    UnloadRequestIssued,
    AfterUnloadFrameYield,
    AwaitingUnloadAck,
    AwaitingEndOfGameDelivery,
    BeforeStats,
    BeforeStatsMusic,
    BeforeCleanup,
    AwaitingCleanupAck,
    BeforeRevive,
    AwaitingLocalReviveAck,
    BeforePassTime,
    BeforeAllRevived,
    AwaitingAllRevived,
    AwaitingShipReadyDelivery,
    FiringRequired,
    QuotaRolloverRequired,
    CasualtyPenaltyRequired,
    StableOrbit,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
pub enum Event {
    ShipLeaveTrigger,
    ShipHasLeft,
    RequestRealSceneUnload,
    SourceFrameYielded,
    EndOfGameReceiptAllowed,
    StatsDisplayDue,
    StatsMusicDue,
    CleanupDue,
    ReviveRequested,
    DayAdvanced,
    ReviveHostGateDue,
    AllPlayersHaveRevivedDeliveryDue,
    CrewFiringDue,
    QuotaRolloverDue,
    CasualtyPenaltyDue,
    ShipReadyToLandAndAutoSave,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
pub enum DepartureCause {
    ManualHostLever,
    ClockMidnight,
}

#[derive(Clone, Debug)]
pub struct SceneUnloadRequest {
    pub destination: Destination,
    /// Original UnloadScene(SceneManager.GetSceneAt(1)); zero is host/HangarShip.
    pub additive_scene_index: i32,
}
#[derive(Clone, Copy, Debug)]
pub struct AboardAtElevatorFullyRunning {
    /// Actual original local actor flags, not guessed from a marker/range.
    pub alive_before_callback: bool,
    pub source_is_in_elevator: bool,
}
#[derive(Clone, Copy, Debug)]
pub struct ActualOrbitSceneObservation {
    pub source_scene_count: u16,
    pub fully_loaded_players: u16,
    pub connected_players: u16,
    pub dungeons_generating: bool,
    pub route_or_credit_delivery_pending: bool,
    pub host: bool,
}

/// Owns the checked landed values once the caller elects to enter this
/// isolated return replay. This avoids mutating or reopening the staged live terminal.
pub struct ReturnFlight {
    source: DepartureSource,
    destination: Destination,
    settings: Settings,
    planet: Planet,
    crew: CrewShip,
    lever: Lever,
    clock: Clock,
    quota: Quota,
    phase: ReturnPhase,
    cause: Option<DepartureCause>,
    elapsed: f32,
    clip_time: f32,
    hold: f32,
    hold_seconds: f32,
    hold_multiplier: f32,
    lever_animation_wait: f32,
    clock_departure_was_requested: bool,
    door_buttons_enabled: bool,
    source_doors_closed: bool,
    clock_running: bool,
    actual_observation: Option<ActualOrbitSceneObservation>,
    participants: u16,
    living_before_revive: u16,
    expected_local_survivor: Option<bool>,
    continuation_evidence: Option<crate::continuation::DepartureManifest>,
    post_day_sale_refresh: Option<SaleRefresh>,
}
impl MissionSession {
    /// This testable lane consumes the prior authority. No API accepts a
    /// fabricated initial "landed" bit or recreates unrelated credits.
    pub fn into_return_flight(mut self, source: DepartureSource) -> Result<ReturnFlight> {
        self.claim_return_flight(source)
    }
    /// Handoff for the opt-in live lane. After successful transfer the old
    /// scene clock cannot continue charging deadline/supply in parallel.
    pub fn claim_return_flight(&mut self, source: DepartureSource) -> Result<ReturnFlight> {
        if self.native_return_authority_claimed {
            return Err("return authority already claimed by this original round".into());
        }
        if self.phase != Phase::CrewLandedCallback
            || !self.crew.landed
            || self.crew.in_ship_phase
            || self.crew.loading
            || self.crew.travelling
            || self.crew.leaving
            || self.crew.left_automatically
        {
            return Err("the actual source crew touchdown is required before return".into());
        }
        if self.crew_departure_requested != self.clock.auto_departed {
            return Err("unmatched original clock departure request".into());
        }
        let destination = self
            .sealed_destination
            .clone()
            .ok_or("source selected scene missing")?;
        if !self.experimentation_selected() && !self.march_selected() && !self.mesh_moon_selected()
        {
            return Err("return slice requires a supported timed moon".into());
        }
        self.native_return_authority_claimed = true;
        Ok(ReturnFlight {
            source,
            destination,
            settings: self.source.runtime.settings,
            planet: self.selected_timing(),
            crew: self.crew,
            lever: self.lever,
            clock: self.clock,
            quota: self.quota,
            phase: ReturnPhase::Landed,
            cause: None,
            elapsed: 0.,
            clip_time: 0.,
            hold: 0.,
            hold_seconds: self.source.lever_trigger.time_to_hold,
            hold_multiplier: self.source.lever_trigger.time_to_hold_speed_multiplier,
            lever_animation_wait: self.source.lever_animation_seconds,
            clock_departure_was_requested: self.crew_departure_requested,
            door_buttons_enabled: true,
            source_doors_closed: false,
            clock_running: true,
            actual_observation: None,
            participants: 0,
            living_before_revive: 0,
            expected_local_survivor: None,
            post_day_sale_refresh: None,
            continuation_evidence: Some(crate::continuation::DepartureManifest {
                source: self.source.clone(),
                fast_delivery: self.fast_delivery,
                queued: self.queued.clone(),
                vehicle_unsupported: self.vehicle.is_some() || self.dropship.delivering_vehicle,
                previously_started: self.is_game_started,
                lever_trigger: self.lever_trigger,
                carried_item_delivery_payload: self.dropship.payload.len(),
            }),
        })
    }
}
impl ReturnFlight {
    pub fn destination(&self) -> &Destination {
        &self.destination
    }
    pub fn lever_animation_seconds(&self) -> f32 {
        self.lever_animation_wait
    }
    pub fn phase(&self) -> ReturnPhase {
        self.phase
    }
    pub fn crew(&self) -> CrewShip {
        self.crew
    }
    /// Source currentDayTimeStarted. It stops at EndOfGame, not an arbitrary
    /// light preset, the instant takeoff starts, or the end of the visual clip.
    pub fn active_clock(&self) -> Option<Clock> {
        self.clock_running.then_some(self.clock)
    }

    pub fn clock(&self) -> Clock {
        self.clock
    }
    pub fn quota(&self) -> Quota {
        self.quota
    }
    pub fn lever_interactable(&self) -> bool {
        self.lever.trigger_interactable
    }
    pub fn ship_flags(&self) -> (bool, bool) {
        (self.door_buttons_enabled, self.source_doors_closed)
    }
    pub fn cause(&self) -> Option<DepartureCause> {
        self.cause
    }
    fn expect(&self, wanted: ReturnPhase) -> Result<()> {
        if self.phase != wanted {
            return Err(format!(
                "departure needs {wanted:?}, still {:?}",
                self.phase
            ));
        }
        Ok(())
    }
    fn delta(dt: f32) -> Result<()> {
        if !dt.is_finite() || dt < 0. {
            return Err("invalid return frame delta".into());
        }
        Ok(())
    }
    fn to(&mut self, phase: ReturnPhase) {
        self.phase = phase;
        self.elapsed = 0.;
    }
    /// Old HUD HoldInteractionFill checks strict > timeToHold; incoming delivery
    /// is scoped to the real E/lever ray in a later caller, not ray simulation.
    pub fn manual_hold(&mut self, dt: f32, lever_ray_accepted: bool) -> Result<bool> {
        self.expect(ReturnPhase::Landed)?;
        Self::delta(dt)?;
        if self.clock_departure_was_requested {
            return Err("original automatic departure takes precedence".into());
        }
        if !lever_ray_accepted {
            self.hold = 0.;
            return Ok(false);
        }
        if !self.lever.trigger_interactable {
            return Err("departure lever disabled".into());
        }
        let hold = self.hold + dt * self.hold_multiplier;
        if !hold.is_finite() {
            return Err("invalid original lever hold".into());
        }
        if hold <= self.hold_seconds {
            self.hold = hold;
            return Ok(false);
        }
        if self.lever.preview_animation(self.crew, false, 2, 0) != LeverAnimation::PushLeave {
            return Err("original landed lever declines PushLeave".into());
        }
        self.hold = 0.;
        self.to(ReturnPhase::DepartureLeverSpecial);
        Ok(true)
    }
    pub fn manual_special_done(&mut self, elapsed: f32) -> Result<Event> {
        self.expect(ReturnPhase::DepartureLeverSpecial)?;
        Self::delta(elapsed)?;
        if elapsed < self.lever_animation_wait {
            return Err("original lever special animation wait not elapsed".into());
        }
        if self.clock_departure_was_requested {
            return Err("original midnight request intervened; manual callback rejected".into());
        }
        let player = self
            .lever
            .end_game(&mut self.crew, false, 0)
            .ok_or("solo StartMatchLever.EndGame refused")?;
        // EndGameServerRpc specially permits original host client (playerId 0)
        // even though local StartMatchLever.EndGame set shipIsLeaving above.
        if !(self.crew.landed
            && !self.crew.left_automatically
            && (!self.crew.leaving || player == 0))
        {
            return Err("original EndGameServerRpc declined the request".into());
        }
        Ok(self.start_leave(DepartureCause::ManualHostLever))
    }
    /// Equivalent local receipt of SetShipToLeaveOnMidnightClientRpc and its
    /// gameOverAnimation WaitUntil(shipHasLanded), not a direct airborne skip.
    pub fn acknowledge_clock_departure(&mut self) -> Result<Event> {
        if !matches!(
            self.phase,
            ReturnPhase::Landed | ReturnPhase::DepartureLeverSpecial
        ) || !self.clock_departure_was_requested
            || !self.clock.auto_departed
            || !self.crew.landed
            || self.crew.leaving
            || self.crew.left_automatically
        {
            return Err("no source midnight departure callback ready on the landed ship".into());
        }
        self.crew.left_automatically = true;
        self.lever.pulled = false;
        self.lever.trigger_interactable = false;
        Ok(self.start_leave(DepartureCause::ClockMidnight))
    }
    fn start_leave(&mut self, cause: DepartureCause) -> Event {
        self.crew.landed = false;
        self.crew.leaving = true;
        self.cause = Some(cause);
        self.clip_time = 0.;
        self.to(ReturnPhase::ShipLeavePlaying);
        Event::ShipLeaveTrigger
    }

    /// The stock TimeOfDay ticks through hull flight/scene unload until
    /// EndOfGame actually disables currentDayTimeStarted. A timer does not imply a clip callback.
    pub fn advance_live_clock(&mut self, dt: f32) -> Result<Tick> {
        Self::delta(dt)?;
        if !self.clock_running {
            return Err("source EndOfGame has stopped currentDayTimeStarted".into());
        }
        if !matches!(
            self.phase,
            ReturnPhase::Landed
                | ReturnPhase::DepartureLeverSpecial
                | ReturnPhase::ShipLeavePlaying
                | ReturnPhase::BeforeUnload
                | ReturnPhase::UnloadRequestIssued
                | ReturnPhase::AfterUnloadFrameYield
                | ReturnPhase::AwaitingUnloadAck
                | ReturnPhase::AwaitingEndOfGameDelivery
        ) {
            return Err("clock is not live in this original departure state".into());
        }
        let tick = self.clock.tick(
            self.settings,
            self.planet,
            &mut self.quota,
            dt,
            true,
            self.crew.leaving,
        );
        self.clock_departure_was_requested |= tick.request_auto_departure;
        self.quota.refresh_deadline(self.settings);
        Ok(tick)
    }
    /// Original :1298 event, not time since lever, not clip end or hull position.
    pub fn source_clip_cursor(
        &mut self,
        clip_ref: &str,
        to_seconds: f32,
        aboard: Option<AboardAtElevatorFullyRunning>,
    ) -> Result<Option<Event>> {
        Self::delta(to_seconds)?;
        if self.cause.is_none()
            || clip_ref != self.source.clip_ref
            || to_seconds < self.clip_time
            || to_seconds > self.source.clip_end_seconds
        {
            return Err("invalid source crew departure clip or cursor".into());
        }
        if self.phase == ReturnPhase::StableOrbit {
            return Err("departure clip no longer running after stable orbit".into());
        }
        let crossing = self.clip_time < self.source.callback_seconds
            && to_seconds >= self.source.callback_seconds;
        if crossing {
            self.expect(ReturnPhase::ShipLeavePlaying)?;
            let aboard = aboard.ok_or("original :7498 needs observed local elevator membership")?;
            self.expected_local_survivor =
                Some(aboard.alive_before_callback && aboard.source_is_in_elevator);
        }
        self.clip_time = to_seconds;
        if crossing {
            self.source_doors_closed = true;
            self.door_buttons_enabled = false;
            self.to(ReturnPhase::BeforeUnload);
            return Ok(Some(Event::ShipHasLeft));
        }
        Ok(None)
    }
    pub fn unload_request(&self) -> Option<SceneUnloadRequest> {
        (self.phase == ReturnPhase::UnloadRequestIssued).then(|| SceneUnloadRequest {
            destination: self.destination.clone(),
            additive_scene_index: 1,
        })
    }
    pub fn acknowledge_unload_dispatched(
        &mut self,
        d: &Destination,
        scene_index: i32,
    ) -> Result<()> {
        self.expect(ReturnPhase::UnloadRequestIssued)?;
        if *d != self.destination || scene_index != 1 {
            return Err("wrong original scene unload request identity".into());
        }
        self.to(ReturnPhase::AfterUnloadFrameYield);
        Ok(())
    }
    pub fn observe_next_source_frame(&mut self) -> Result<Event> {
        self.expect(ReturnPhase::AfterUnloadFrameYield)?;
        self.to(ReturnPhase::AwaitingUnloadAck);
        Ok(Event::SourceFrameYielded)
    }
    fn check_orbit_observation(o: ActualOrbitSceneObservation) -> Result<()> {
        if !o.host
            || o.source_scene_count != 1
            || o.connected_players != 1
            || o.fully_loaded_players < o.connected_players
            || o.dungeons_generating
            || o.route_or_credit_delivery_pending
        {
            return Err("need sole host, actual completed additive unload and no pending source scene/route".into());
        }
        Ok(())
    }
    pub fn acknowledge_original_unloaded(
        &mut self,
        d: &Destination,
        o: ActualOrbitSceneObservation,
    ) -> Result<Event> {
        self.expect(ReturnPhase::AwaitingUnloadAck)?;
        if *d != self.destination {
            return Err("unload changed the proved route".into());
        }
        Self::check_orbit_observation(o)?;
        self.actual_observation = Some(o);
        self.to(ReturnPhase::AwaitingEndOfGameDelivery);
        Ok(Event::EndOfGameReceiptAllowed)
    }
    /// Exact initial non-render EndOfGame effects. This slice is timed
    /// Experimentation and solo only. A casualty is never assumed away.
    pub fn end_of_game_delivered(&mut self, participants: u16, living: u16) -> Result<()> {
        self.expect(ReturnPhase::AwaitingEndOfGameDelivery)?;
        if participants != 1 || living > participants {
            return Err("unsupported original non-solo end-of-game snapshot".into());
        }
        if self.expected_local_survivor != Some(living == 1) {
            return Err("end-game living count conflicts with original elevator callback".into());
        }
        self.participants = participants;
        self.living_before_revive = living;
        self.clock_running = false;
        self.clock.local = 0.;
        self.to(ReturnPhase::BeforeStats);
        Ok(())
    }

    /// The caller advances one observed coroutine wait. At most one yield
    /// boundary progresses per call; leftover doesn't fictitiously pre-run
    /// the next WaitForSeconds or a necessary external cleanup/scene callback.
    pub fn advance_coroutine_wait(&mut self, dt: f32) -> Result<Option<Event>> {
        Self::delta(dt)?;
        let wait = match self.phase {
            ReturnPhase::BeforeUnload => 2.,
            ReturnPhase::BeforeStats => 1.,
            ReturnPhase::BeforeStatsMusic => 0.75,
            ReturnPhase::BeforeCleanup => 0.25,
            ReturnPhase::BeforeRevive => 8.,
            ReturnPhase::BeforePassTime => 3.,
            ReturnPhase::BeforeAllRevived => 1.7,
            _ => return Err(format!("no managed wait at {:?}", self.phase)),
        };
        let elapsed = self.elapsed + dt;
        if !elapsed.is_finite() {
            return Err("invalid coroutine elapsed seconds".into());
        }
        if elapsed < wait {
            self.elapsed = elapsed;
            return Ok(None);
        }
        let (p, event) = match self.phase {
            ReturnPhase::BeforeUnload => (
                ReturnPhase::UnloadRequestIssued,
                Event::RequestRealSceneUnload,
            ),
            ReturnPhase::BeforeStats => (ReturnPhase::BeforeStatsMusic, Event::StatsDisplayDue),
            ReturnPhase::BeforeStatsMusic => (ReturnPhase::BeforeCleanup, Event::StatsMusicDue),
            ReturnPhase::BeforeCleanup => (ReturnPhase::AwaitingCleanupAck, Event::CleanupDue),
            ReturnPhase::BeforeRevive => {
                (ReturnPhase::AwaitingLocalReviveAck, Event::ReviveRequested)
            }
            ReturnPhase::BeforePassTime if self.living_before_revive < self.participants => (
                ReturnPhase::CasualtyPenaltyRequired,
                Event::CasualtyPenaltyDue,
            ),
            ReturnPhase::BeforePassTime => {
                self.clock
                    .finish_day(self.settings, self.planet, &mut self.quota, false);
                (ReturnPhase::BeforeAllRevived, Event::DayAdvanced)
            }
            ReturnPhase::BeforeAllRevived => {
                self.crew.leaving = false;
                (ReturnPhase::AwaitingAllRevived, Event::ReviveHostGateDue)
            }
            _ => return Err("unmatched source coroutine wait".into()),
        };
        self.to(p);
        Ok(Some(event))
    }
    pub fn acknowledge_end_of_round_cleanup(&mut self, d: &Destination) -> Result<()> {
        self.expect(ReturnPhase::AwaitingCleanupAck)?;
        if *d != self.destination || !self.planet.has_time {
            return Err("cleanup not for the original timed departure route".into());
        }
        self.to(ReturnPhase::BeforeRevive);
        Ok(())
    }
    pub fn acknowledge_actual_local_revive(
        &mut self,
        participants: u16,
        living_after: u16,
    ) -> Result<()> {
        self.expect(ReturnPhase::AwaitingLocalReviveAck)?;
        if participants != self.participants || living_after != participants {
            return Err("source ReviveDeadPlayers effects not confirmed".into());
        }
        self.to(ReturnPhase::BeforePassTime);
        Ok(())
    }
    pub fn acknowledge_all_revived_host_gate(
        &mut self,
        peers_revived: u16,
        actual_connected: u16,
    ) -> Result<Event> {
        self.expect(ReturnPhase::AwaitingAllRevived)?;
        if actual_connected != self.participants || peers_revived < actual_connected {
            return Err("original revival WaitUntil predicate not satisfied".into());
        }
        // Exactly the independent stock host check. Do not invent the source
        // quota random inputs, dismissal or reset merely to emit a checkpoint.
        let (p, event) = if self.quota.target.wrapping_sub(self.quota.sold) <= 0 {
            (ReturnPhase::QuotaRolloverRequired, Event::QuotaRolloverDue)
        } else if self.quota.time_left <= 0. {
            (ReturnPhase::FiringRequired, Event::CrewFiringDue)
        } else {
            (
                ReturnPhase::AwaitingShipReadyDelivery,
                Event::AllPlayersHaveRevivedDeliveryDue,
            )
        };
        self.to(p);
        Ok(event)
    }
    /// Local acknowledgement of the exact source AllPlayersHaveRevivedClientRpc
    /// that invokes SetShipReadyToLand. Nothing earlier can produce StableOrbit.
    pub fn acknowledge_ship_ready_after_revive(
        &mut self,
        o: ActualOrbitSceneObservation,
    ) -> Result<Event> {
        self.expect(ReturnPhase::AwaitingShipReadyDelivery)?;
        Self::check_orbit_observation(o)?;
        if self.actual_observation.is_none()
            || self.crew.landed
            || self.crew.leaving
            || self.crew.loading
            || self.crew.travelling
            || self.crew.in_ship_phase
            || !self.source_doors_closed
            || self.door_buttons_enabled
            || self.clock_running
        {
            return Err("source pre-orbit flags disagree with SetShipReadyToLand".into());
        }
        self.crew.in_ship_phase = true;
        self.crew.left_automatically = false;
        let p = DayPhase::from_normalized(
            self.planet
                .time(self.clock.global, self.settings.day_length())
                / self.settings.day_length(),
        );
        if !self.planet.has_time || p != DayPhase::Midnight {
            self.lever.trigger_interactable = true;
        }
        self.actual_observation = Some(o);
        self.to(ReturnPhase::StableOrbit);
        Ok(Event::ShipReadyToLandAndAutoSave)
    }
    /// Terminal.SetItemSales is synchronous during the original day-change
    /// callback. Observe its actual loaded map seed, local calendar day, and
    /// previous slot vector at that boundary, once. Never reset to fresh
    /// defaults merely to let the next live shop proceed.
    pub fn record_market_refresh_at_day_change(
        &mut self,
        catalogue: &SaleCatalogue,
        actual_loaded_map_seed: i32,
        original_date: SourceMonthDay,
        observed_previous_sales: &[i32],
    ) -> Result<&SaleRefresh> {
        self.expect(ReturnPhase::BeforeAllRevived)?;
        let prior = self
            .continuation_evidence
            .as_ref()
            .ok_or("no original terminal market for this visit")?;
        if self.elapsed != 0.
            || self.post_day_sale_refresh.is_some()
            || !catalogue.matches_game(&prior.source.game)
        {
            return Err(
                "unmatched or already observed synchronous Terminal.SetItemSales boundary".into(),
            );
        }
        let refresh = catalogue.day_change(
            actual_loaded_map_seed,
            original_date,
            observed_previous_sales,
        )?;
        Ok(self.post_day_sale_refresh.insert(refresh))
    }

    /// Consume the one supported in-memory authority handoff. The stable
    /// checkpoint remains readable for the opt-in save, but replaying an old
    /// receipt cannot create another free cargo order or another ship.
    pub fn continue_same_moon(&mut self) -> Result<crate::continuation::ResumedSortie> {
        let observed_post_day_sales = self
            .post_day_sale_refresh
            .as_ref()
            .map(|q| q.slots.as_slice());
        let checkpoint = self.stable_checkpoint_evidence()?;
        let evidence = self
            .continuation_evidence
            .as_ref()
            .ok_or("this original orbit authority already continued")?;
        if self.participants != 1
            || self.living_before_revive != 1
            || self.expected_local_survivor != Some(true)
            || !self.lever.trigger_interactable
            || self.lever.pulled
        {
            return Err("unsupported original crew, lever, or midnight gate".into());
        }
        let sortie = crate::continuation::resume(
            evidence,
            &checkpoint,
            self.lever,
            self.clock,
            observed_post_day_sales,
        )?;
        self.continuation_evidence = None;
        Ok(sortie)
    }
    pub fn stable_checkpoint_evidence(&self) -> Result<StableOrbit> {
        self.expect(ReturnPhase::StableOrbit)?;
        let observation = self
            .actual_observation
            .ok_or("no actual SetShipReadyToLand observation")?;
        Self::check_orbit_observation(observation)?;
        Ok(StableOrbit {
            destination: self.destination.clone(),
            quota: self.quota,
            crew: self.crew,
            observation,
        })
    }
}

/// A snapshot minted only after original AllPlayersHaveRevivedClientRpc
/// delivery and SetShipReadyToLand; not constructible from public bools or JSON.
#[derive(Clone, Debug)]
pub struct StableOrbit {
    destination: Destination,
    quota: Quota,
    crew: CrewShip,
    observation: ActualOrbitSceneObservation,
}
impl StableOrbit {
    pub fn destination(&self) -> &Destination {
        &self.destination
    }
    pub fn quota(&self) -> Quota {
        self.quota
    }
    pub fn crew(&self) -> CrewShip {
        self.crew
    }
    pub fn observed_scene(&self) -> ActualOrbitSceneObservation {
        self.observation
    }
}
