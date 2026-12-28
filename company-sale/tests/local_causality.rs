use lre_original_company_sale::*;
use lre_original_scrap_port::company::{LocalActorGate, LocalReject};
use std::num::NonZeroU64;
use std::path::Path;
use std::sync::OnceLock;

fn asset(name: &str) -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../assets")
        .join(name)
}
fn source() -> &'static Source {
    static SRC: OnceLock<Source> = OnceLock::new();
    SRC.get_or_init(|| {
        Source::load(
            &asset("original-gameplay-serialized.json"),
            &asset("original-gordion-deposit.json"),
        )
        .unwrap()
    })
}
fn id(i: u64) -> NonZeroU64 {
    i.try_into().unwrap()
}
fn authority() -> Authority<'static> {
    Authority {
        visit: id(1),
        original_level_pptr: DESTINATION,
        original_desk_receiver_pptr: DESK_RECEIVER,
        landed_and_active: true,
        is_server: true,
        local_client_is_host: true,
        connected_players: 1,
    }
}
fn p(instance: u64, active: usize, item: &'static str, value: i32) -> PlacementCommit<'static> {
    PlacementCommit {
        gate_before_transfer: LocalActorGate {
            verified_local_actor: true,
            validated_current_pickup_and_hover: true,
            holding_object: true,
            grabbing_object_animation: false,
            desk_grabbing_objects_animation: false,
            active_child_grabbables: active,
        },
        original_pick_collider_pptr: DESK_COLLIDER,
        original_interact_trigger_pptr: DESK_TRIGGER,
        original_selected_held_instance: id(instance),
        actual_placed_instance: id(instance),
        actual_parent_container_pptr: DESK_CONTAINER,
        transfer_confirmed: true,
        actual_item_pptr: item,
        actual_scrap_value: value,
    }
}
fn open() -> ObservedDoor {
    ObservedDoor {
        door_open: true,
        attacking: false,
        in_grabbing_animation: false,
    }
}
fn arm(d: &mut Desk) -> Hook {
    assert_eq!(d.advance_wait(authority(), open(), 10.).unwrap(), None);
    assert_eq!(d.advance_wait(authority(), open(), 0.1).unwrap(), None);
    d.advance_wait(authority(), open(), 0.1).unwrap().unwrap()
}
fn event(hook: Hook) -> AnimationEvent<'static> {
    AnimationEvent {
        hook,
        animator_pptr: DESK_ANIMATOR,
        clip_pptr: HOOK_CLIP,
        receiver_pptr: DESK_RECEIVER,
        original_method: SELL_EVENT,
        authored_time_s: SELL_EVENT_S,
        previous_clip_s: 1.74,
        sampled_clip_s: SELL_EVENT_S,
    }
}
const AXLE: &str = "sharedassets1.assets:17533";
const SHEET: &str = "sharedassets1.assets:17553";
const KEY: &str = "sharedassets1.assets:17513";
const FLASH: &str = "sharedassets1.assets:17510";
fn wallet() -> Accounts {
    Accounts {
        group_credits: 60,
        quota_fulfilled: 0,
        stats_scrap_value_collected: 0,
    }
}

