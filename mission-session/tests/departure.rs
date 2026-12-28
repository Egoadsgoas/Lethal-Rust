use lre_original_mission_session::{
    assets::Sources,
    departure::{
        AboardAtElevatorFullyRunning, ActualOrbitSceneObservation, DepartureCause, DepartureSource,
        Event, ReturnFlight, ReturnPhase,
    },
    replay::author_landing,
    Destination, MissionSession,
};
use std::path::Path;
const ASSETS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../assets");
pub fn observation() -> ActualOrbitSceneObservation {
    ActualOrbitSceneObservation {
        source_scene_count: 1,
        fully_loaded_players: 1,
        connected_players: 1,
        dungeons_generating: false,
        route_or_credit_delivery_pending: false,
        host: true,
    }
}
pub fn source() -> DepartureSource {
    DepartureSource::load(Path::new(ASSETS).join("original-crew-departure.json")).unwrap()
}
pub fn landed(with_purchase: bool) -> (MissionSession, Destination, f32, f32) {
    let source = Sources::load(Path::new(ASSETS), 1).unwrap();
    let mut m = MissionSession::new(source.clone());
    if with_purchase {
        m.submit_terminal("buy flashlight 2").unwrap();
        m.submit_terminal("confirm").unwrap();
    }
    m.submit_terminal("route experimentation").unwrap();
    m.submit_terminal("confirm").unwrap();
    assert_eq!(m.credits(), if with_purchase { 30 } else { 60 });
    let arrival = author_landing(source.clone(), &mut m).unwrap();
    m.advance_frame(2.).unwrap();
    m.local_crew_touchdown().unwrap();
    (
        m,
        arrival.destination,
        source.lever_hold_seconds(),
        source.lever_animation_seconds(),
    )
}
pub fn manual(f: &mut ReturnFlight, hold: f32, anim: f32) {
    assert!(!f.manual_hold(hold, true).unwrap());
    assert!(f.manual_hold(1. / 60., true).unwrap());
    assert!(f.manual_special_done(anim.next_down()).is_err());
    assert_eq!(
        f.manual_special_done(anim).unwrap(),
        Event::ShipLeaveTrigger
    );
}
pub fn out(f: &mut ReturnFlight, d: &Destination, inside: bool) {
    let src = source();
    assert_eq!(
        f.source_clip_cursor(src.clip_ref(), src.callback_seconds().next_down(), None)
            .unwrap(),
        None
    );
    assert!(f
        .source_clip_cursor(src.clip_ref(), src.callback_seconds(), None)
        .is_err());
    assert_eq!(
        f.source_clip_cursor(
            src.clip_ref(),
            src.callback_seconds(),
            Some(AboardAtElevatorFullyRunning {
                alive_before_callback: true,
                source_is_in_elevator: inside
            })
        )
        .unwrap(),
        Some(Event::ShipHasLeft)
    );
    assert_ne!(src.callback_seconds(), src.nominal_visual_exit_seconds());
    assert_ne!(src.nominal_visual_exit_seconds(), src.clip_end_seconds());
    assert!(f.unload_request().is_none());
    let wall = 2.0_f32.next_down();
    assert_eq!(f.advance_coroutine_wait(wall).unwrap(), None);
    assert!(f.unload_request().is_none());
    assert_eq!(
        f.advance_coroutine_wait(2. - wall).unwrap(),
        Some(Event::RequestRealSceneUnload)
    );
    assert_eq!(f.unload_request().unwrap().destination, *d);
    assert!(f.acknowledge_original_unloaded(d, observation()).is_err());
    assert!(f.acknowledge_unload_dispatched(d, 0).is_err());
    f.acknowledge_unload_dispatched(d, 1).unwrap();
    assert!(f.acknowledge_original_unloaded(d, observation()).is_err());
    assert_eq!(
        f.observe_next_source_frame().unwrap(),
        Event::SourceFrameYielded
    );
    assert!(f
        .acknowledge_original_unloaded(
            d,
            ActualOrbitSceneObservation {
                fully_loaded_players: 0,
                ..observation()
            }
        )
        .is_err());
    assert_eq!(
        f.acknowledge_original_unloaded(d, observation()).unwrap(),
        Event::EndOfGameReceiptAllowed
    );
}
pub fn revive(f: &mut ReturnFlight, d: &Destination) {
    assert_eq!(
        f.advance_coroutine_wait(1.).unwrap(),
        Some(Event::StatsDisplayDue)
    );
    assert_eq!(
        f.advance_coroutine_wait(0.75).unwrap(),
        Some(Event::StatsMusicDue)
    );
    assert_eq!(
        f.advance_coroutine_wait(0.25).unwrap(),
        Some(Event::CleanupDue)
    );
    assert!(f.advance_coroutine_wait(30.).is_err());
    f.acknowledge_end_of_round_cleanup(d).unwrap();
    assert_eq!(
        f.advance_coroutine_wait(8.).unwrap(),
        Some(Event::ReviveRequested)
    );
    assert!(f.acknowledge_actual_local_revive(1, 0).is_err());
    f.acknowledge_actual_local_revive(1, 1).unwrap();
}
pub fn stable(f: &mut ReturnFlight) {
    assert_eq!(
        f.advance_coroutine_wait(3.).unwrap(),
        Some(Event::DayAdvanced)
    );
    assert_eq!(
        f.advance_coroutine_wait(1.7).unwrap(),
        Some(Event::ReviveHostGateDue)
    );
    assert!(!f.crew().in_ship_phase && !f.crew().leaving);
    assert!(f.stable_checkpoint_evidence().is_err());
    assert!(f.acknowledge_all_revived_host_gate(0, 1).is_err());
    assert_eq!(
        f.acknowledge_all_revived_host_gate(1, 1).unwrap(),
        Event::AllPlayersHaveRevivedDeliveryDue
    );
    assert!(f.stable_checkpoint_evidence().is_err());
    assert!(f
        .acknowledge_ship_ready_after_revive(ActualOrbitSceneObservation {
            dungeons_generating: true,
            ..observation()
        })
        .is_err());
    assert_eq!(
        f.acknowledge_ship_ready_after_revive(observation())
            .unwrap(),
        Event::ShipReadyToLandAndAutoSave
    );
}

