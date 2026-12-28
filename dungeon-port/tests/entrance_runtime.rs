use lre_original_dungeon::{
    entry::Factory,
    placement::{
        entrance::{runtime::*, EntranceScene, EntranceSource, Lifecycle},
        FactoryEcs, SourceTile, StartRoomSource,
    },
    Experimentation,
};
use lre_original_physics::{ShipCollision, TriggerPolicy};
use serde_json::Value;
use std::{
    io::{BufRead, BufReader},
    path::Path,
};
const DT: f32 = 1. / 64.;
fn frame(p: [f32; 3], d: [f32; 3], f: u32) -> Frame {
    Frame {
        camera_position: p,
        camera_forward: d,
        dt: DT,
        realtime_seconds: f as f32 * DT,
        interact_held: true,
        gates: Gates::default(),
    }
}
fn player() -> Player {
    Player {
        world_position: [-112.55, 2.91625, -17.65350],
        server_position: [-112.55, 2.91625, -17.65350],
        body_euler: [2., 30., -1.],
        inside_factory: false,
        in_elevator: true,
        in_hangar_ship_room: true,
        controller_enabled: true,
        teleporting_this_frame: false,
        teleported_last_frame: false,
        time_since_taking_gravity_damage: 6.,
        average_velocity: 1.75,
        item_slots_in_factory: vec![None, Some(false), None, Some(false)],
        item_only_slot_in_factory: Some(false),
    }
}
#[test]
fn actual_outdoor_ray_hold_blocked_then_main_entry_and_reverse_with_original_world_colliders() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let assets = root.join("../assets");
    let file = assets.join("original-factory-dungen.json");
    let game =
        Experimentation::load(&file, &assets.join("original-spawn-serialized.json")).unwrap();
    let factory = Factory::load(&file).unwrap();
    let plan = factory
        .first_main_path(&game.first_floor(42, true))
        .unwrap();
    let start = SourceTile::load(
        &assets.join("factory-first-tile-fixture/manifest.json"),
        &assets.join("ship-collision-fixture/manifest.json"),
    )
    .unwrap();
    let second =
        StartRoomSource::load(&assets.join("factory-start-room-fixture/manifest.json")).unwrap();
    let source_file = root.join("private/entrance-source.json");
    let source = EntranceSource::load(&source_file).unwrap();
    let proof = root.join("../ship-walk/private-output/source-interaction.json");
    let mut world = FactoryEcs::default();
    world.admit_first(&start, &plan).unwrap();
    world.admit_second(&second, &factory, &plan).unwrap();
    let mut link = EntranceScene::new(&source);
    let moon = ShipCollision::load_experimentation(
        assets.join("experimentation-world-fixture/collision-manifest.json"),
    )
    .unwrap();
    let mut machine = EntranceRuntime::load(&source_file, &proof).unwrap();
    let mut local = player();
    // Isolated fixture close to the source door. This is not a walking or collision-resolved itinerary.
    let f = moon
        .filter_for_unity_layer(3, TriggerPolicy::Exclude)
        .unwrap();
    let support = moon
        .raycast(
            [
                local.world_position[0],
                local.world_position[1] + 1.0,
                local.world_position[2],
            ],
            [0., -1., 0.],
            1.2,
            f,
        )
        .unwrap()
        .unwrap();
    assert_eq!(support.source.collider_id, "level4:4286");
    assert!((support.world_point[1] - 2.91625).abs() < 0.003);
    let p = [
        local.world_position[0],
        support.world_point[1] + 2.3599,
        local.world_position[2],
    ];
    let direction = [-1., 0., 0.];
    let direct = machine
        .pick(&frame(p, direction, 0), false, &moon, &world, &link)
        .unwrap()
        .unwrap();
    assert_eq!(direct.source_box, "level4:4525");
    assert!(direct.distance_m > 0.3 && direct.distance_m < 1.6);
    assert!(machine
        .pick(&frame(p, [1., 0., 0.], 0), false, &moon, &world, &link)
        .unwrap()
        .is_none());
    assert!(machine
        .pick(
            &frame([p[0] + 4., p[1], p[2]], direction, 0),
            false,
            &moon,
            &world,
            &link
        )
        .unwrap()
        .is_none());
    let fire = moon.world_bounds("level4:4610").unwrap();
    let fire_center = std::array::from_fn::<_, 3, _>(|i| (fire[0][i] + fire[1][i]) * 0.5);
    assert!(machine
        .pick(
            &frame(
                [fire_center[0] + 1., fire_center[1], fire_center[2]],
                direction,
                0
            ),
            false,
            &moon,
            &world,
            &link
        )
        .unwrap()
        .is_none());
    // Reticle points to a source interaction despite no generated interior endpoint.
    assert!(matches!(
        machine
            .step(frame(p, direction, 1), &mut local, &moon, &world, &link)
            .unwrap()
            .outcome,
        Outcome::Holding { .. }
    ));
    let mut release = frame(p, direction, 2);
    release.interact_held = false;
    assert_eq!(
        machine
            .step(release, &mut local, &moon, &world, &link)
            .unwrap()
            .request_finish_opening_on_release,
        Some(Side::Outside)
    );
    let before = local.clone();
    for i in 3..=98 {
        let r = machine
            .step(frame(p, direction, i), &mut local, &moon, &world, &link)
            .unwrap();
        assert!(matches!(r.outcome, Outcome::Holding { .. })); // exactly 1.5 seconds at tick 98 is still holding.
    }
    let fail = machine
        .step(frame(p, direction, 99), &mut local, &moon, &world, &link)
        .unwrap();
    assert!(matches!(
        fail.outcome,
        Outcome::Blocked {
            title: "???",
            message: "The entrance appears to be blocked."
        }
    ));
    assert_eq!(local, before);
    assert_eq!(machine.active_cooldown(Side::Outside), 1.);
    assert_eq!(machine.used_at(Side::Outside), None);

    link.apply(Lifecycle::SpawnSyncedProps, &source, &world)
        .unwrap()
        .unwrap();
    let mut machine = EntranceRuntime::load(&source_file, &proof).unwrap();
    // No action from a held key with an unrelated camera target or typing/menu open.
    for i in 1..=4 {
        let mut bad = frame(p, direction, i);
        if i % 2 == 0 {
            bad.gates.typing = true;
        } else {
            bad.gates.is_owner = false;
        }
        assert!(matches!(
            machine
                .step(bad, &mut local, &moon, &world, &link)
                .unwrap()
                .outcome,
            Outcome::Idle
        ));
    }
    let mut opened = 0;
    for i in 5..=100 {
        let e = machine
            .step(frame(p, direction, i), &mut local, &moon, &world, &link)
            .unwrap();
        assert!(matches!(
            e.outcome,
            Outcome::Holding {
                side: Side::Outside,
                ..
            }
        ));
        if e.request_start_opening == Some(Side::Outside) {
            opened += 1;
        }
    }
    assert_eq!(opened, 1);
    assert!(!local.inside_factory);
    let into = machine
        .step(frame(p, direction, 101), &mut local, &moon, &world, &link)
        .unwrap();
    let into_step = serde_json::to_value(&into).unwrap();
    let Outcome::Travel {
        source: outer,
        destination: inner,
        target_position: target,
        target_yaw: yaw,
        now_inside: true,
    } = into.outcome
    else {
        panic!("input never traversed linked ID0: {into_step}")
    };
    assert_eq!(outer, "level4:5053");
    assert_eq!(inner, "sharedassets1.assets:18289");
    assert_eq!(into.request_finish_after_teleport, Some(Side::Outside));
    assert_eq!(machine.used_at(Side::Outside), Some(101. * DT));
    assert_eq!(machine.active_cooldown(Side::Outside), 1.);
    assert!(
        local.inside_factory
            && local.controller_enabled
            && local.teleporting_this_frame
            && local.teleported_last_frame
    );
    assert!(!local.in_elevator && !local.in_hangar_ship_room);
    assert_eq!(local.time_since_taking_gravity_damage, 1.);
    assert_eq!(local.average_velocity, 0.);
    assert_eq!(local.world_position, target);
    assert_eq!(local.server_position, target);
    assert_eq!(local.body_euler, [2., yaw, -1.]);
    assert_eq!(
        local.item_slots_in_factory,
        vec![None, Some(true), None, Some(true)]
    );
    assert_eq!(local.item_only_slot_in_factory, Some(true));
    let ret = [target[0], target[1] + 2.3599, target[2]];
    let back = machine
        .pick(&frame(ret, direction, 102), true, &moon, &world, &link)
        .unwrap()
        .unwrap();
    assert_eq!(back.source_box, "sharedassets1.assets:15601");
    assert!(machine
        .pick(&frame(ret, [1., 0., 0.], 102), true, &moon, &world, &link)
        .unwrap()
        .is_none());
    assert!(machine
        .pick(
            &frame([target[0] - 0.8, -218.04, target[2]], direction, 102),
            true,
            &moon,
            &world,
            &link
        )
        .unwrap()
        .is_none());
    let mut went_out = None;
    // 0.8 s threshold: 51 frames 0.796875 s, 52 frames 0.8125 s.
    for i in 102..=153 {
        let e = machine
            .step(frame(ret, direction, i), &mut local, &moon, &world, &link)
            .unwrap();
        if i < 153 {
            assert!(matches!(
                e.outcome,
                Outcome::Holding {
                    side: Side::Inside,
                    ..
                }
            ));
        } else {
            went_out = Some(e);
        }
    }
    let back = went_out.unwrap();
    let back_step = serde_json::to_value(&back).unwrap();
    let Outcome::Travel {
        source: inner,
        destination: outer,
        target_position: target_back,
        now_inside: false,
        ..
    } = back.outcome
    else {
        panic!("no reverse travel")
    };
    assert_eq!(outer, "level4:5053");
    assert_eq!(inner, "sharedassets1.assets:18289");
    assert_eq!(machine.used_at(Side::Inside), Some(153. * DT));
    assert_eq!(local.world_position, target_back);
    assert!(!local.inside_factory);
    assert_eq!(
        local.item_slots_in_factory,
        vec![None, Some(false), None, Some(false)]
    );
    assert_eq!(local.item_only_slot_in_factory, Some(false));
    assert_ne!(target, target_back);
    let report = serde_json::json!({"scope":"detached input fixture, not continuous traveled route","mapSeed":42,"outsideRay":direct,
        "blockedBeforeMapgen":fail,"inside":into_step,"outside":back_step,"sourceFootSupport":support.source.collider_id,
        "outdoorEye":p,"indoorEye":ret,"rayExactOriginalSources":true,"fireExitFabricated":false});
    if let Some(output) = std::env::var_os("LRE_ENTRANCE_RUNTIME_REPORT") {
        std::fs::write(output, serde_json::to_string_pretty(&report).unwrap()).unwrap();
    }
    println!("Actual signed source rays: level4:4525 {:.5} m, inside :15601 after 52 hold frames; outside 97 frames; source poses {:?}↔{:?}",direct.distance_m,target_back,target);
}
#[test]
fn exact_native_hold_fill_and_cooldown_step_vectors() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let file = std::fs::File::open(root.join("private/oracle/entrance-runtime.jsonl"))
        .expect("run verify-entrance-runtime.ps1");
    let mut n = 0;
    for line in BufReader::new(file).lines() {
        let v: Value = serde_json::from_str(&line.unwrap()).unwrap();
        let as_f = |k: &str| v[k].as_f64().unwrap() as f32;
        let mut fill = as_f("beforeFill");
        let mut cooldown = as_f("beforeCooldown");
        assert_eq!(
            hold_fill_step(&mut fill, as_f("dt"), as_f("threshold"), as_f("speed")),
            v["completed"].as_bool().unwrap()
        );
        countdown_step(&mut cooldown, as_f("dt"));
        assert_eq!(fill.to_bits(), as_f("afterFill").to_bits(), "fill {n}");
        assert_eq!(
            cooldown.to_bits(),
            as_f("afterCooldown").to_bits(),
            "cooldown {n}"
        );
        n += 1;
    }
    assert_eq!(n, 3008);
    println!("{n} exact native managed hold-fill and cooldown replay vectors.");
}
