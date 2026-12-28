use lre_original_player_animator::{
    item_begin, item_grab_validated, item_slot_switch, ItemAnimation, LadderEvent, LayerInput,
    LocomotionInput, State, Write,
};

fn f(s: &str) -> f32 {
    f32::from_bits(u32::from_str_radix(s, 16).unwrap())
}
fn b(s: &str) -> bool {
    s == "1"
}
fn n(s: &str) -> i32 {
    s.parse().unwrap()
}
fn fl(x: f32) -> String {
    format!("{:08x}", x.to_bits())
}
fn bo(x: bool) -> String {
    (x as u8).to_string()
}
fn trace(w: Write<'_>) -> String {
    match w {
        Write::Bool(name, x) => format!("b:{name}:{}", bo(x)),
        Write::Float(name, x) => format!("f:{name}:{}", fl(x)),
        Write::Layer(name, x) => format!("l:{name}:{}", fl(x)),
        Write::Int(name, x) => format!("i:{name}:{x}"),
        Write::Trigger(name) => format!("t:{name}"),
        Write::Reset(name) => format!("r:{name}"),
    }
}

#[test]
#[ignore = "Run Verify-Animator.ps1 to build isolated oracle from the original DLL"]
fn compare_original_il() {
    let path = std::env::var("LRE_ANIMATOR_VECTORS").expect("oracle vectors");
    let table = std::fs::read_to_string(path).unwrap();
    assert_eq!(
        table.lines().next(),
        Some("#774EFCF54CF475373938643AC32D5529755F12C86F3FA29735E2F7D00C2309F7")
    );
    let (mut early, mut layer, mut fall, mut crawler) = (0, 0, 0, 0);
    for line in table.lines().skip(1) {
        let s = line.split(';').collect::<Vec<_>>();
        let x = s[1].split(',').collect::<Vec<_>>();
        let mut writes = Vec::new();
        let out: Vec<String> = match s[0] {
            "early" => {
                let mut d = State {
                    walking: b(x[0]),
                    sprinting: b(x[1]),
                    crouching: b(x[2]),
                    exhausted: b(x[3]),
                    sidling: b(x[4]),
                    moving_forward: b(x[5]),
                    sprint_latch: b(x[6]),
                    sprint_released: b(x[7]),
                    sprint_multiplier: f(x[8]),
                    performing_emote: b(x[9]),
                    emote_age: f(x[10]),
                    ..Default::default()
                };
                let result = d.locomotion(
                    LocomotionInput {
                        dt: f(x[11]),
                        move_input: [f(x[12]), f(x[13])],
                        sprint: f(x[14]),
                        toggle_sprint: b(x[15]),
                        menu: b(x[16]),
                        typing: b(x[17]),
                        disable_move: b(x[18]),
                        free_camera: b(x[19]),
                        special: b(x[20]),
                        entering: b(x[21]),
                        ladder: b(x[22]),
                        shocking: b(x[23]),
                        vehicle: b(x[24]),
                        hindered_previous: n(x[25]),
                        hindered: n(x[26]),
                        critically_injured: b(x[27]),
                        sprint_meter: f(x[28]),
                        slope_modifier: f(x[29]),
                        ceiling_blocks_uncrouch: b(x[30]),
                        dead: b(x[31]),
                        jumping: b(x[32]),
                        grabbing: b(x[33]),
                        terminal: b(x[34]),
                        flip_camera: false,
                    },
                    |w| writes.push(trace(w)),
                );
                early += 1;
                vec![
                    bo(d.walking),
                    bo(d.sprinting),
                    bo(d.crouching),
                    bo(d.exhausted),
                    bo(d.sidling),
                    bo(d.moving_forward),
                    bo(d.sprint_latch),
                    bo(d.sprint_released),
                    fl(d.sprint_multiplier),
                    bo(d.performing_emote),
                    fl(d.emote_age),
                    fl(result.move_input[0]),
                    fl(result.move_input[1]),
                    bo(result.emote_stopped),
                ]
            }
            "layers" => {
                let mut d = State {
                    special_weight: f(x[0]),
                    hands_on_wall_weight: f(x[1]),
                    upper_body_emote_remaining: f(x[2]),
                    emote_weight: f(x[3]),
                    upper_body_weight: f(x[4]),
                    tired: f(x[5]),
                    performing_emote: b(x[6]),
                    exhausted: b(x[7]),
                    ..Default::default()
                };
                d.layers(
                    LayerInput {
                        dt: f(x[8]),
                        special: b(x[9]),
                        quick_special: b(x[10]),
                        holding: b(x[11]),
                        grabbing: b(x[12]),
                        two_handed: b(x[13]),
                        two_handed_animation: b(x[14]),
                        disable_hands_on_wall: b(x[15]),
                        hands_wall_ray: b(x[16]),
                        shocking: b(x[17]),
                    },
                    |w| writes.push(trace(w)),
                );
                layer += 1;
                vec![
                    fl(d.special_weight),
                    fl(d.hands_on_wall_weight),
                    fl(d.upper_body_emote_remaining),
                    fl(d.emote_weight),
                    fl(d.upper_body_weight),
                    fl(d.tired),
                ]
            }

            "ordinary_fall" => {
                let mut d = State {
                    crouching: b(x[2]),
                    ..Default::default()
                };
                let r = d.after_character_move(
                    lre_original_player_animator::movement_edges::PostMove {
                        grounded: b(x[0]),
                        jumping: b(x[1]),
                        falling_from_jump: b(x[3]),
                        falling_without_jump: b(x[4]),
                        fall_value: f(x[5]),
                        ..Default::default()
                    },
                    |w| writes.push(trace(w)),
                );
                fall += 1;
                vec![
                    bo(d.crouching),
                    bo(r.falling_without_jump),
                    bo(r.entered_air_without_jump),
                    bo(r.ordinary_landing),
                ]
            }
            "crawler" => {
                lre_original_player_animator::crawler::speed_writes(f(x[0]), f(x[1]), |w| {
                    writes.push(trace(w))
                });
                crawler += 1;
                Vec::new()
            }
            other => panic!("bad vector {other}"),
        };
        assert_eq!(out.join(","), s[2], "case {early}/{layer} {line}");
        assert_eq!(
            writes.join("|"),
            s[3],
            "case {early}/{layer}, ordered Animator writes"
        );
    }
    assert_eq!((early, layer, fall, crawler), (6144, 4096, 2048, 1024));
    println!("exact machine inputs and ordered writes: {early} early + {layer} late + {fall} fall + {crawler} Crawler = {} original IL vectors",early + layer + fall + crawler);
}