#[test]
fn actual_departure_event_and_surviving_host_gate_preserve_economy_and_day() {
    let (m, d, hold, anim) = landed(true);
    let at_landed = m.clock();
    let expected = (m.quota().time_left - (m.clock().end_global - m.clock().global)).to_bits();
    let mut f = m.into_return_flight(source()).unwrap();
    assert!(f.stable_checkpoint_evidence().is_err());
    assert!(f.acknowledge_clock_departure().is_err());
    assert!(f
        .source_clip_cursor("sharedassets3.assets:1298", 13., None)
        .is_err());
    assert!(f.manual_hold(0.8, false).is_ok_and(|ready| !ready));
    manual(&mut f, hold, anim);
    assert_eq!(f.cause(), Some(DepartureCause::ManualHostLever));
    assert!(!f.crew().landed && f.crew().leaving && !f.crew().in_ship_phase);
    assert!(f.advance_coroutine_wait(19.).is_err());
    f.advance_live_clock(1.).unwrap();
    assert!((f.clock().global - at_landed.global - 1.4).abs() < 0.00001);
    out(&mut f, &d, true);
    assert_eq!(f.ship_flags(), (false, true));
    assert!(f.end_of_game_delivered(1, 0).is_err());
    f.end_of_game_delivered(1, 1).unwrap();
    assert!(f.advance_live_clock(1.).is_err());
    revive(&mut f, &d);
    assert!(!f.crew().in_ship_phase);
    stable(&mut f);
    assert_eq!(f.phase(), ReturnPhase::StableOrbit);
    assert_eq!(f.quota().time_left.to_bits(), expected);
    assert_eq!(f.quota().credits, 30);
    assert_eq!(f.clock().global, 100.);
    assert!(f.lever_interactable());
    assert_eq!(f.stable_checkpoint_evidence().unwrap().destination(), &d);
    assert!(f
        .acknowledge_ship_ready_after_revive(observation())
        .is_err());
}

