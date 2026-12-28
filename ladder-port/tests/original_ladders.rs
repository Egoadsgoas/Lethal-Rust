use lre_original_ladder_port::*;
use std::path::Path;
fn data() -> Catalogue {
    Catalogue::load(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../assets/original-experimentation-traversal.json"),
    )
    .unwrap()
}
fn tr(cat: &Catalogue, id: &str) -> Traversal {
    Traversal::new(cat, id, "level3:6903").unwrap()
}
fn fresh(tr: &Traversal, y: f32) -> Player {
    let b = tr.ladder.horizontal.position;
    Player::from_pose([b[0] + 0.3, y, b[2] + 0.4], Rotation::IDENTITY).unwrap()
}
fn press<'a>(id: &'a str, p: &Player) -> Press<'a> {
    Press {
        pointed_collider: Some(id),
        performed: true,
        locally_authorized_player: true,
        seconds_since_item_slot_switch: 0.21,
        camera_position: [
            p.body_position[0],
            p.body_position[1] + 2.35,
            p.body_position[2],
        ],
        player_root_y: p.body_position[1],
        ..Default::default()
    }
}
fn step(t: &mut Traversal, p: &mut Player, dt: f32, y: f32, blocked: bool) -> FrameResult {
    let b = p.body_position;
    t.frame(
        p,
        Frame {
            dt,
            move_y: y,
            player_root_position: b,
            camera_position: [b[0], b[1] + 2.35, b[2]],
            ..Default::default()
        },
        |_| blocked,
    )
    .unwrap()
}
fn prime(t: &mut Traversal) {
    t.tick_cooldown(1.0).unwrap();
    assert_eq!(t.cooldown(), 0.0);
    t.tick_cooldown(0.01).unwrap();
}
fn start(t: &mut Traversal, p: &mut Player) -> PressResult {
    let id = t.ladder.collider_id.clone();
    t.press(p, press(&id, p), |_| false).unwrap()
}
fn ready(t: &mut Traversal, p: &mut Player) {
    prime(t);
    assert_eq!(start(t, p).kind, PressKind::Started);
    assert!(
        !p.controller_enabled && p.entering_animation && p.in_special_animation && !p.is_climbing
    );
    let at = step(t, p, 0.5, 0.0, false);
    assert_eq!(at.stage, Stage::Entering);
    let began = step(t, p, 0.001, 0.0, false);
    assert_eq!(
        (began.stage, began.event),
        (Stage::Climbing, FrameEvent::EnterSnapComplete)
    );
    assert!(
        p.controller_enabled && !p.entering_animation && p.in_special_animation && p.is_climbing
    );
}
fn finish(t: &mut Traversal, p: &mut Player, end: Endpoint) {
    let target = match end {
        Endpoint::Top => t.ladder.top.position,
        Endpoint::Bottom => t.ladder.bottom.position,
    };
    let exact = step(t, p, 0.25, 0.0, false);
    assert_eq!(exact.stage, Stage::Exiting(end));
    assert_eq!(exact.camera_parent_blend, Some(1.0));
    let out = step(t, p, 0.001, 0.0, false);
    assert_eq!(
        (out.stage, out.event),
        (Stage::Idle, FrameEvent::ExitComplete(end))
    );
    assert!(
        out.camera_neutral_requested
            && p.controller_enabled
            && !p.in_special_animation
            && !p.is_climbing
    );
    assert_eq!(t.cooldown(), 1.0);
    for (a, b) in p.body_position.into_iter().zip(target) {
        assert!((a - b).abs() < 2e-6);
    }
}

