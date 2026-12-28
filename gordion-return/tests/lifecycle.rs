use lre_original_gordion_return::{
    BoardingAtSourceCallback, CrewObservation, Event, GordionReturn, Phase, RolloverInputs,
    ShipObservation, Source,
};
use lre_original_runtime::quota::{Clock, Quota, QuotaBroadcast};
use std::path::Path;
const ASSETS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../assets");
fn source() -> std::sync::Arc<Source> {
    Source::load(Path::new(ASSETS)).unwrap()
}
fn ship() -> ShipObservation {
    ShipObservation {
        visit: 43,
        source_scene_count: 1,
        observed_local_players: 1,
        connected_players: 1,
        loaded_scene7_on_gpu_or_physics: false,
        dungeon_generating: false,
        route_or_credit_delivery_pending: false,
    }
}
fn start(sold: i32, deadline: f32) -> GordionReturn {
    let source = source();
    assert!(!source.clock_planet().has_time);
    assert_eq!(source.destination.route_index, 3);
    assert_eq!(source.destination.serialized_scene, "level7");
    let mut q = Quota::new(source.clock_settings());
    q.sold = sold;
    // Explicit isolated witness of a post-sale ledger. No desk or item spawned.
    q.credits = 197;
    q.time_left = deadline;
    q.refresh_deadline(source.clock_settings());
    let pos = CrewObservation {
        visit: 43,
        source: source.destination.clone(),
        source_scene_at_additive_index_one: true,
        loaded_scenes: 2,
        connected_players: 1,
        host: true,
        challenge: false,
        source_ship_has_landed_before_manual_leave: true,
        original_manual_leave_callback_delivered: true,
        moving_global_time_forward: false,
    };
    let clock = Clock {
        global: 100.,
        end_global: 1120.,
        local: 450.,
        ..Clock::default()
    };
    GordionReturn::start_after_manual_leave(source, pos, clock, q).unwrap()
}
fn advance_to_host(r: &mut GordionReturn) {
    let (clip, seconds) = r.source_clip();
    let clip = clip.to_owned();
    assert_eq!(
        r.advance_original_departure_clip(&clip, seconds.next_down(), None)
            .unwrap(),
        None
    );
    assert!(r
        .advance_original_departure_clip(&clip, seconds, None)
        .is_err());
    let aboard = Some(BoardingAtSourceCallback {
        local_alive: true,
        is_in_elevator: true,
    });
    assert_eq!(
        r.advance_original_departure_clip(&clip, seconds, aboard)
            .unwrap(),
        Some(Event::ShipHasLeftCloseHatch)
    );
    assert!(r.unload_request().is_none());
    assert_eq!(r.advance_managed_wait(1.999).unwrap(), None);
    assert_eq!(
        r.advance_managed_wait(0.01).unwrap(),
        Some(Event::RequestActualAdditiveUnload)
    );
    let request = r.unload_request().unwrap();
    assert_eq!(request.source_additive_index, 1);
    let mut wrong = request.clone();
    wrong.visit += 1;
    assert!(r.acknowledge_original_unload_dispatch(&wrong).is_err());
    r.acknowledge_original_unload_dispatch(&request).unwrap();
    assert!(r.acknowledge_actual_unload(ship()).is_err());
    assert_eq!(
        r.observe_next_source_frame().unwrap(),
        Event::SourceFrameYielded
    );
    assert!(r
        .acknowledge_actual_unload(ShipObservation {
            loaded_scene7_on_gpu_or_physics: true,
            ..ship()
        })
        .is_err());
    assert_eq!(
        r.acknowledge_actual_unload(ship()).unwrap(),
        Event::EndGameDeliveryDue
    );
    assert!(r.receive_end_game(1, 0).is_err());
    r.receive_end_game(1, 1).unwrap();
    assert_eq!(r.clock().local, 0.);
    assert_eq!(
        r.advance_managed_wait(1.).unwrap(),
        Some(Event::SwapMapMonitorToInfo)
    );
    assert_eq!(
        r.advance_managed_wait(0.75).unwrap(),
        Some(Event::NoTimedStatsMusic)
    );
    assert_eq!(
        r.advance_managed_wait(0.25).unwrap(),
        Some(Event::SourcePropsCleanupDue)
    );
    assert!(r.advance_managed_wait(8.).is_err());
    assert_eq!(
        r.observe_original_cleanup_done(ship()).unwrap(),
        Event::ImmediateReviveAfterUntimedCleanup
    );
    assert!(r.advance_managed_wait(8.).is_err());
    r.observe_revived_local_survivor(ship()).unwrap();
    assert_eq!(
        r.advance_managed_wait(3.).unwrap(),
        Some(Event::DayAdvancedAndMarketRefreshDue)
    );
    assert_eq!(
        r.advance_managed_wait(1.7).unwrap(),
        Some(Event::AllRevivedHostGateDue)
    );
    assert!(r.sealed_stable_orbit_observation().is_err());
    assert!(!r.clock_advances_on_company_moon());
    assert!(!r.moving_day_display_was_requested());
    assert_eq!(r.clock().global, 100.);
    assert!(r
        .observe_all_players_have_revived_host_gate(ship(), 0)
        .is_err());
}
#[test]
fn untimed_calendar_keeps_deadline_at_positive_days_and_skips_timed_stats() {
    let mut r = start(129, 1080.);
    advance_to_host(&mut r);
    assert_eq!(r.quota().time_left, 1080.);
    assert_eq!(
        r.observe_all_players_have_revived_host_gate(ship(), 1)
            .unwrap(),
        Event::AllPlayersHaveRevivedReceiptDue
    );
    assert!(r
        .calculate_original_host_quota(RolloverInputs {
            original_quota_start_furniture_luck: &[],
            original_range_zero_to_one: 0.5
        })
        .is_err());
    assert!(r
        .receive_original_set_ship_ready_to_land(ShipObservation {
            route_or_credit_delivery_pending: true,
            ..ship()
        })
        .is_err());
    r.receive_original_set_ship_ready_to_land(ship()).unwrap();
    let observed = r.sealed_stable_orbit_observation().unwrap();
    assert_eq!(observed.quota().credits, 197);
    assert_eq!(observed.quota().target, 130);
    assert_eq!(
        observed.route().level_asset_ref,
        "sharedassets3.assets:34522"
    );
    assert_eq!(observed.visit(), 43);
    assert!(observed.cleared_payment().is_none());
    let sources = lre_original_return_orbit_save::OrbitSources::load(Path::new(ASSETS)).unwrap();
    let slot = lre_original_progress_save::orbit::OrbitSlot::slot("qa-no-receipt").unwrap();
    let revision = slot.revision(&sources.catalog).unwrap();
    assert!(observed.prepare_paid_save(&sources, &slot, &revision).is_err());
}
#[test]
fn source_host_growth_and_one_local_broadcast_apply_in_exact_order() {
    let mut r = start(148, 1080.);
    advance_to_host(&mut r);
    assert_eq!(
        r.observe_all_players_have_revived_host_gate(ship(), 1)
            .unwrap(),
        Event::SetNewProfitQuotaHostDue
    );
    assert!(r.receive_original_set_ship_ready_to_land(ship()).is_err());
    assert!(r
        .calculate_original_host_quota(RolloverInputs {
            original_quota_start_furniture_luck: &[f32::NAN],
            original_range_zero_to_one: 0.5
        })
        .is_err());
    let Event::SourceQuotaDeliveryDue(msg) = r
        .calculate_original_host_quota(RolloverInputs {
            original_quota_start_furniture_luck: &[0.8, 0.8, -0.5],
            original_range_zero_to_one: 0.1,
        })
        .unwrap()
    else {
        panic!("no actual host response");
    };
    assert_eq!(r.quota().fulfilled_count, 1);
    assert!(r.quota().target > 130);
    assert_eq!(r.quota().time_left, 4320.);
    assert_eq!(r.quota().sold, 0);
    assert_eq!(r.quota().credits, 197);
    assert_eq!(msg.overtime, 18);
    assert!(r.receive_original_set_ship_ready_to_land(ship()).is_err());
    assert!(r
        .receive_original_local_quota_broadcast(QuotaBroadcast {
            target: msg.target + 1,
            ..msg
        })
        .is_err());
    assert_eq!(
        r.receive_original_local_quota_broadcast(msg).unwrap(),
        Event::AllPlayersHaveRevivedReceiptDue
    );
    assert!(r.receive_original_local_quota_broadcast(msg).is_err());
    assert_eq!(r.quota().time_left, 3240.);
    assert_eq!(r.quota().credits, 215);
    assert_eq!(r.quota().buying_rate, 0.3);
    assert_eq!(r.phase(), Phase::AwaitingShipReady);
    r.receive_original_set_ship_ready_to_land(ship()).unwrap();
    assert_eq!(
        r.sealed_stable_orbit_observation().unwrap().quota().target,
        msg.target
    );
}
#[test]
fn stock_zero_cached_days_uses_prior_end_global_even_for_gordion() {
    let mut r = start(129, 100.);
    advance_to_host(&mut r);
    assert_eq!(r.quota().time_left, -920.);
    assert_eq!(
        r.observe_all_players_have_revived_host_gate(ship(), 1)
            .unwrap(),
        Event::OriginalCrewFiringDue
    );
    assert!(r.sealed_stable_orbit_observation().is_err());
    assert!(r.receive_original_set_ship_ready_to_land(ship()).is_err());
}
#[test]
fn quota_completion_at_expired_deadline_beats_crew_firing() {
    let mut r = start(130, 0.);
    advance_to_host(&mut r);
    assert!(r.quota().time_left <= 0.0);
    assert_eq!(
        r.observe_all_players_have_revived_host_gate(ship(), 1)
            .unwrap(),
        Event::SetNewProfitQuotaHostDue
    );
    let Event::SourceQuotaDeliveryDue(msg) = r
        .calculate_original_host_quota(RolloverInputs {
            original_quota_start_furniture_luck: &[],
            original_range_zero_to_one: 0.0,
        })
        .unwrap()
    else {
        panic!()
    };
    assert!(msg.overtime < 0);
    r.receive_original_local_quota_broadcast(msg).unwrap();
    // Original credits clamp lower bound is the previous balance.
    assert_eq!(r.quota().credits, 197);
    assert_eq!(r.quota().time_left, 3240.);
}