#[test]
fn original_gordion_trace_sale_after_hook_before_clear() {
    let a = authority();
    let mut d = source().open_desk(a).unwrap();
    // Test values are observed DTOs, not claims about a Unity spawn.
    let mut w = wallet();
    d.place_committed(a, p(1, 0, AXLE, 105)).unwrap();
    d.place_committed(a, p(2, 1, SHEET, 34)).unwrap();
    d.place_committed(a, p(3, 2, FLASH, 72)).unwrap();
    d.place_committed(a, p(4, 3, KEY, 1)).unwrap();
    assert_eq!(d.waiting_count(), 4);
    let h = arm(&mut d);
    assert_eq!(w, wallet());
    assert_eq!(
        d.pay(
            a,
            AnimationEvent {
                sampled_clip_s: 1.749,
                ..event(h)
            },
            0.3,
            &mut w
        )
        .unwrap_err(),
        Reject::WrongAnimationEvent
    );
    assert_eq!(w, wallet());
    let receipt = d.pay(a, event(h), 0.3, &mut w).unwrap();
    assert_eq!(receipt.raw_sum(), 140);
    assert_eq!(receipt.profit(), 42);
    assert_eq!(receipt.source_items_on_counter_amount(), 0);
    assert_eq!(
        receipt.paid_roster_in_source_order(),
        &[id(1), id(2), id(3), id(4)]
    );
    assert_eq!(receipt.accounts_before(), wallet());
    assert_eq!(
        receipt.accounts_after(),
        Accounts {
            group_credits: 102,
            quota_fulfilled: 42,
            stats_scrap_value_collected: 42
        }
    );
    assert_eq!(w, receipt.accounts_after());
    assert_eq!(
        d.waiting_count(),
        4,
        "stocks are not removed during credit commit"
    );
    assert_eq!(
        d.pay(a, event(h), 0.3, &mut w).unwrap_err(),
        Reject::AwaitingPhysicalClearance
    );
    let (why, receipt) = d.complete_local_clearance(a, receipt, false).unwrap_err();
    assert_eq!(why, Reject::WrongLocalClearance);
    assert_eq!(d.waiting_count(), 4, "no visual/timer-based cleanup");
    let clear = d.complete_local_clearance(a, receipt, true).unwrap();
    assert_eq!(clear.despawn_if_present, [id(1), id(2), id(3), id(4)]);
    assert_eq!(d.waiting_count(), 0);
    assert_eq!(
        d.pay(a, event(h), 0.3, &mut w).unwrap_err(),
        Reject::StaleHook
    );
    assert_eq!(
        d.place_committed(a, p(1, 0, AXLE, 105)),
        Err(Reject::DuplicateInstance)
    );
}

#[test]
fn authored_stock_gate_wrong_refs_capacity_unconfirmed_and_nonhost() {
    let a = authority();
    assert!(matches!(
        source().open_desk(Authority {
            connected_players: 2,
            ..a
        }),
        Err(Reject::InactiveVisit)
    ));
    assert!(matches!(
        source().open_desk(Authority {
            original_level_pptr: "sharedassets3.assets:34528",
            ..a
        }),
        Err(Reject::InactiveVisit)
    ));
    let mut d = source().open_desk(a).unwrap();
    let good = p(1, 0, AXLE, 105);
    assert_eq!(
        d.place_committed(
            Authority {
                is_server: false,
                ..a
            },
            good
        ),
        Err(Reject::InactiveVisit)
    );
    assert_eq!(
        d.place_committed(
            a,
            PlacementCommit {
                original_pick_collider_pptr: "level7:2943",
                ..good
            }
        ),
        Err(Reject::UnverifiedPhysicalPlacement)
    );
    assert_eq!(
        d.place_committed(
            a,
            PlacementCommit {
                transfer_confirmed: false,
                ..good
            }
        ),
        Err(Reject::UnverifiedPhysicalPlacement)
    );
    assert_eq!(
        d.place_committed(
            a,
            PlacementCommit {
                actual_placed_instance: id(2),
                ..good
            }
        ),
        Err(Reject::UnverifiedPhysicalPlacement)
    );
    assert_eq!(
        d.place_committed(
            a,
            PlacementCommit {
                actual_item_pptr: "17533",
                ..good
            }
        ),
        Err(Reject::WrongItem)
    );
    assert_eq!(
        d.place_committed(a, p(1, 150, AXLE, 105)),
        Err(Reject::LocalGate(LocalReject::Capacity))
    );
    assert_eq!(d.waiting_count(), 0);
    assert_eq!(d.grab_timer(), 10.);
    assert_eq!(d.advance_wait(a, open(), 10_000.).unwrap(), None);
}

