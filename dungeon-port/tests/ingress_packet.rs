use lre_original_dungeon::placement::{
    entrance::runtime::{Frame, Gates, Outcome, Player},
    ingress_packet::{DetachedIngress, LiveBlocker, Scene},
};
use std::path::Path;
fn port() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap()
}
#[test]
fn two_authentic_scene_batches_preserve_original_counts_paths_and_physics_and_block_live() {
    let mut scene = DetachedIngress::load(port(), 42).unwrap();
    let blocker = scene.readiness().unwrap_err();
    assert!(blocker.contains(&LiveBlocker::ContinuousOriginalApproachUnverified));
    let before = scene.packet();
    assert!(before.detached_entrance.is_none());
    assert_eq!(
        before
            .batches
            .iter()
            .map(|b| b.instance_count)
            .sum::<usize>(),
        23
    );
    assert_eq!(
        before
            .batches
            .iter()
            .map(|b| b.triangle_instances)
            .sum::<u64>(),
        9847
    );
    assert_eq!(before.isolated_placement_colliders.len(), 13);
    assert!(before.diagnostic_only && !before.live_release_allowed);
    assert_eq!(
        before.batches[0].source_fixture_relative_path,
        "assets/factory-first-tile-fixture/manifest.json"
    );
    assert_eq!(
        before.batches[0].root_world_unity,
        [-24.35167121887207, -219.59142220020294, 69.90082550048828]
    );
    assert_eq!(
        before.batches[1].root_world_unity,
        [-15.976689338684082, -219.6106630563736, 67.90084385871887]
    );
    for b in &before.batches {
        let v = &b.document;
        assert!(v["diagnostic_only"] == true && v["live_release_allowed"] == false);
        for r in v["instances"].as_array().unwrap() {
            assert_eq!(r["mesh_in_world_space"], false);
            assert_eq!(r["ancestry"], r["sourceAncestry"]);
            assert_eq!(
                r["worldMatrixUnityRowMajor"],
                r["sourceWorldMatrixUnityRowMajor"]
            );
            assert_eq!(r["ancestry"][2]["id"], "level4:1681");
            assert!(r["mesh"].as_str().unwrap().starts_with("meshes/"));
        }
    }
    let inside = scene.activate_detached_postgen_replay().unwrap();
    assert_eq!(inside.endpoint.collider, "sharedassets1.assets:15601");
    assert!(scene.activate_detached_postgen_replay().is_err());
    let after = scene.packet();
    assert!(after.detached_entrance.is_some());
    assert_eq!(after.main_outside_interaction_box, "level4:4525");
    assert_eq!(
        after.main_inside_interaction_box,
        "sharedassets1.assets:15601"
    );
    assert_eq!(scene.readiness().unwrap_err(), blocker);
    assert!(DetachedIngress::load(port(), -3869).is_err()); // actual native Mansion, absent fixture.
}
#[test]
fn source_transfer_changes_only_diagnostic_scene_and_never_promotes_readiness() {
    let mut scene = DetachedIngress::load(port(), 42).unwrap();
    let mut player = Player {
        world_position: [-112.55, 2.91625, -17.65350],
        server_position: [-112.55, 2.91625, -17.65350],
        body_euler: [2., 30., -1.],
        inside_factory: false,
        in_elevator: false,
        in_hangar_ship_room: false,
        controller_enabled: true,
        teleporting_this_frame: false,
        teleported_last_frame: false,
        time_since_taking_gravity_damage: 6.,
        average_velocity: 0.,
        item_slots_in_factory: vec![],
        item_only_slot_in_factory: None,
    };
    let frame = |i: u32, p: [f32; 3]| Frame {
        camera_position: p,
        camera_forward: [-1., 0., 0.],
        dt: 1. / 64.,
        realtime_seconds: i as f32 / 64.,
        interact_held: true,
        gates: Gates::default(),
    };
    let surface = [-112.55, 5.27615, -17.65350];
    assert_eq!(
        scene
            .pick(&frame(0, surface), &player)
            .unwrap()
            .unwrap()
            .source_box,
        "level4:4525"
    );
    for i in 1..=97 {
        let r = scene.step(frame(i, surface), &mut player).unwrap();
        assert!(r.diagnostic_scene_change.is_none() && !r.may_publish_live);
        if i == 97 {
            assert!(matches!(r.result.outcome, Outcome::Blocked { .. }));
        }
    }
    assert!(!player.inside_factory);
    scene.activate_detached_postgen_replay().unwrap();
    let mut into = false;
    for i in 98..=265 {
        let r = scene.step(frame(i, surface), &mut player).unwrap();
        assert!(!r.may_publish_live);
        if r.diagnostic_scene_change == Some(Scene::FactoryTwoRoomDiagnostic) {
            assert!(matches!(
                r.result.outcome,
                Outcome::Travel {
                    now_inside: true,
                    ..
                }
            ));
            into = true;
            break;
        }
    }
    assert!(into && player.inside_factory);
    let [x, y, z] = player.world_position;
    let mut back = false;
    for i in 266..=335 {
        let r = scene
            .step(frame(i, [x, y + 2.3599, z]), &mut player)
            .unwrap();
        assert!(!r.may_publish_live);
        if r.diagnostic_scene_change == Some(Scene::ExperimentationOuter) {
            assert!(matches!(
                r.result.outcome,
                Outcome::Travel {
                    now_inside: false,
                    ..
                }
            ));
            back = true;
            break;
        }
    }
    assert!(back && !player.inside_factory && scene.readiness().is_err());
}
