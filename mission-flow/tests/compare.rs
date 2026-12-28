use lre_original_mission_flow::{dropship::*, landing::*};
use std::io::{BufRead, BufReader};
fn list(v: &str) -> Vec<i32> {
    if v == "-1" {
        Vec::new()
    } else {
        v.split(':').map(|x| x.parse().unwrap()).collect()
    }
}
fn spawn_list(v: &str) -> Vec<SpawnItem> {
    if v == "-" {
        Vec::new()
    } else {
        v.split(':')
            .map(|x| {
                let (a, b) = x.split_once('/').unwrap();
                SpawnItem {
                    catalogue_index: a.parse().unwrap(),
                    spawn_slot: b.parse().unwrap(),
                }
            })
            .collect()
    }
}
fn vehicle(v: i32) -> Option<i32> {
    (v != -1).then_some(v)
}

#[test]
#[ignore = "uses the pinned original managed build through isolated IL fixture; run verify.ps1"]
fn compare_original_il() {
    let path = std::env::var_os("LRE_MISSION_VECTORS").expect("verify.ps1 populates vectors");
    let file = std::fs::File::open(path).unwrap();
    let mut count = [0usize; 4];
    let (
        mut launches,
        mut releases,
        mut finishes,
        mut leaves,
        mut open_count,
        mut end_count,
        mut start_count,
    ) = (0, 0, 0, 0, 0, 0, 0);
    for (row, line) in BufReader::new(file).lines().enumerate() {
        let line = line.unwrap();
        let col: Vec<_> = line.split(',').collect();
        let f = |i: usize| col[i].parse::<f32>().unwrap();
        let i = |i: usize| col[i].parse::<i32>().unwrap();
        let b = |j: usize| i(j) != 0;
        let exact = |act: f32, j: usize| {
            assert_eq!(
                act.to_bits(),
                f(j).to_bits(),
                "line {} column {}; {act} != {}; {line}",
                row + 1,
                j,
                f(j)
            )
        };
        match col[0] {
            "#" => {
                assert_eq!(row, 0);
                assert_eq!(
                    col[1],
                    "774EFCF54CF475373938643AC32D5529755F12C86F3FA29735E2F7D00C2309F7"
                );
            }
            "lever" => {
                let mut ship = CrewShip {
                    in_ship_phase: b(2),
                    travelling: b(1),
                    loading: b(3),
                    landed: b(4),
                    leaving: b(5),
                    left_automatically: b(6),
                };
                let mut lever = Lever {
                    single_player_enabled: b(9),
                    pulled: b(15),
                    trigger_interactable: b(16),
                    update_interval: f(17),
                    ..Lever::default()
                };
                let animation = lever.preview_animation(ship, b(13), i(11), i(7));
                assert_eq!(
                    animation,
                    match i(18) {
                        0 => LeverAnimation::None,
                        1 => LeverAnimation::PullStart,
                        2 => LeverAnimation::PushLeave,
                        _ => panic!("{line}"),
                    },
                    "{line}"
                );
                assert_eq!(
                    (lever.pulled, lever.trigger_interactable),
                    (b(19), b(20)),
                    "{line}"
                );
                let result = lever.start_game(
                    ship,
                    StartInput {
                        scene_count: i(11),
                        dungeon_generating: b(12),
                        connected_other_players: i(7),
                        fully_loaded_players: i(8),
                        is_server: b(10),
                    },
                );
                assert_eq!(
                    result,
                    match i(21) {
                        0 => StartCommand::Ignore,
                        1 => StartCommand::BeginLocally,
                        2 => StartCommand::RequestHost,
                        3 => StartCommand::CancelPendingPlayers,
                        _ => panic!("{line}"),
                    },
                    "{line}"
                );
                if result == StartCommand::BeginLocally {
                    start_count += 1;
                }
                assert_eq!(lever.pulled, b(22), "{line}");
                exact(lever.update_interval, 23);
                let end = lever.end_game(&mut ship, b(13), col[14].parse().unwrap());
                assert_eq!(
                    (end, ship.leaving, lever.trigger_interactable),
                    (b(26).then(|| i(27)), b(24), b(25)),
                    "{line}"
                );
                if end.is_some() {
                    end_count += 1;
                }
                count[0] += 1;
            }
            "begin" => {
                let mut ship = CrewShip {
                    in_ship_phase: b(2),
                    loading: b(3),
                    landed: b(4),
                    left_automatically: b(5),
                    ..CrewShip::default()
                };
                let mut lever = Lever {
                    trigger_interactable: b(6),
                    has_displayed_time_warning: b(8),
                    ..Lever::default()
                };
                let mut started = b(7);
                let mut loaded = vec![0, 1, 2];
                let begin = ship.begin_landing(&mut lever, b(1), &mut started, &mut loaded, col[9]);
                assert_eq!(
                    (
                        ship.loading,
                        started,
                        loaded.len() as i32,
                        lever.trigger_interactable
                    ),
                    (b(10), b(11), i(12), b(13)),
                    "{line}"
                );
                if let Some(begin) = begin {
                    assert_eq!(
                        (
                            begin.request_lobby_exit,
                            begin.reset_loaded_players_notice,
                            begin.request_planet_land_animation,
                            begin.requested_additive_scene.as_str()
                        ),
                        (b(14), b(15), b(16), col[17]),
                        "{line}"
                    );
                } else {
                    assert_eq!(
                        (b(14), b(15), b(16), col[17]),
                        (false, false, false, "-"),
                        "{line}"
                    );
                }
                ship.opening_sequence_started();
                assert_eq!(
                    (
                        ship.in_ship_phase,
                        ship.loading,
                        ship.left_automatically,
                        ship.landed
                    ),
                    (b(18), b(19), b(20), b(21)),
                    "{line}"
                );
                ship.opening_sequence_reaches_landed(&mut lever);
                assert_eq!(
                    (
                        ship.landed,
                        lever.trigger_interactable,
                        lever.has_displayed_time_warning,
                        lever.ready_to_push
                    ),
                    (b(22), b(23), b(24), col[25] == "SA_PushLeverBack"),
                    "{line}"
                );
                count[1] += 1;
            }
            "tick" => {
                let mut d = Dropship {
                    delivering_order: b(4),
                    landed: b(5),
                    doors_opened: b(6),
                    timer: f(7),
                    first_order: b(8),
                    delivering_vehicle: b(9),
                    untethered_vehicle: b(10),
                    noise_interval: f(11),
                    noise_count: i(12),
                    payload: list(col[13]),
                };
                let mut pending = list(col[14]);
                let mut v = vehicle(i(15));
                let e = d.update(
                    b(1),
                    b(2),
                    f(3),
                    Orders {
                        items: &mut pending,
                        vehicle: &mut v,
                    },
                );
                assert_eq!(
                    (d.delivering_order, d.landed, d.doors_opened),
                    (b(16), b(17), b(18)),
                    "{line}"
                );
                exact(d.timer, 19);
                assert_eq!(
                    (d.first_order, d.delivering_vehicle, d.untethered_vehicle),
                    (b(20), b(21), b(22)),
                    "{line}"
                );
                exact(d.noise_interval, 23);
                assert_eq!(d.noise_count, i(24), "{line}");
                assert_eq!(d.payload, list(col[25]), "{line}");
                assert_eq!(pending, list(col[26]), "{line}");
                assert_eq!(v, vehicle(i(27)), "{line}");
                let expected_launch = if b(28) {
                    Some(Launch::Items)
                } else {
                    vehicle(i(29)).map(Launch::Vehicle)
                };
                let expected_noise = b(33).then_some(Noise {
                    radius: 60.0,
                    loudness: 1.3,
                    repeat: i(24),
                    inside_closed_ship: false,
                    id: 94,
                });
                assert_eq!(
                    e,
                    TickEvents {
                        launch: expected_launch,
                        untether_vehicle: b(30),
                        finish_vehicle: b(31),
                        leave_notice: b(32),
                        noise: expected_noise
                    },
                    "{line}"
                );
                if e.launch.is_some() {
                    launches += 1;
                }
                if e.untether_vehicle {
                    releases += 1;
                }
                if e.finish_vehicle {
                    finishes += 1;
                }
                if e.leave_notice {
                    leaves += 1;
                }
                count[2] += 1;
            }
            "doors" => {
                let mut d = Dropship {
                    landed: b(2),
                    doors_opened: b(3),
                    delivering_order: b(4),
                    payload: list(col[7]),
                    timer: f(12),
                    ..Dropship::default()
                };
                let mut trigger = b(5);
                let mut item_count = i(6);
                if b(9) {
                    let local = d.apply_item_landing_notice();
                    trigger = local.trigger_interactable.unwrap();
                    if local.reset_terminal_items_count {
                        item_count = 0;
                    }
                }
                assert_eq!((trigger, item_count), (b(13), i(14)), "{line}");
                if b(10) {
                    d.landed_in_animation();
                }
                assert_eq!(d.landed, b(15), "{line}");
                let e = d.try_open(b(1));
                let expected = if b(16) {
                    OpenCommand::RequestHost
                } else if b(17) {
                    OpenCommand::SendOpened(spawn_list(col[22]))
                } else {
                    OpenCommand::None
                };
                assert_eq!(e, expected, "{line}");
                assert_eq!(
                    (d.payload.clone(), d.doors_opened),
                    (list(col[18]), b(19)),
                    "{line}"
                );
                if matches!(e, OpenCommand::SendOpened(_)) {
                    trigger = d.apply_open_notice().trigger_interactable.unwrap();
                    open_count += 1;
                }
                assert_eq!((trigger, d.doors_opened), (b(20), b(21)), "{line}");
                let mut missed = false;
                if b(11) {
                    let local = d.apply_leave_notice();
                    missed = local.notify_unclaimed;
                    if local.reset_terminal_items_count {
                        item_count = 0;
                    }
                }
                assert_eq!(
                    (
                        missed,
                        item_count,
                        d.landed,
                        d.doors_opened,
                        d.delivering_order
                    ),
                    (b(23), i(24), b(25), b(26), b(27)),
                    "{line}"
                );
                assert_eq!(d.payload, list(col[28]), "{line}");
                assert_eq!(
                    list(col[8]),
                    list(col[29]),
                    "terminal pending orders were changed by leaves: {line}"
                );
                exact(d.timer, 12);
                count[3] += 1;
            }
            other => panic!("unexpected oracle record: {other}"),
        }
    }
    assert_eq!(count, [1800, 650, 2100, 1500]);
    assert!(start_count>25&&end_count>25&&launches>25&&releases>25&&finishes>25&&leaves>25&&open_count>25,
        "insufficient branch coverage: {start_count}/{end_count}/{launches}/{releases}/{finishes}/{leaves}/{open_count}");
    println!("Actual IL vectors per path {count:?}, exact floats/bools/integers/lists.");
    println!("Host start {start_count}; leave requests {end_count}; launches {launches}; untethers {releases}; vehicle finishes {finishes}; collection timeouts {leaves}; openings {open_count}.");
}

