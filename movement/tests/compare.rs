use lre_original_movement::*;
use std::io::{BufRead, BufReader};

#[test]
#[ignore = "uses the pinned original managed build through isolated IL fixture; run verify.ps1"]
fn compare_original_il() {
    let path = std::env::var_os("LRE_MOVEMENT_VECTORS").expect("verify.ps1 populates vectors");
    let file = std::fs::File::open(path).unwrap();
    let mut count = [0usize; 5];
    let mut accepted = 0;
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
            "sprint" => {
                let mut state = SprintState {
                    meter: f(1),
                    exhausted: b(2),
                };
                state.late_update(SprintFrame {
                    dt: f(3),
                    sprint_time: f(4),
                    carry_weight: f(5),
                    sprinting: b(6),
                    walking: b(7),
                    movement_hindered: i(8),
                    drunkness: f(9),
                    drunkness_curve_sample: f(10),
                });
                exact(state.meter, 11);
                assert_eq!(state.exhausted, b(12), "{line}");
                exact(smooth_sprint_factor(f(13), b(6), f(3)), 14);
                count[0] += 1;
            }
            "walk" => {
                let result = WalkFrame {
                    dt: f(1),
                    movement_speed: f(2),
                    carry_weight: f(3),
                    sinking: f(4),
                    crouching: b(5),
                    critically_injured: b(6),
                    limp_multiplier: f(7),
                    hindered_previous: i(8),
                    hindered_multiplier: f(9),
                    drunkness: f(10),
                    drunkness_curve_sample: f(11),
                    poison: f(12),
                    crouch_meter: f(13),
                    floor_normal: [f(14), f(15), f(16)],
                    walk_force: [f(17), f(18), f(19)],
                    slope_modifier: f(20),
                    slope_modifier_speed: f(21),
                    slope_intensity: f(22),
                }
                .calculate();
                exact(result.speed, 23);
                exact(result.slope_modifier, 24);
                count[1] += 1;
            }
            "weight" => {
                let mut weight = CarryWeight(f(1));
                weight.grab(f(2));
                exact(weight.0, 4);
                weight.discard(f(3));
                exact(weight.0, 5);
                count[2] += 1;
            }
            "jump" => {
                let gate = JumpGate {
                    menu_open: b(1),
                    owns_player: b(2),
                    player_controlled: b(3),
                    is_server: b(4),
                    is_host_player: b(5),
                    testing_player: b(6),
                    special_interaction: b(7),
                    chat_typing: b(8),
                    movement_hindered: i(9),
                    underwater: b(10),
                    exhausted: b(11),
                    on_ground: b(12),
                    near_ground: b(13),
                    sliding: b(14),
                    crouching: b(15),
                };
                let mut state = JumpState {
                    jumping: b(16),
                    slide_seconds: f(17),
                    meter: f(18),
                };
                let fired = state.perform(gate);
                if fired {
                    accepted += 1;
                }
                assert_eq!(fired, !b(16) && b(19), "{line}");
                assert_eq!(state.jumping, b(19), "{line}");
                exact(state.slide_seconds, 20);
                exact(state.meter, 21);
                let mut velocity = VerticalVelocity {
                    capped: -2.0,
                    uncapped: -4.0,
                };
                velocity.apply_jump_impulse(f(22));
                exact(velocity.capped, 23);
                exact(velocity.uncapped, 24);
                count[3] += 1;
            }
            "land" => {
                let result = evaluate_landing(f(1), f(2), b(3));
                assert_eq!(
                    result.sound,
                    b(4).then_some(GroundSound {
                        hard: b(5),
                        loud: b(6)
                    }),
                    "{line}"
                );
                exact(result.noise_distance.unwrap_or(0.0), 7);
                assert_eq!(result.damage, i(8), "{line}");
                count[4] += 1;
            }
            other => panic!("unexpected case '{other}'"),
        }
    }
    assert_eq!(count, [1500, 1500, 1000, 1500, 1000]);
    assert!(
        accepted > 250,
        "test must exercise enough accepted jumps: found {accepted}"
    );
    println!("Actual IL vectors per path {count:?}, exact floats/bools/integers; {accepted} accepted jumps.");
}

#[test]
fn weight_saturates_per_event() {
    let mut carry = CarryWeight(9.4);
    carry.grab(2.0);
    assert_eq!(carry, CarryWeight(10.0));
    carry.discard(2.0);
    assert_eq!(carry, CarryWeight(9.0));
}
#[test]
fn sprint_at_current_weight_and_jump_recovery() {
    let mut state = SprintState {
        meter: 1.0,
        exhausted: false,
    };
    state.late_update(SprintFrame {
        dt: 1.0,
        sprint_time: 11.,
        carry_weight: 2.0,
        sprinting: true,
        walking: true,
        movement_hindered: 0,
        drunkness: 0.0,
        drunkness_curve_sample: 0.0,
    });
    assert_eq!(
        state.meter.to_bits(),
        (1.0 - f32::from(2u8) / 11.0).to_bits()
    );
    let mut jump = JumpState {
        jumping: false,
        slide_seconds: 2.5,
        meter: state.meter,
    };
    assert!(!jump.perform(JumpGate {
        owns_player: true,
        player_controlled: true,
        on_ground: true,
        sliding: true,
        ..JumpGate::default()
    }));
    assert!(jump.perform(JumpGate {
        owns_player: true,
        player_controlled: true,
        on_ground: true,
        ..JumpGate::default()
    }));
    assert_eq!(jump.meter, state.meter - 0.08);
}
#[test]
fn uncapped_damage_tests_strict_thresholds_and_capped_low_tier() {
    assert_eq!(evaluate_landing(-38.0, -40.0, true).damage, 0);
    assert_eq!(evaluate_landing(-38.01, -40.0, true).damage, 30);
    assert_eq!(evaluate_landing(-10.0, -45.0, true).damage, 50);
    assert_eq!(evaluate_landing(-10.0, -48.5, true).damage, 80);
    assert_eq!(evaluate_landing(-10.0, -48.51, true).damage, 100);
    assert_eq!(evaluate_landing(-99.0, -99.0, false).damage, 0);
}