#[test]
fn timer_extends_only_new_transfer_and_holds_during_source_no_grab_conditions() {
    let a = authority();
    let mut d = source().open_desk(a).unwrap();
    d.place_committed(a, p(1, 0, AXLE, 105)).unwrap();
    for door in [
        ObservedDoor {
            door_open: false,
            ..open()
        },
        ObservedDoor {
            attacking: true,
            ..open()
        },
        ObservedDoor {
            in_grabbing_animation: true,
            ..open()
        },
    ] {
        assert_eq!(d.advance_wait(a, door, 100.).unwrap(), None);
        assert_eq!(d.grab_timer(), 10.);
    }
    assert_eq!(d.advance_wait(a, open(), 8.).unwrap(), None);
    assert_eq!(d.grab_timer(), 2.);
    assert_eq!(
        d.place_committed(a, p(1, 1, AXLE, 105)),
        Err(Reject::DuplicateInstance)
    );
    assert_eq!(d.grab_timer(), 2.);
    d.place_committed(a, p(2, 1, SHEET, 40)).unwrap();
    assert_eq!(d.grab_timer(), 8.);
    let h = arm_after(&mut d, 8.);
    assert_eq!(d.grab_timer(), 10.);
    assert_eq!(
        d.place_committed(a, p(3, 2, SHEET, 40)),
        Err(Reject::HookBusy)
    );
    let mut w = wallet();
    assert_eq!(
        d.pay(
            a,
            AnimationEvent {
                clip_pptr: "sharedassets7.assets:86",
                ..event(h)
            },
            1.,
            &mut w
        )
        .unwrap_err(),
        Reject::WrongAnimationEvent
    );
    assert_eq!(
        d.pay(
            a,
            AnimationEvent {
                previous_clip_s: SELL_EVENT_S,
                ..event(h)
            },
            1.,
            &mut w
        )
        .unwrap_err(),
        Reject::WrongAnimationEvent
    );
    assert_eq!(
        d.pay(a, event(h), f32::NAN, &mut w).unwrap_err(),
        Reject::UnverifiedRate
    );
    assert_eq!(
        d.pay(a, event(h), f32::MAX, &mut w).unwrap_err(),
        Reject::OutsideVerifiedNumericRange
    );
    assert_eq!(w, wallet());
    assert_eq!(d.pay(a, event(h), 1., &mut w).unwrap().profit(), 145);
}
fn arm_after(d: &mut Desk, t: f32) -> Hook {
    let a = authority();
    assert_eq!(d.advance_wait(a, open(), t).unwrap(), None);
    assert_eq!(d.advance_wait(a, open(), 0.).unwrap(), None);
    assert_eq!(d.advance_wait(a, open(), 0.125).unwrap(), None);
    d.advance_wait(a, open(), 0.).unwrap().unwrap()
}

#[test]
fn original_no_value_still_clears_after_signed_receipt_and_does_not_duplicate() {
    let a = authority();
    let mut d = source().open_desk(a).unwrap();
    d.place_committed(a, p(1, 0, FLASH, 39)).unwrap();
    let h = arm(&mut d);
    let mut w = wallet();
    let receipt = d.pay(a, event(h), 1., &mut w).unwrap();
    assert_eq!(receipt.profit(), 0);
    assert_eq!(w, wallet());
    d.complete_local_clearance(a, receipt, true).unwrap();
    d.place_committed(a, p(2, 0, KEY, 2)).unwrap();
    let h2 = arm(&mut d);
    assert_ne!(h2, h);
    assert_eq!(
        d.pay(a, event(h), 1., &mut w).unwrap_err(),
        Reject::StaleHook
    );
    assert_eq!(d.pay(a, event(h2), 1., &mut w).unwrap().profit(), 2);
}

#[test]
fn refuses_fixture_identity_drift() {
    let gameplay: serde_json::Value =
        serde_json::from_slice(&std::fs::read(asset("original-gameplay-serialized.json")).unwrap())
            .unwrap();
    let mut g: serde_json::Value =
        serde_json::from_slice(&std::fs::read(asset("original-gordion-deposit.json")).unwrap())
            .unwrap();
    g["desk"]["original_selling_callback"]["time_s"] = serde_json::json!(1.74);
    assert!(matches!(
        Source::from_extracted(&gameplay, &g),
        Err(Reject::UnverifiedTable)
    ));
}

