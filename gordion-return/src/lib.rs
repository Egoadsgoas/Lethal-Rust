//! Original untimed Gordion return after an already-landed, authenticated
//! local scene. This kernel neither clears proceeds nor performs a physical
//! sale. Scene/collider/actor receipts are explicit harness boundaries.
mod checkpoint;
pub mod native_paid_slot;
pub mod desk_link;
use lre_original_progress_save::settlement::{ReturnAdjustment, Settlement};
pub mod desk_producer;
pub mod desk_patience;
use lre_original_mission_session::{departure::DepartureSource, Destination};
use lre_original_runtime::{
    assets::{AssetInput, Curve},
    quota::{Clock, Planet, Quota, QuotaBroadcast, Settings},
};
use serde_json::Value;
use std::{path::Path, sync::Arc};

pub type Result<T> = std::result::Result<T, String>;
pub struct Source {
    pub destination: Destination,
    timing: Planet,
    settings: Settings,
    curve: Curve,
    departure: DepartureSource,
}
impl Source {
    pub fn load(dir: &Path) -> Result<Arc<Self>> {
        let read = |file: &str| -> Result<Value> {
            let bytes = std::fs::read(dir.join(file)).map_err(|e| e.to_string())?;
            if bytes.len() > 16 * 1024 * 1024 {
                return Err("source asset over limit".into());
            }
            serde_json::from_slice(&bytes).map_err(|e| e.to_string())
        };
        let depot = read("original-gordion-deposit.json")?;
        let world = read("gordion-world-fixture/manifest.json")?;
        let bridge = read("original-spawn-serialized.json")?;
        let lev = &depot["typed_stock_destination"];
        let actual_order = &bridge["classes"]["StartOfRound"][0];
        let path = "Assets/Scenes/CompanyBuilding.unity";
        let key = "sharedassets3.assets:34522";
        let scene = "level7";
        if depot["schema"] != 1
            || depot["source_scene"] != scene
            || lev["ref"] != key
            || lev["fields"]["sceneName"] != "CompanyBuilding"
            || lev["fields"]["levelID"] != 3
            || lev["fields"]["PlanetName"] != "71 Gordion"
            || lev["fields"]["planetHasTime"] != 0
            || lev["fields"]["spawnEnemiesAndScrap"] != 0
            || lev["fields"]["OffsetFromGlobalTime"].as_f64() != Some(350.)
            || actual_order["id"] != "level3:6899"
            || actual_order["fields"]["levels"][3]["ref"] != key
            || world["source_scene"] != scene
            || world["scene_name"] != path
            || world["typed_selectable_level"]["source_id"] != key
            || world["typed_selectable_level"]["source_route_index"] != 3
            || world["typed_selectable_level"]["build_scene_index"] != 7
            || world["typed_selectable_level"]["build_scene_path"] != path
        {
            return Err("unbound original Gordion scene/route".into());
        }
        let game = dir.join("original-gameplay-serialized.json");
        let runtime = AssetInput::load(&game)?;
        let stock = runtime
            .levels
            .iter()
            .find(|v| v.id == 3 && v.scene == "CompanyBuilding" && v.name == "71 Gordion")
            .ok_or("missing stock untimed planet")?;
        let timing = stock.timing;
        if timing.has_time || timing.speed != 1. || timing.offset != 350. {
            return Err("Gordion local route would unexpectedly have a running day".into());
        }
        let departure = DepartureSource::load(dir.join("original-crew-departure.json"))?;
        Ok(Arc::new(Self {
            destination: Destination {
                route_index: 3,
                serialized_level_id: 3,
                level_asset_ref: key.into(),
                planet_name: stock.name.clone(),
                scene_name: stock.scene.clone(),
                unity_project_path: path.into(),
                serialized_scene: scene.into(),
            },
            timing,
            settings: runtime.settings,
            curve: runtime.curve,
            departure,
        }))
    }
    pub fn clock_settings(&self) -> Settings {
        self.settings
    }
    pub fn clock_planet(&self) -> Planet {
        self.timing
    }
}