#[test]
fn true_clock_midnight_receipt_not_manual_or_repeat_and_aboard_distinct() {
    let (mut m, d, hold, _) = landed(false);
    let t = m.advance_frame(1000.).unwrap();
    assert!(t.crew_departure_requested && t.clock.unwrap().request_auto_departure);
    let mut f = m.into_return_flight(source()).unwrap();
    assert!(f.manual_hold(hold + 1., true).is_err());
    assert_eq!(
        f.acknowledge_clock_departure().unwrap(),
        Event::ShipLeaveTrigger
    );
    assert_eq!(f.cause(), Some(DepartureCause::ClockMidnight));
    assert!(f.crew().left_automatically);
    assert!(f.acknowledge_clock_departure().is_err());
    out(&mut f, &d, true);
    f.end_of_game_delivered(1, 1).unwrap();
    revive(&mut f, &d);
    stable(&mut f);
    assert!(!f.crew().left_automatically);
}

#[test]
fn stranded_actor_and_nonexistent_landed_boundary_never_save() {
    let src = Sources::load(Path::new(ASSETS), 1).unwrap();
    let fresh = MissionSession::new(src);
    assert!(fresh.into_return_flight(source()).is_err());
    let (m, d, hold, anim) = landed(false);
    let mut f = m.into_return_flight(source()).unwrap();
    manual(&mut f, hold, anim);
    out(&mut f, &d, false);
    assert!(f.end_of_game_delivered(1, 1).is_err());
    f.end_of_game_delivered(1, 0).unwrap();
    revive(&mut f, &d);
    assert_eq!(
        f.advance_coroutine_wait(3.).unwrap(),
        Some(Event::CasualtyPenaltyDue)
    );
    assert_eq!(f.phase(), ReturnPhase::CasualtyPenaltyRequired);
    assert!(f.stable_checkpoint_evidence().is_err());
    assert!(f
        .acknowledge_ship_ready_after_revive(observation())
        .is_err());
}

fn continue_checkpoint(m: MissionSession, d: &Destination, hold: f32, anim: f32) -> ReturnFlight {
    let mut f = m.into_return_flight(source()).unwrap();
    assert!(f.continue_same_moon().is_err());
    manual(&mut f, hold, anim);
    out(&mut f, d, true);
    f.end_of_game_delivered(1, 1).unwrap();
    revive(&mut f, d);
    stable(&mut f);
    f
}
fn land_again(m: &mut MissionSession, hold: f32, anim: f32) {
    m.advance_lever_cooldown(1.0 / 60.).unwrap();
    assert!(m.mission_lever_can_hold());
    assert!(matches!(
        m.hold_lever(hold).unwrap(),
        lre_original_mission_session::HoldEvent::Waiting { .. }
    ));
    assert!(matches!(
        m.hold_lever(1.0 / 60.).unwrap(),
        lre_original_mission_session::HoldEvent::BeginSpecialAnimation { .. }
    ));
    let request = m.local_lever_animation_done(anim).unwrap();
    assert!(request.additive_request && !request.scene_loaded);
    assert!(!request.source_requested_lobby_exit);
    assert_eq!(request.destination.serialized_scene, "level4");
    assert_eq!(request.source_dropship_ref.as_deref(), Some("level4:4982"));
    m.local_scene_ready(&request.destination).unwrap();
    assert!(m.advance_frame(40.0).unwrap().supply.launch.is_none());
    m.local_opening_started().unwrap();
    m.local_timed_doors_enabled().unwrap();
    m.local_crew_touchdown().unwrap();
}