#[test]
#[ignore = "run Verify-GordionReturn.ps1 for the independent .NET observations"]
fn differential_untimed_gordion_quota() {
    let source = source();
    let s = std::fs::read_to_string(std::env::var("LRE_GORDION_ORACLE").unwrap()).unwrap();
    let bits = |v: &str| f32::from_bits(u32::from_str_radix(v, 16).unwrap());
    let mut total = 0;
    let mut gates = [0usize; 3];
    for line in s.lines() {
        let c = line.split('|').collect::<Vec<_>>();
        assert_eq!(c.len(), 15);
        let mut q = Quota::new(source.clock_settings());
        q.sold = c[0].parse().unwrap();
        q.credits = c[1].parse().unwrap();
        q.time_left = bits(c[2]);
        q.fulfilled_count = c[5].parse().unwrap();
        q.refresh_deadline(source.clock_settings());
        let crew = CrewObservation {
            visit: 43,
            source: source.destination.clone(),
            source_scene_at_additive_index_one: true,
            loaded_scenes: 2,
            connected_players: 1,
            host: true,
            challenge: false,
            source_ship_has_landed_before_manual_leave: true,
            original_manual_leave_callback_delivered: true,
            moving_global_time_forward: false,
        };
        let clock = Clock {
            global: bits(c[3]),
            end_global: bits(c[4]),
            local: 450.,
            ..Clock::default()
        };
        let mut r =
            GordionReturn::start_after_manual_leave(source.clone(), crew, clock, q).unwrap();
        advance_to_host(&mut r);
        assert_eq!(
            r.quota().time_left.to_bits(),
            bits(c[8]).to_bits(),
            "case {total}"
        );
        let e = r
            .observe_all_players_have_revived_host_gate(ship(), 1)
            .unwrap();
        let kind = c[9].parse::<usize>().unwrap();
        gates[kind] += 1;
        match kind {
            0 => {
                assert_eq!(e, Event::AllPlayersHaveRevivedReceiptDue);
                r.receive_original_set_ship_ready_to_land(ship()).unwrap();
            }
            1 => {
                assert_eq!(e, Event::SetNewProfitQuotaHostDue);
                let luck = c[7].split(',').map(bits).collect::<Vec<_>>();
                let Event::SourceQuotaDeliveryDue(msg) = r
                    .calculate_original_host_quota(RolloverInputs {
                        original_quota_start_furniture_luck: &luck,
                        original_range_zero_to_one: bits(c[6]),
                    })
                    .unwrap()
                else {
                    panic!()
                };
                assert_eq!(msg.target, c[10].parse::<i32>().unwrap(), "case {total}");
                assert_eq!(msg.overtime, c[11].parse::<i32>().unwrap(), "case {total}");
                assert_eq!(
                    r.quota().time_left.to_bits(),
                    bits(c[12]).to_bits(),
                    "case {total}"
                );
                assert_eq!(r.quota().credits, q.credits);
                r.receive_original_local_quota_broadcast(msg).unwrap();
                r.receive_original_set_ship_ready_to_land(ship()).unwrap();
            }
            2 => {
                assert_eq!(e, Event::OriginalCrewFiringDue);
                assert!(r.sealed_stable_orbit_observation().is_err());
            }
            _ => panic!(),
        }
        assert_eq!(r.quota().time_left.to_bits(), bits(c[13]).to_bits());
        assert_eq!(r.quota().credits, c[14].parse::<i32>().unwrap());
        total += 1;
    }
    assert!(total >= 1500 && gates.iter().all(|n| *n > 0));
    println!("{total} C# Gordion boundaries/quotas, keep/rollover/fire = {gates:?}");
}