#[test]
fn all_7_ladders_and_4_real_players_resolve() {
    let c = data();
    assert_eq!(c.ladders().len(), 7);
    for (id, collider) in [
        ("level3:6887", "level3:4253"),
        ("level3:6896", "level3:4329"),
        ("level3:6897", "level3:4341"),
        ("level4:4962", "level4:4778"),
        ("level4:4963", "level4:4779"),
        ("level4:4967", "level4:4795"),
        ("level4:4969", "level4:4797"),
    ] {
        let l = c.ladder(id).unwrap();
        assert_eq!(l.collider_id, collider);
        assert!(l.top.position[1] > l.bottom.position[1]);
        assert_eq!(
            (
                l.timing.snap_seconds,
                l.timing.cooldown_seconds,
                l.timing.serialized_cooldown
            ),
            (0.5, 1.0, 0.0)
        );
    }
    for id in ["level3:6900", "level3:6901", "level3:6902", "level3:6903"] {
        assert_eq!(c.actor_speed(id), Some(3.0));
    }
    assert!(Traversal::new(&c, "level3:6896", "unknown actor").is_err());
    assert!(Traversal::new(&c, "level4:1663", "level3:6903").is_err()); // navigation metadata is not a player use trigger
}
#[test]
fn original_press_checks_zero_cooldown_and_twohanded_special_gate() {
    let c = data();
    let mut t = tr(&c, "level3:6896");
    assert_eq!(t.cooldown(), 1.0);
    assert!(t.ladder.restrictions.two_handed && t.ladder.restrictions.special_character_animation);
    let y = t.ladder.bottom.position[1];
    let mut p = fresh(&t, y);
    let id = t.ladder.collider_id.clone();
    assert_eq!(
        start(&mut t, &mut p).kind,
        PressKind::Rejected(Rejection::Cooldown)
    );
    t.tick_cooldown(1.0).unwrap();
    assert_eq!(
        start(&mut t, &mut p).kind,
        PressKind::Rejected(Rejection::Cooldown)
    );
    t.tick_cooldown(0.001).unwrap();
    let mut x = press(&id, &p);
    x.holding_object = true;
    x.holding_two_handed = true;
    assert_eq!(
        t.press(&mut p, x, |_| panic!("held item did not reach geometry"))
            .unwrap()
            .kind,
        PressKind::Rejected(Rejection::HeldItem)
    );
    assert!(t.cooldown() < 0.0);
    x.holding_two_handed = false;
    assert_eq!(
        t.press(&mut p, x, |_| false).unwrap().kind,
        PressKind::Started
    );
}
#[test]
fn blocked_and_hangar_clicks_still_reset_fall_and_consume_cooldown() {
    let c = data();
    let mut t = tr(&c, "level4:4962");
    let id = t.ladder.collider_id.clone();
    let top = t.ladder.top.position[1];
    let mut p = fresh(&t, top);
    prime(&mut t);
    let mut input = press(&id, &p);
    let r = t
        .press(&mut p, input, |q| {
            assert_eq!(
                (q.kind, q.layer_mask, q.ignore_triggers),
                (ProbeKind::EntryLinecast, 0x42000901, true)
            );
            assert_eq!(q.to[1], top - 2.2 + 2.8);
            true
        })
        .unwrap();
    assert_eq!(r.kind, PressKind::Rejected(Rejection::Obstructed));
    assert!(r.fall_gravity_reset && r.cooldown_consumed && p.controller_enabled);
    assert_eq!(t.cooldown(), 1.0);
    prime(&mut t);
    input.in_hangar_room = true;
    let r = t
        .press(&mut p, input, |_| panic!("hangar reject is before physics"))
        .unwrap();
    assert_eq!(r.kind, PressKind::Rejected(Rejection::InHangarRoom));
    assert!(r.fall_gravity_reset && r.cooldown_consumed);
}
#[test]
fn actual_roof_ladder_climb_rates_exit_both_ends_and_camera_limits() {
    let c = data();
    for end in [Endpoint::Top, Endpoint::Bottom] {
        let mut t = tr(&c, "level3:6887");
        let y = t.ladder.bottom.position[1];
        let mut p = fresh(&t, y);
        p.is_crouching = true;
        ready(&mut t, &mut p);
        assert!(!p.is_crouching);
        let y = p.body_position[1];
        let held = step(&mut t, &mut p, 0.1, 1.0, true);
        assert_eq!(p.body_position[1], y);
        let ray = held.probe.unwrap();
        assert_eq!(
            (ray.kind, ray.layer_mask, ray.ignore_triggers),
            (ProbeKind::ClimbRaycast, 0xbdbb6bb7, true)
        );
        assert!((ray.to[1] - ray.from[1] - 0.15).abs() < 1e-6);
        let dy = if end == Endpoint::Top { 1.0 } else { -1.0 };
        let moved = step(&mut t, &mut p, 0.05, dy, false);
        assert_eq!(moved.stage, Stage::Climbing);
        assert!((p.body_position[1] - y - dy * 0.15).abs() < 2e-6);
        for _ in 0..50 {
            if let Stage::Exiting(_) = t.stage() {
                break;
            }
            step(&mut t, &mut p, 0.05, dy, false);
        }
        assert_eq!(t.stage(), Stage::Exiting(end));
        finish(&mut t, &mut p, end);
    }
    assert_eq!(
        ladder_camera_angles(0.0, 0.0, [100.0, 100.0]),
        [-60.0, 60.0]
    );
    assert_eq!(
        ladder_camera_angles(0.0, 0.0, [-100.0, -100.0]),
        [25.0, -60.0]
    );
}
#[test]
fn short_ladders_preserve_inverted_clamp_and_endpoint_priority() {
    let c = data();
    for id in ["level3:6896", "level3:6897"] {
        for end in [Endpoint::Top, Endpoint::Bottom] {
            let mut t = tr(&c, id);
            let low = t.ladder.bottom.position[1];
            let high = t.ladder.top.position[1];
            assert!(low + 0.3 > high - 2.2);
            let body_y = if end == Endpoint::Top { low } else { high };
            let mut p = fresh(&t, body_y);
            ready(&mut t, &mut p);
            let want = if end == Endpoint::Top {
                low + 0.3
            } else {
                high - 2.2
            };
            assert_eq!(p.body_position[1], want);
            let check = step(&mut t, &mut p, 0.016, 0.0, false);
            assert_eq!(check.event, FrameEvent::Exiting(end));
            finish(&mut t, &mut p, end);
        }
    }
    // A below-bottom sample can simultaneously be in the top test on a short setup.
    assert_eq!(reached_endpoint(0.8, 1.0, 2.1), Some(Endpoint::Bottom));
    assert_eq!(reached_endpoint(2.0, 1.0, 4.0), None);
}
#[test]
fn explicit_cancel_and_death_return_to_controller_without_artificial_teleport() {
    let c = data();
    let mut t = tr(&c, "level4:4967");
    let mut p = fresh(&t, t.ladder.bottom.position[1]);
    ready(&mut t, &mut p);
    let unchanged = p.body_position;
    assert_eq!(start(&mut t, &mut p).kind, PressKind::Cancelled);
    assert_eq!(p.body_position, unchanged);
    assert!(p.controller_enabled && !p.in_special_animation);
    assert_eq!(t.stage(), Stage::Idle);
    ready(&mut t, &mut p);
    let b = p.body_position;
    let r = t
        .frame(
            &mut p,
            Frame {
                dt: 0.02,
                player_dead: true,
                player_root_position: b,
                camera_position: b,
                ..Default::default()
            },
            |_| false,
        )
        .unwrap();
    assert_eq!(r.event, FrameEvent::CancelledByDeath);
    assert!(r.camera_neutral_requested && p.controller_enabled && p.body_position == b);
}