#[test]
fn first_order_waits_for_explicit_crew_landed_state_and_strict_threshold() {
    let mut s = Dropship::new();
    let mut p = vec![3, 4, 5];
    let mut v = None;
    let e = s.update(
        true,
        false,
        80.0,
        Orders {
            items: &mut p,
            vehicle: &mut v,
        },
    );
    assert_eq!(p, [3, 4, 5]);
    assert_eq!(s.timer, 20.0);
    assert_eq!(e.launch, None);
    let e = s.update(
        true,
        true,
        20.0,
        Orders {
            items: &mut p,
            vehicle: &mut v,
        },
    );
    assert_eq!(s.timer, 40.0);
    assert_eq!(e.launch, None);
    let e = s.update(
        true,
        true,
        0.016,
        Orders {
            items: &mut p,
            vehicle: &mut v,
        },
    );
    assert_eq!(e.launch, Some(Launch::Items));
    assert_eq!(s.payload, [3, 4, 5]);
    assert!(p.is_empty());
    assert_eq!(s.try_open(true), OpenCommand::None);
}
#[test]
fn opening_does_not_duplicate_items_and_departure_does_not_touch_pending_orders() {
    let mut s = Dropship {
        landed: true,
        delivering_order: true,
        payload: vec![0, 1, 2, 3, 4],
        ..Dropship::new()
    };
    let e = s.try_open(true);
    assert_eq!(
        e,
        OpenCommand::SendOpened(vec![
            SpawnItem {
                catalogue_index: 0,
                spawn_slot: 0
            },
            SpawnItem {
                catalogue_index: 1,
                spawn_slot: 1
            },
            SpawnItem {
                catalogue_index: 2,
                spawn_slot: 2
            },
            SpawnItem {
                catalogue_index: 3,
                spawn_slot: 3
            },
            SpawnItem {
                catalogue_index: 4,
                spawn_slot: 0
            }
        ])
    );
    assert_eq!(s.try_open(true), OpenCommand::SendOpened(vec![]));
    s.apply_open_notice();
    assert_eq!(s.try_open(true), OpenCommand::None);
    let mut p = vec![9];
    let mut v = None;
    assert!(
        !s.update(
            true,
            true,
            30.0,
            Orders {
                items: &mut p,
                vehicle: &mut v
            }
        )
        .leave_notice
    );
    assert!(
        s.update(
            true,
            true,
            0.016,
            Orders {
                items: &mut p,
                vehicle: &mut v
            }
        )
        .leave_notice
    );
    assert!(!s.apply_leave_notice().notify_unclaimed);
    assert_eq!(p, [9]);
}