#[test]
fn same_destination_and_paid_undispatched_queue_continue_once_without_a_first_day_reset() {
    use lre_original_mission_flow::dropship::Launch;
    let (m, d, hold, anim) = landed(true);
    assert_eq!(m.paid_slots(), &[1, 1]);
    let mut f = continue_checkpoint(m, &d, hold, anim);
    let sealed = f.stable_checkpoint_evidence().unwrap();
    let resumed = f.continue_same_moon().unwrap();
    assert_eq!(resumed.unclaimed_moon_payload_not_requeued(), 0);
    assert!(f.continue_same_moon().is_err());
    assert!(f.stable_checkpoint_evidence().is_ok());
    let mut next = resumed.into_session();
    assert_eq!(next.selected_destination(), Some(&d));
    assert_eq!(next.quota(), sealed.quota());
    assert_eq!(next.credits(), 30);
    assert_eq!(next.paid_slots(), &[1, 1]);
    assert!(next.local_route_ready(&d).is_err());
    assert!(next.submit_terminal("buy flashlight 2").is_err());
    assert_eq!(next.credits(), 30);
    let route_before = next.selected_destination().cloned();
    // Same moon was already selected in StartOfRound; don't rerun a travel
    // request, regenerate the first-day register, or consume a second fee.
    let offer = next.submit_terminal("route experimentation").unwrap();
    if offer["event"]["type"] == "routeOffer" || offer["event"]["type"] == "routeMenu" {
        let _ = next.submit_terminal("confirm");
    }
    assert_eq!(next.selected_destination().cloned(), route_before);
    assert_ne!(
        next.phase(),
        lre_original_mission_session::Phase::RouteRequested
    );
    assert_eq!(next.clock().global, 100.);
    land_again(&mut next, hold, anim);
    assert!(next.advance_frame(20.).unwrap().supply.launch.is_none());
    assert_eq!(
        next.advance_frame(1. / 60.).unwrap().supply.launch,
        Some(Launch::Items)
    );
    let sources = Sources::load(Path::new(ASSETS), 1).unwrap();
    let clip = sources.delivery();
    assert!(next
        .local_dropship_clip_time(&clip.animation_clip_ref, clip.landed_at)
        .unwrap());
    let items = next.open_supply().unwrap();
    assert_eq!(items.len(), 2);
    assert!(items
        .iter()
        .all(|i| i.prefab_ref == "sharedassets1.assets:6302"));
    assert!(next.open_supply().is_err());
    assert_eq!(next.credits(), 30);
}

#[test]
fn previous_dropship_payload_does_not_duplicate_at_next_landing() {
    let (mut m, d, hold, anim) = landed(true);
    assert!(m.advance_frame(21.).unwrap().supply.launch.is_some());
    assert!(m.paid_slots().is_empty());
    let mut f = continue_checkpoint(m, &d, hold, anim);
    let resumed = f.continue_same_moon().unwrap();
    assert_eq!(resumed.unclaimed_moon_payload_not_requeued(), 2);
    let mut next = resumed.into_session();
    assert!(next.paid_slots().is_empty());
    assert!(next.collected().is_empty());
    land_again(&mut next, hold, anim);
    assert!(next.advance_frame(41.).unwrap().supply.launch.is_none());
    assert_eq!(next.credits(), 30);
}