#[derive(Clone, Debug)]
pub struct CrewObservation {
    pub visit: u64,
    pub source: Destination,
    pub source_scene_at_additive_index_one: bool,
    pub loaded_scenes: u16,
    pub connected_players: u16,
    pub host: bool,
    pub challenge: bool,
    pub source_ship_has_landed_before_manual_leave: bool,
    pub original_manual_leave_callback_delivered: bool,
    pub moving_global_time_forward: bool,
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct ShipObservation {
    pub visit: u64,
    pub source_scene_count: u16,
    pub observed_local_players: u16,
    pub connected_players: u16,
    pub loaded_scene7_on_gpu_or_physics: bool,
    pub dungeon_generating: bool,
    pub route_or_credit_delivery_pending: bool,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BoardingAtSourceCallback {
    pub local_alive: bool,
    pub is_in_elevator: bool,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SceneUnload {
    pub visit: u64,
    pub route: Destination,
    pub source_additive_index: u16,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    ShipLeavePlaying,
    BeforeUnload,
    AwaitingUnloadDispatch,
    AfterUnloadNeedsFrame,
    AwaitingActualUnload,
    AwaitingEndGame,
    BeforeMonitor,
    BeforeSkippedTimedMusic,
    BeforeCleanup,
    AwaitingCleanup,
    AwaitingLocalRevive,
    BeforePassTime,
    BeforeAllRevived,
    AwaitingRevivedAcknowledgements,
    AwaitingSourceQuotaHost,
    AwaitingSourceQuotaDelivery,
    AwaitingShipReady,
    CrewFiringRequired,
    StableOrbit,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    ShipHasLeftCloseHatch,
    RequestActualAdditiveUnload,
    SourceFrameYielded,
    EndGameDeliveryDue,
    SwapMapMonitorToInfo,
    NoTimedStatsMusic,
    SourcePropsCleanupDue,
    ImmediateReviveAfterUntimedCleanup,
    DayAdvancedAndMarketRefreshDue,
    AllRevivedHostGateDue,
    SetNewProfitQuotaHostDue,
    SourceQuotaDeliveryDue(QuotaBroadcast),
    OriginalCrewFiringDue,
    AllPlayersHaveRevivedReceiptDue,
    SetShipReadyToLandAndAutoSave,
}
pub struct RolloverInputs<'a> {
    /// Original TimeOfDay quota-start furniture cache in source order. This
    /// is not live scene furniture after shopping. Empty is allowed only as
    /// an observed empty source list.
    pub original_quota_start_furniture_luck: &'a [f32],
    /// The actual original Unity draw or an explicitly recorded replay input.
    /// No local RNG fallback replaces UnityEngine.Random.Range.
    pub original_range_zero_to_one: f32,
}
pub struct GordionReturn {
    source: Arc<Source>,
    phase: Phase,
    visit: u64,
    cursor: f32,
    elapsed: f32,
    quota: Quota,
    clock: Clock,
    pending_rollover: Option<QuotaBroadcast>,
    verified_paid_session_stats: Option<i32>,
    settlement: Option<Settlement>,
    ship_ready: Option<ShipObservation>,
    adjustment: ReturnAdjustment,
    unload_verified: bool,
    mobile_hud_day_display_due: bool,
}
impl GordionReturn {
    /// Authoritative adapter seam only, not a Unity or GPU scene runner.
    /// already_credited_quota is the actual post-desk economy; this does not
    /// call the desk, accept a synthetic sell command or mint a receipt.
    pub fn start_after_manual_leave(
        source: Arc<Source>,
        observed: CrewObservation,
        clock: Clock,
        already_credited_quota: Quota,
    ) -> Result<Self> {
        if observed.visit == 0
            || observed.source != source.destination
            || !observed.source_scene_at_additive_index_one
            || observed.loaded_scenes != 2
            || observed.connected_players != 1
            || !observed.host
            || observed.challenge
            || !observed.source_ship_has_landed_before_manual_leave
            || !observed.original_manual_leave_callback_delivered
            || observed.moving_global_time_forward
            || !clock.global.is_finite()
            || !clock.end_global.is_finite()
            || !already_credited_quota.time_left.is_finite()
            || !already_credited_quota.buying_rate.is_finite()
            || already_credited_quota.target < 0
            || already_credited_quota.fulfilled_count < 0
            || !(0..=100_000_000).contains(&already_credited_quota.credits)
        {
            return Err("no source-proved solo manual return from landed untimed Gordion".into());
        }
        Ok(Self {
            source,
            phase: Phase::ShipLeavePlaying,
            visit: observed.visit,
            cursor: 0.,
            elapsed: 0.,
            quota: already_credited_quota,
            clock,
            pending_rollover: None,
            verified_paid_session_stats: None,
            settlement: None,
            ship_ready: None,
            adjustment: ReturnAdjustment::Unchanged,
            unload_verified: false,
            mobile_hud_day_display_due: false,
        })
    }
    pub fn phase(&self) -> Phase {
        self.phase
    }
    pub fn quota(&self) -> Quota {
        self.quota
    }
    pub fn verified_sale_stats_scrap_value_collected(&self) -> Option<i32> {
        self.verified_paid_session_stats
    }
    pub fn clock(&self) -> Clock {
        self.clock
    }
    pub fn source_clip(&self) -> (&str, f32) {
        (
            self.source.departure.clip_ref(),
            self.source.departure.callback_seconds(),
        )
    }
    pub fn clock_advances_on_company_moon(&self) -> bool {
        false
    }
    pub fn moving_day_display_was_requested(&self) -> bool {
        self.mobile_hud_day_display_due
    }
    fn see(&self, p: Phase) -> Result<()> {
        if self.phase != p {
            Err(format!("wanted Gordion {p:?}, currently {:?}", self.phase))
        } else {
            Ok(())
        }
    }
    fn go(&mut self, p: Phase) {
        self.phase = p;
        self.elapsed = 0.;
    }
    fn scene_observed(&self, s: ShipObservation) -> Result<()> {
        if s.visit != self.visit
            || s.source_scene_count != 1
            || s.connected_players != 1
            || s.observed_local_players < 1
            || s.loaded_scene7_on_gpu_or_physics
            || s.dungeon_generating
            || s.route_or_credit_delivery_pending
        {
            Err("Gordion world/unconfirmed economy is still resident".into())
        } else {
            Ok(())
        }
    }
    pub fn advance_original_departure_clip(
        &mut self,
        clip: &str,
        seconds: f32,
        at_named_event: Option<BoardingAtSourceCallback>,
    ) -> Result<Option<Event>> {
        self.see(Phase::ShipLeavePlaying)?;
        let (original, event) = self.source_clip();
        if clip != original
            || !seconds.is_finite()
            || seconds < self.cursor
            || seconds > self.source.departure.clip_end_seconds()
        {
            return Err("bad original Gordion departure clip cursor".into());
        }
        if seconds < event {
            self.cursor = seconds;
            return Ok(None);
        }
        if at_named_event
            != Some(BoardingAtSourceCallback {
                local_alive: true,
                is_in_elevator: true,
            })
        {
            return Err("untimed survivor branch needs actual :7498 aboard actor".into());
        }
        self.cursor = seconds;
        self.go(Phase::BeforeUnload);
        Ok(Some(Event::ShipHasLeftCloseHatch))
    }
    pub fn advance_managed_wait(&mut self, dt: f32) -> Result<Option<Event>> {
        if !dt.is_finite() || dt < 0. || !(self.elapsed + dt).is_finite() {
            return Err("invalid Gordion transition delta".into());
        }
        use Phase::*;
        let (wait, p, event) = match self.phase {
            BeforeUnload => (
                2.,
                AwaitingUnloadDispatch,
                Event::RequestActualAdditiveUnload,
            ),
            BeforeMonitor => (1., BeforeSkippedTimedMusic, Event::SwapMapMonitorToInfo),
            BeforeSkippedTimedMusic => (0.75, BeforeCleanup, Event::NoTimedStatsMusic),
            BeforeCleanup => (0.25, AwaitingCleanup, Event::SourcePropsCleanupDue),
            BeforePassTime => (3., BeforeAllRevived, Event::DayAdvancedAndMarketRefreshDue),
            BeforeAllRevived => (
                1.7,
                AwaitingRevivedAcknowledgements,
                Event::AllRevivedHostGateDue,
            ),
            _ => return Err(format!("Gordion has no managed wait in {:?}", self.phase)),
        };
        if self.elapsed + dt < wait {
            self.elapsed += dt;
            return Ok(None);
        }
        if self.phase == BeforePassTime {
            // PassTimeToNextDay retains the existing globalTimeAtEndOfDay
            // on a non-timed route. Only the <=0 cached-days exception
            // subtracts its original delta, without generating a new day here.
            self.clock.finish_day(
                self.source.settings,
                self.source.timing,
                &mut self.quota,
                false,
            );
        }
        self.go(p);
        Ok(Some(event))
    }
    pub fn unload_request(&self) -> Option<SceneUnload> {
        (self.phase == Phase::AwaitingUnloadDispatch).then(|| SceneUnload {
            visit: self.visit,
            route: self.source.destination.clone(),
            source_additive_index: 1,
        })
    }
    pub fn acknowledge_original_unload_dispatch(&mut self, r: &SceneUnload) -> Result<()> {
        self.see(Phase::AwaitingUnloadDispatch)?;
        if Some(r) != self.unload_request().as_ref() {
            return Err("mismatched Gordion unload request".into());
        }
        self.go(Phase::AfterUnloadNeedsFrame);
        Ok(())
    }
    pub fn observe_next_source_frame(&mut self) -> Result<Event> {
        self.see(Phase::AfterUnloadNeedsFrame)?;
        self.go(Phase::AwaitingActualUnload);
        Ok(Event::SourceFrameYielded)
    }
    pub fn acknowledge_actual_unload(&mut self, s: ShipObservation) -> Result<Event> {
        self.see(Phase::AwaitingActualUnload)?;
        self.scene_observed(s)?;
        self.unload_verified = true;
        self.go(Phase::AwaitingEndGame);
        Ok(Event::EndGameDeliveryDue)
    }
    pub fn receive_end_game(&mut self, crew: u16, living: u16) -> Result<()> {
        self.see(Phase::AwaitingEndGame)?;
        if crew != 1 || living != 1 {
            return Err("Gordion casualty/co-op branch not covered".into());
        }
        self.clock.local = 0.;
        self.go(Phase::BeforeMonitor);
        Ok(())
    }
    pub fn observe_original_cleanup_done(&mut self, s: ShipObservation) -> Result<Event> {
        self.see(Phase::AwaitingCleanup)?;
        self.scene_observed(s)?;
        // Untimed planet bypasses *both* LevelResults and the stock wait 8.
        self.go(Phase::AwaitingLocalRevive);
        Ok(Event::ImmediateReviveAfterUntimedCleanup)
    }
    pub fn observe_revived_local_survivor(&mut self, s: ShipObservation) -> Result<()> {
        self.see(Phase::AwaitingLocalRevive)?;
        self.scene_observed(s)?;
        self.go(Phase::BeforePassTime);
        Ok(())
    }
    pub fn observe_all_players_have_revived_host_gate(
        &mut self,
        s: ShipObservation,
        revived_players: u16,
    ) -> Result<Event> {
        self.see(Phase::AwaitingRevivedAcknowledgements)?;
        self.scene_observed(s)?;
        if revived_players != 1 {
            return Err("original revived player predicate not met".into());
        }
        if self.quota.target.wrapping_sub(self.quota.sold) <= 0 {
            self.go(Phase::AwaitingSourceQuotaHost);
            Ok(Event::SetNewProfitQuotaHostDue)
        } else if self.quota.time_left <= 0. {
            self.go(Phase::CrewFiringRequired);
            Ok(Event::OriginalCrewFiringDue)
        } else {
            self.go(Phase::AwaitingShipReady);
            Ok(Event::AllPlayersHaveRevivedReceiptDue)
        }
    }
    pub fn calculate_original_host_quota(&mut self, inputs: RolloverInputs<'_>) -> Result<Event> {
        self.see(Phase::AwaitingSourceQuotaHost)?;
        if !inputs.original_range_zero_to_one.is_finite()
            || !(0. ..=1.).contains(&inputs.original_range_zero_to_one)
            || inputs.original_quota_start_furniture_luck.len() > 4096
            || inputs
                .original_quota_start_furniture_luck
                .iter()
                .any(|v| !v.is_finite())
        {
            return Err("missing original quota random/furniture input".into());
        }
        let luck = inputs
            .original_quota_start_furniture_luck
            .iter()
            .fold(0.0f32, |acc, &v| (acc + v).clamp(-0.5, 1.));
        let next = self.quota.rollover_host(
            self.source.settings,
            luck,
            inputs.original_range_zero_to_one,
            |value| self.source.curve.evaluate(value),
        );
        self.pending_rollover = Some(next);
        self.go(Phase::AwaitingSourceQuotaDelivery);
        Ok(Event::SourceQuotaDeliveryDue(next))
    }
    pub fn receive_original_local_quota_broadcast(&mut self, p: QuotaBroadcast) -> Result<Event> {
        self.see(Phase::AwaitingSourceQuotaDelivery)?;
        if Some(p) != self.pending_rollover {
            return Err("mismatched original quota broadcast".into());
        }
        let old_credits = self.quota.credits;
        self.quota.apply_quota_broadcast(self.source.settings, p);
        self.adjustment = ReturnAdjustment::QuotaApplied {
            net_bonus: self.quota.credits - old_credits,
            new_target: p.target,
            completed: p.fulfilled_count,
        };
        self.pending_rollover = None;
        self.go(Phase::AwaitingShipReady);
        Ok(Event::AllPlayersHaveRevivedReceiptDue)
    }
    pub fn receive_original_set_ship_ready_to_land(&mut self, s: ShipObservation) -> Result<Event> {
        self.see(Phase::AwaitingShipReady)?;
        self.scene_observed(s)?;
        if !self.unload_verified || self.pending_rollover.is_some() {
            return Err("no actual unload and settled original quota".into());
        }
        self.ship_ready = Some(s);
        self.go(Phase::StableOrbit);
        Ok(Event::SetShipReadyToLandAndAutoSave)
    }
    pub fn sealed_stable_orbit_observation(&self) -> Result<StableGordionOrbit> {
        self.see(Phase::StableOrbit)?;
        Ok(StableGordionOrbit {
            visit: self.visit,
            route: self.source.destination.clone(),
            quota: self.quota,
            clock: self.clock,
            sale_stats: self.verified_paid_session_stats,
            settlement: self.settlement.clone(),
            adjustment: self.adjustment,
            ship_ready: self.ship_ready.ok_or("missing final ship observation")?,
        })
    }
}

/// The phase machine seals this observation. Only a verified cleared payment
/// can use the separate paid save adapter. This token never writes a slot.
pub struct StableGordionOrbit {
    visit: u64,
    route: Destination,
    quota: Quota,
    clock: Clock,
    sale_stats: Option<i32>,
    settlement: Option<Settlement>,
    ship_ready: ShipObservation,
    adjustment: ReturnAdjustment,
}
impl StableGordionOrbit {
    pub fn visit(&self) -> u64 {
        self.visit
    }
    pub fn route(&self) -> &Destination {
        &self.route
    }
    pub fn quota(&self) -> Quota {
        self.quota
    }
    pub fn verified_sale_stats_scrap_value_collected(&self) -> Option<i32> {
        self.sale_stats
    }
    pub fn clock(&self) -> Clock {
        self.clock
    }
}