// Cross-crate ownership boundary: the already-verified terminal owns the charge; the supply
// ship may transfer/drop these entries but cannot modify the original credit balance.
#[test]
fn existing_terminal_charges_once_even_when_supply_order_is_unclaimed() {
    use lre_original_runtime::terminal::{Action, Node, Purchase, ShipState, Terminal};
    let mut till = Terminal {
        credits: 60,
        ..Terminal::default()
    };
    let ship = ShipState {
        in_orbit: true,
        travelling: false,
        current_level: 0,
        challenge: false,
        existing_vehicle: false,
        delivering_vehicle: false,
    };
    let item = Purchase::Item {
        id: 1,
        credits_worth: 15,
        sale_percent: 100,
    };
    assert_eq!(
        till.transact(
            ship,
            Node {
                kind: item,
                is_confirmation: false
            },
            2
        ),
        Ok(Action::ItemsQueued { count: 2 })
    );
    assert_eq!(till.credits, 30);
    let mut drop = Dropship::new();
    let mut tick = |drop: &mut Dropship, dt| {
        drop.update(
            true,
            true,
            dt,
            Orders {
                items: &mut till.queued_items,
                vehicle: &mut till.queued_vehicle,
            },
        )
    };
    assert_eq!(tick(&mut drop, 0.0).launch, None);
    assert_eq!(tick(&mut drop, 20.0).launch, None);
    assert_eq!(tick(&mut drop, 0.016).launch, Some(Launch::Items));
    assert_eq!(drop.payload, [1, 1]);
    drop.landed_in_animation();
    assert!(tick(&mut drop, 30.016).leave_notice);
    assert!(drop.apply_leave_notice().notify_unclaimed);
    assert_eq!(till.credits, 30);
    assert!(till.queued_items.is_empty());
}