#[test]
fn source_local_survivor_reset_keeps_body_position_yaw_stance_stamina_and_actual_inventory() {
    use lre_original_mission_session::continuation::SurvivorPlayer;
    let held = Box::new(("sharedassets1.assets:6302", 50, 0.612f32));
    let original = &*held as *const _;
    let mut player = SurvivorPlayer {
        controlled: true,
        dead: false,
        in_elevator: true,
        in_special_animation: false,
        transform_position: [4., 0.2, -6.],
        body_local_euler: [-10., 33., -8.],
        camera_local_euler: [23., 36., 0.45],
        health: 12,
        previously_injured: true,
        critically_injured: true,
        bleeding_heavily: true,
        limp_animator_flag: true,
        climbing_ladder: true,
        clamp_look: true,
        vehicle_animation: true,
        override_poison: true,
        disable_move: true,
        controller_enabled: false,
        disable_look: true,
        disable_interact: true,
        night_vision_radar: true,
        sprint_meter: 0.31,
        crouching: true,
        carry_weight: 1.021,
        inventory: held,
    };
    player.apply_original_local_revive().unwrap();
    assert_eq!(player.transform_position, [4., 0.2, -6.]);
    assert_eq!(player.body_local_euler, [0., 33., 0.]);
    assert_eq!(player.camera_local_euler, [23., 0., 0.45]);
    assert_eq!(player.health, 100);
    assert!(player.controller_enabled && player.crouching && player.in_elevator);
    assert!(![
        player.climbing_ladder,
        player.override_poison,
        player.critically_injured,
        player.previously_injured,
        player.night_vision_radar,
        player.limp_animator_flag,
        player.disable_move,
        player.disable_look,
        player.disable_interact,
        player.vehicle_animation,
        player.clamp_look,
        player.bleeding_heavily
    ]
    .into_iter()
    .any(|b| b));
    assert_eq!(player.sprint_meter, 0.31);
    assert_eq!(player.carry_weight, 1.021);
    assert_eq!(&*player.inventory as *const _, original);
    player.dead = true;
    player.health = 0;
    assert!(player.apply_original_local_revive().is_err());
    assert_eq!(player.health, 0);
}

#[test]
fn actual_catalogue_market_refresh_at_day_change_controls_next_purchase() {
    use lre_original_integration::{
        market::{SaleCatalogue, SourceMonthDay},
        Game,
    };
    let dir = Path::new(ASSETS);
    let game = Game::load(&dir.join("original-gameplay-serialized.json")).unwrap();
    let sale = SaleCatalogue::from_extracted(&game, dir.join("original-terminal-sale-fields.json"))
        .unwrap();
    let day = SourceMonthDay { month: 12, day: 21 };
    let prior = [100; 16];
    // This is an explicit test seed using the real stock catalogue, NOT the
    // serialized Level3 randomMapSeed or a claim about a live game RNG.
    let seed = (-1024..1024)
        .find(|&seed| sale.day_change(seed, day, &prior).unwrap().slots[1] < 100)
        .unwrap();
    let (m, d, h, a) = landed(true);
    let mut f = m.into_return_flight(source()).unwrap();
    manual(&mut f, h, a);
    out(&mut f, &d, true);
    f.end_of_game_delivered(1, 1).unwrap();
    revive(&mut f, &d);
    assert!(f
        .record_market_refresh_at_day_change(&sale, seed, day, &prior)
        .is_err());
    assert_eq!(
        f.advance_coroutine_wait(3.).unwrap(),
        Some(Event::DayAdvanced)
    );
    assert!(f
        .record_market_refresh_at_day_change(&sale, seed, day, &[100])
        .is_err());
    let refresh = f
        .record_market_refresh_at_day_change(&sale, seed, day, &prior)
        .unwrap();
    let observed_sale = refresh.slots[1];
    assert!(observed_sale < 100);
    assert!(f
        .record_market_refresh_at_day_change(&sale, seed, day, &prior)
        .is_err());
    f.advance_coroutine_wait(1.7).unwrap();
    f.acknowledge_all_revived_host_gate(1, 1).unwrap();
    f.acknowledge_ship_ready_after_revive(observation())
        .unwrap();
    assert!(f
        .record_market_refresh_at_day_change(&sale, seed, day, &prior)
        .is_err());
    let mut resumed = f.continue_same_moon().unwrap().into_session();
    assert_eq!(resumed.credits(), 30);
    assert_eq!(resumed.paid_slots(), &[1, 1]);
    let quote = resumed.submit_terminal("buy flashlight 2").unwrap();
    let exact = (15.0 * (observed_sale as f32 / 100.0) * 2.0) as i32;
    assert_eq!(quote["event"]["cost"], exact);
    assert_eq!(
        resumed.submit_terminal("confirm").unwrap()["event"]["type"],
        "itemsQueued"
    );
    assert_eq!(resumed.credits(), 30 - exact);
    assert_eq!(resumed.paid_slots(), &[1, 1, 1, 1]);
}