#[test]
fn first_movement_frame_enters_walk_before_sprint_and_stop_still_writes_sideways() {
    let mut d = State::default();
    let mut w = Vec::new();
    let x = LocomotionInput {
        dt: 1. / 60.,
        move_input: [0., 1.],
        sprint: 1.,
        sprint_meter: 1.,
        ..Default::default()
    };
    d.locomotion(x, |v| w.push(v));
    assert_eq!(
        w,
        [
            Write::Bool("Walking", true),
            Write::Bool("hinderedMovement", false)
        ]
    );
    w.clear();
    d.locomotion(x, |v| w.push(v));
    assert_eq!(
        w,
        [
            Write::Bool("Sprinting", true),
            Write::Bool("Sideways", false),
            Write::Float("animationSpeed", 1.),
            Write::Bool("hinderedMovement", false)
        ]
    );
    w.clear();
    d.locomotion(
        LocomotionInput {
            move_input: [0., 0.],
            ..x
        },
        |v| w.push(v),
    );
    assert_eq!(
        w,
        [
            Write::Bool("Walking", false),
            Write::Bool("Sprinting", false),
            Write::Bool("Sideways", false),
            Write::Bool("Sideways", true),
            Write::Float("animationSpeed", -1.),
            Write::Bool("hinderedMovement", false)
        ]
    );
}
#[test]
fn emote_stock_gate_and_ladder_callbacks() {
    let mut d = State {
        emote_age: 0.5,
        crouching: true,
        ..Default::default()
    };
    let mut w = Vec::new();
    let x = LocomotionInput::default();
    assert!(!d.perform_stock_emote(true, true, 1, x, |v| w.push(v)));
    for e in [
        LadderEvent::Started,
        LadderEvent::SnapCompleted,
        LadderEvent::ExitStarted,
        LadderEvent::ExitCompleted,
    ] {
        d.ladder(e, |v| w.push(v));
    }
    assert_eq!(
        w,
        [
            Write::Bool("crouching", false),
            Write::Trigger("EnterLadder"),
            Write::Bool("ClimbingLadder", true),
            Write::Bool("ClimbingLadder", false)
        ]
    );
    w.clear();
    assert!(d.perform_stock_emote(true, true, 2, x, |v| w.push(v)));
    assert_eq!(w, [Write::Int("emoteNumber", 2)]);
    let stopped = d.locomotion(
        LocomotionInput {
            dt: 0.01,
            move_input: [1., 0.],
            ..x
        },
        |v| w.push(v),
    );
    assert!(stopped.emote_stopped);
    assert_eq!(d.emote_age, 0.01);
    assert!(!d.perform_stock_emote(true, true, 1, x, |v| w.push(v)));
}
#[test]
fn generic_grab_and_validation_are_separate_and_no_flashlight_named_boolean() {
    let mut a = Vec::new();
    let source = ItemAnimation::default();
    item_begin(source, |w| a.push(w));
    assert_eq!(
        a,
        [
            Write::Bool("GrabInvalidated", false),
            Write::Bool("GrabValidated", false),
            Write::Bool("cancelHolding", false),
            Write::Reset("Throw"),
            Write::Bool("Grab", true)
        ]
    );
    item_grab_validated(|w| a.push(w));
    assert_eq!(a.last(), Some(&Write::Bool("GrabValidated", true)));
    a.clear();
    item_slot_switch(Some(source), None, |w| a.push(w));
    assert_eq!(
        a,
        [
            Write::Bool("GrabValidated", false),
            Write::Bool("Grab", false),
            Write::Bool("cancelHolding", true)
        ]
    );
}
