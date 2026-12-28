use lre_original_interactions::{door::*, trigger::*};
use std::io::{BufRead, BufReader};

#[test]
#[ignore = "uses the pinned original managed build through isolated IL fixture; run verify.ps1"]
fn compare_original_il() {
    let path = std::env::var_os("LRE_INTERACTION_VECTORS").expect("verify.ps1 populates vectors");
    let file = std::fs::File::open(path).unwrap();
    let mut count = [0usize; 3];
    let mut requests = 0;
    let mut invokes = 0;
    for (row, line) in BufReader::new(file).lines().enumerate() {
        let line = line.unwrap();
        let col: Vec<_> = line.split(',').collect();
        let f = |i: usize| col[i].parse::<f32>().unwrap();
        let i = |i: usize| col[i].parse::<i32>().unwrap();
        let b = |j: usize| i(j) != 0;
        let option_bool = |j: usize| match i(j) {
            -1 => None,
            0 => Some(false),
            1 => Some(true),
            _ => panic!("{line}"),
        };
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
            "frame" => {
                let mut d = Door::new(f(1), f(2), b(3), b(4), b(5));
                d.hydraulics_displayed = b(6);
                d.previous_meter = i(7);
                let ship = ShipDoorState {
                    logically_closed: b(8),
                    landed: b(9),
                };
                let observer = (i(11) > 1).then_some(Observer {
                    player_dead: b(12),
                    player_in_elevator: b(13),
                    spectated_player_in_elevator: b(14).then(|| b(15)),
                });
                let events = d.update(ship, observer, f(16), b(10));
                exact(d.power, 17);
                assert_eq!(
                    (
                        d.overheated,
                        d.trigger_interactable,
                        d.hydraulics_displayed,
                        d.previous_meter
                    ),
                    (b(18), b(19), b(20), i(21)),
                    "{line}"
                );
                let pct = if i(23) == -1 { None } else { Some(i(23)) };
                assert_eq!(
                    events,
                    DoorEvents {
                        display_active: option_bool(22),
                        meter_percent: pct,
                        animator_closed: option_bool(24),
                        request_overheat: b(25)
                    },
                    "{line}"
                );
                if events.request_overheat {
                    requests += 1;
                }
                count[0] += 1;
            }
            "remote" => {
                let mut ship = ShipDoorState {
                    logically_closed: b(1),
                    landed: false,
                };
                let mut d = Door::new(0.3, 30.0, b(11), false, true);
                d.set_buttons_enabled(b(2));
                assert_eq!(d.play_door_animation(b(3)), option_bool(5), "{line}");
                let events = d.apply_overheat_delivery(false);
                assert_eq!(d.overheated, b(6), "{line}");
                assert_eq!(d.trigger_interactable, b(7), "{line}");
                assert_eq!(events.animator_closed, option_bool(8), "{line}");
                assert_eq!(ship.logically_closed, b(1));
                assert_eq!(ship.set_closed(b(4)), RefreshPlayerSafeState);
                assert_eq!(ship.logically_closed, b(9), "{line}");
                assert_eq!(i(10), 1);
                count[1] += 1;
            }
            "trigger" => {
                let mut t = Trigger {
                    interactable: b(3),
                    one_handed_item_allowed: true,
                    two_handed_item_allowed: false,
                    hold_interaction: b(23),
                    time_to_hold: f(17),
                    time_to_hold_speed_multiplier: 1.0,
                    held: b(4),
                    trigger_once: b(5),
                    has_triggered: b(6),
                    cooldown_enabled: b(7),
                    cooldown_time: f(8),
                    cooldown: f(9),
                    random_gate: b(10),
                    random_chance: i(11),
                    playing_special_animation: b(12),
                    allow_use_while_in_animation: b(13),
                    special_character_animation: b(14),
                    is_ladder: b(15),
                    using_ladder: b(16),
                };
                if b(22) {
                    t.on_enable();
                }
                t.update_cooldown(f(1));
                let progress = if b(23) {
                    t.hold_not_filled(f(2))
                } else {
                    HoldProgress {
                        normalized_event: 0.0,
                        invoke_early: false,
                    }
                };
                let stop = b(24) && t.stop_interaction();
                let action = t.interact(
                    Actor {
                        crew_firing_cutscene: b(18),
                        actor_in_special_animation: b(19),
                        actor_climbing_ladder: b(20),
                    },
                    i(21),
                );
                let expected = match i(25) {
                    0 => Interaction::None,
                    1 => Interaction::Invoke,
                    2 => Interaction::CancelLadder,
                    3 => Interaction::NeedsAnimationPath,
                    _ => panic!("{line}"),
                };
                assert_eq!(action, expected, "{line}");
                assert_eq!(t.has_triggered, b(26), "{line}");
                assert_eq!(t.held, b(27), "{line}");
                exact(t.cooldown, 28);
                assert_eq!(progress.invoke_early, b(29), "{line}");
                assert_eq!(stop, b(30), "{line}");
                exact(progress.normalized_event, 31);
                if action == Interaction::Invoke {
                    invokes += 1;
                }
                count[2] += 1;
            }
            other => panic!("unexpected oracle record: {other}"),
        }
    }
    assert_eq!(count, [2200, 1200, 2500]);
    assert!(
        requests > 15 && invokes > 250,
        "must exercise interactions and overheat: {requests}, {invokes}"
    );
    println!("Actual IL vectors per path {count:?}, exact floats/bools/integers; {requests} overheat requests, {invokes} plain invokes.");
}

#[test]
fn overheat_requires_depletion_then_next_frame() {
    let mut door = Door::new(1.0, 30.0, true, false, true);
    let ship = ShipDoorState {
        landed: true,
        logically_closed: true,
    };
    let observer = Some(Observer {
        player_in_elevator: true,
        ..Observer::default()
    });
    let drained = door.update(ship, observer, 30.0, true);
    assert_eq!(door.power, 0.0);
    assert!(!drained.request_overheat);
    assert_eq!(
        door.update(ship, observer, 0.016, true).animator_closed,
        Some(false)
    );
    assert_eq!(door.apply_overheat_delivery(true), DoorEvents::default());
    assert!(!door.overheated);
    assert!(door.trigger_interactable);
    let _ = door.apply_overheat_delivery(false);
    assert!(door.overheated);
    assert!(!door.trigger_interactable);
}
#[test]
fn closure_in_orbit_recharges_instead_of_draining() {
    let mut door = Door::new(0.0, 30.0, false, true, false);
    let orbit = ShipDoorState {
        landed: false,
        logically_closed: true,
    };
    let observer = Some(Observer {
        player_in_elevator: false,
        ..Observer::default()
    });
    let e = door.update(orbit, observer, 30.0 * 0.22, true);
    assert_eq!(e.display_active, Some(false));
    assert_eq!(e.meter_percent, Some(100));
    assert_eq!(door.power, 1.0);
    assert!(!door.overheated);
    assert!(door.trigger_interactable);
}