#[test]
fn actual_desk_receipt_owns_untimed_quota_growth_path_exactly_once() {
    use lre_original_company_sale as desk;
    use lre_original_gordion_return::desk_link::{DeskReceiptMailbox, MailboxStage};
    use lre_original_scrap_port::company::LocalActorGate;
    use std::num::NonZeroU64;
    let dir = Path::new(ASSETS);
    let s = source();
    let ds = desk::Source::load(
        &dir.join("original-gameplay-serialized.json"),
        &dir.join("original-gordion-deposit.json"),
    )
    .unwrap();
    let auth = desk::Authority {
        visit: NonZeroU64::new(43).unwrap(),
        original_level_pptr: desk::DESTINATION,
        original_desk_receiver_pptr: desk::DESK_RECEIVER,
        landed_and_active: true,
        is_server: true,
        local_client_is_host: true,
        connected_players: 1,
    };
    let mut counter = ds.open_desk(auth).unwrap();
    let actor_index = NonZeroU64::new(501).unwrap();
    // Geometry/hold/item value are isolated observations here; the fixture
    // starts no Unity, original actor/trigger or desk visual.
    counter
        .place_committed(
            auth,
            desk::PlacementCommit {
                gate_before_transfer: LocalActorGate {
                    verified_local_actor: true,
                    validated_current_pickup_and_hover: true,
                    holding_object: true,
                    grabbing_object_animation: false,
                    desk_grabbing_objects_animation: false,
                    active_child_grabbables: 0,
                },
                original_pick_collider_pptr: desk::DESK_COLLIDER,
                original_interact_trigger_pptr: desk::DESK_TRIGGER,
                original_selected_held_instance: actor_index,
                actual_placed_instance: actor_index,
                actual_parent_container_pptr: desk::DESK_CONTAINER,
                transfer_confirmed: true,
                actual_item_pptr: "sharedassets1.assets:17533",
                actual_scrap_value: 33,
            },
        )
        .unwrap();
    let door = desk::ObservedDoor {
        door_open: true,
        attacking: false,
        in_grabbing_animation: false,
    };
    assert_eq!(counter.advance_wait(auth, door, 10.).unwrap(), None);
    assert_eq!(counter.advance_wait(auth, door, 0.1).unwrap(), None);
    let hook = counter.advance_wait(auth, door, 0.1).unwrap().unwrap();
    let mut before = Quota::new(s.clock_settings());
    before.credits = 40;
    before.sold = 110;
    before.time_left = 1080.;
    before.refresh_buying_rate(s.clock_settings());
    before.refresh_deadline(s.clock_settings());
    let mut accounts = desk::Accounts {
        group_credits: 40,
        quota_fulfilled: 110,
        stats_scrap_value_collected: 38,
    };
    let event = desk::AnimationEvent {
        hook,
        animator_pptr: desk::DESK_ANIMATOR,
        clip_pptr: desk::HOOK_CLIP,
        receiver_pptr: desk::DESK_RECEIVER,
        original_method: desk::SELL_EVENT,
        authored_time_s: desk::SELL_EVENT_S,
        previous_clip_s: 1.749,
        sampled_clip_s: desk::SELL_EVENT_S,
    };
    let receipt = counter
        .pay(auth, event, before.buying_rate, &mut accounts)
        .unwrap();
    let exact_profit = (33f32 * before.buying_rate) as i32;
    assert_eq!(accounts.group_credits, 40 + exact_profit);
    assert_eq!(accounts.quota_fulfilled, 110 + exact_profit);
    assert_eq!(accounts.stats_scrap_value_collected, 38 + exact_profit);
    assert!(accounts.quota_fulfilled >= 130);
    let bad = desk::Accounts {
        group_credits: accounts.group_credits + 1,
        ..accounts
    };
    let mut mailbox = DeskReceiptMailbox::new(auth.visit);
    mailbox.store_after_pay(receipt, before, 38).unwrap();
    // Model later native frames without delivery: reading state/asking
    // for a ready object cannot advance payment, despawn or ledger.
    for _ in 0..10_000 {
        assert_eq!(mailbox.stage(), MailboxStage::AwaitingOriginalLocalDelivery);
        assert!(mailbox.take_settled_ledger().is_none());
    }
    assert!(mailbox
        .acknowledge_local_desk_frame(&mut counter, auth, true, bad)
        .is_err());
    assert!(mailbox
        .acknowledge_local_desk_frame(&mut counter, auth, false, accounts)
        .is_err());
    assert_eq!(counter.waiting_count(), 1);
    assert_eq!(mailbox.stage(), MailboxStage::AwaitingOriginalLocalDelivery);
    mailbox
        .acknowledge_local_desk_frame(&mut counter, auth, true, accounts)
        .unwrap();
    assert_eq!(
        mailbox.pending_native_despawn_roster().unwrap(),
        [actor_index]
    );
    assert!(mailbox.take_settled_ledger().is_none());
    assert!(mailbox
        .observe_absent_on_native_frame(44, &[actor_index])
        .is_err());
    assert!(mailbox.observe_absent_on_native_frame(43, &[]).is_err());
    assert_eq!(mailbox.stage(), MailboxStage::AwaitingNativeAbsence);
    mailbox
        .observe_absent_on_native_frame(43, &[actor_index])
        .unwrap();
    assert_eq!(mailbox.stage(), MailboxStage::LedgerReady);
    let ledger = mailbox.take_settled_ledger().unwrap();
    assert!(mailbox.take_settled_ledger().is_none());
    assert_eq!(mailbox.stage(), MailboxStage::Empty);
    assert_eq!(ledger.quota().credits, accounts.group_credits);
    assert_eq!(
        ledger.stats_scrap_value_collected(),
        accounts.stats_scrap_value_collected
    );
    let mut crew = CrewObservation {
        visit: 44,
        source: s.destination.clone(),
        source_scene_at_additive_index_one: true,
        loaded_scenes: 2,
        connected_players: 1,
        host: true,
        challenge: false,
        source_ship_has_landed_before_manual_leave: true,
        original_manual_leave_callback_delivered: true,
        moving_global_time_forward: false,
    };
    let clock = Clock {
        global: 100.,
        end_global: 1120.,
        local: 450.,
        ..Clock::default()
    };
    let failed = match GordionReturn::start_after_verified_desk_clearance(
        s.clone(),
        crew.clone(),
        clock,
        ledger,
    ) {
        Err(failed) => failed,
        Ok(_) => panic!("wrong visit accepted"),
    };
    crew.visit = 43;
    let mut r =
        GordionReturn::start_after_verified_desk_clearance(s, crew, clock, failed.paid).unwrap();
    advance_to_host(&mut r);
    assert_eq!(r.quota().credits, accounts.group_credits);
    assert_eq!(
        r.observe_all_players_have_revived_host_gate(ship(), 1)
            .unwrap(),
        Event::SetNewProfitQuotaHostDue
    );
    let Event::SourceQuotaDeliveryDue(msg) = r
        .calculate_original_host_quota(RolloverInputs {
            original_quota_start_furniture_luck: &[],
            original_range_zero_to_one: 0.31,
        })
        .unwrap()
    else {
        panic!()
    };
    assert_eq!(r.quota().credits, accounts.group_credits);
    r.receive_original_local_quota_broadcast(msg).unwrap();
    r.receive_original_set_ship_ready_to_land(ship()).unwrap();
    let stable = r.sealed_stable_orbit_observation().unwrap();
    let cleared = stable.cleared_payment().unwrap();
    assert_eq!(cleared.visit, auth.visit);
    assert_eq!(cleared.sequence, hook.sequence());
    assert_eq!(cleared.removed, [actor_index]);
    assert_eq!(cleared.credits_after, accounts.group_credits);
    assert_eq!(cleared.quota_after, accounts.quota_fulfilled);
    assert_eq!(
        stable.quota().credits,
        accounts.group_credits + msg.overtime
    );
    assert_eq!(
        stable.verified_sale_stats_scrap_value_collected(),
        Some(accounts.stats_scrap_value_collected)
    );
}