#[test]
#[ignore = "requires locally generated pinned managed differential rows"]
fn pinned_original_two_method_il_differential() {
    let vectors = std::fs::read_to_string(std::env::var_os("LRE_SALE_ORACLE").unwrap()).unwrap();
    let mut rows = 0;
    for line in vectors.lines() {
        let v: Vec<&str> = line.split('|').collect();
        let n = |k: usize| v[k].parse::<i32>().unwrap();
        let a = authority();
        let mut d = source().open_desk(a).unwrap();
        let rate = f32::from_bits(v[4].parse().unwrap());
        let mut w = Accounts {
            group_credits: n(1),
            quota_fulfilled: n(2),
            stats_scrap_value_collected: n(3),
        };
        let before = w;
        let mut instances = 0;
        for (i, pair) in v[5].split(',').enumerate() {
            let (item, val) = pair.split_once(':').unwrap();
            let key = [AXLE, SHEET, KEY, FLASH][item.parse::<usize>().unwrap()];
            d.place_committed(a, p((i + 1) as u64, i, key, val.parse().unwrap()))
                .unwrap();
            instances += 1;
        }
        let h = arm(&mut d);
        let got = d.pay(
            Authority {
                is_server: n(0) == 1,
                ..a
            },
            event(h),
            rate,
            &mut w,
        );
        if n(0) == 0 {
            assert_eq!(got.unwrap_err(), Reject::InactiveVisit);
            assert_eq!(w, before);
            assert_eq!(n(6), 0, "source emitted no payment in non-server path");
        } else {
            let r = got.unwrap();
            assert_eq!(n(6), 1, "source emitted one projected client callback");
            assert_eq!(r.profit(), n(7), "{line}");
            assert_eq!(w.group_credits, n(8), "{line}");
            assert_eq!(w.quota_fulfilled, n(9), "{line}");
            assert_eq!(w.stats_scrap_value_collected, n(10), "{line}");
            assert_eq!(r.source_items_on_counter_amount(), n(11));
            assert_eq!(r.buying_rate().to_bits(), v[12].parse::<u32>().unwrap());
            assert_eq!(r.paid_roster_in_source_order().len(), instances);
        }
        rows += 1;
    }
    assert_eq!(rows, 2048);
    println!("{rows} pinned IL comparisons (original selection/truncation, role, emitted DTO, all three economic values)");
}

#[test]
fn matching_visit_and_sequence_do_not_authorize_another_desk() {
    let a = authority();
    let mut first = source().open_desk(a).unwrap();
    let mut second = source().open_desk(a).unwrap();
    first.place_committed(a, p(81, 0, AXLE, 105)).unwrap();
    second.place_committed(a, p(82, 0, AXLE, 105)).unwrap();
    let one = arm(&mut first);
    let two = arm(&mut second);
    assert_eq!((one.visit(), one.sequence()), (two.visit(), two.sequence()));
    assert_ne!(one, two);
    let mut w = wallet();
    assert_eq!(second.pay(a, event(one), 0.3, &mut w).unwrap_err(), Reject::StaleHook);
    assert_eq!(w, wallet());
    let r1 = first.pay(a, event(one), 0.3, &mut wallet()).unwrap();
    let r2 = second.pay(a, event(two), 0.3, &mut w).unwrap();
    let (why, r1) = second.complete_local_clearance(a, r1, true).unwrap_err();
    assert_eq!(why, Reject::WrongLocalClearance);
    assert_eq!((first.waiting_count(), second.waiting_count()), (1, 1));
    assert_eq!(first.complete_local_clearance(a, r1, true).unwrap().despawn_if_present, [id(81)]);
    assert_eq!(second.complete_local_clearance(a, r2, true).unwrap().despawn_if_present, [id(82)]);
}
