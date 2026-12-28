use lre_original_physics::*;
use std::{
    path::{Path, PathBuf},
    sync::OnceLock,
};
fn assets() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../assets")
}
fn exp() -> &'static ShipCollision {
    static DATA: OnceLock<ShipCollision> = OnceLock::new();
    DATA.get_or_init(|| {
        ShipCollision::load_experimentation(
            assets().join("experimentation-world-fixture/collision-manifest.json"),
        )
        .unwrap()
    })
}
fn original_player() -> PlayerCapsuleSpec {
    static SHIP: OnceLock<ShipCollision> = OnceLock::new();
    SHIP.get_or_init(|| {
        ShipCollision::load(assets().join("ship-collision-fixture/manifest.json")).unwrap()
    })
    .original_player_capsule("level3:4687")
    .unwrap()
}
fn near(a: f32, b: f32, eps: f32) {
    assert!((a - b).abs() <= eps, "{a} != {b} ± {eps}");
}

#[test]
fn scoped_experimentation_import_has_all_native_shapes_and_mesh_identity() {
    let world = exp();
    let stats = world.stats();
    assert_eq!(world.source_scene, "level4");
    assert_eq!(world.root, "level4:2082");
    assert_eq!(
        world.scene_name,
        "Assets/Scenes/Level1Experimentation.unity"
    );
    assert_eq!(
        (
            stats.source_count,
            stats.active_solids,
            stats.active_sensors,
            stats.inactive
        ),
        (541, 385, 156, 0)
    );
    assert_eq!(
        (
            stats.cuboids,
            stats.affine_box_hulls,
            stats.static_trimeshes,
            stats.convex_hulls,
            world.capsule_count()
        ),
        (412, 20, 76, 8, 25)
    );
    assert_eq!(stats.unique_obj_files, 26);
    assert_eq!(stats.raw_player_shapes_not_imported, 0);
    let terrain = world.source("level4:4325").unwrap();
    let mesh = terrain.0.collision_mesh.as_ref().unwrap();
    assert_eq!(terrain.1, Representation::StaticTrimesh);
    assert_eq!(
        (mesh.source_id.as_str(), mesh.vertices, mesh.triangles),
        ("sharedassets4.assets:149", 143048, 177909)
    );
    assert_eq!(
        world
            .physics_settings
            .as_ref()
            .unwrap()
            .layer_collision_matrix[3],
        0xF3AB2B37
    );
    assert!(ShipCollision::load(
        assets().join("experimentation-world-fixture/collision-manifest.json")
    )
    .is_err());
    assert!(ShipCollision::load_experimentation(
        assets().join("ship-collision-fixture/manifest.json")
    )
    .is_err());
}

#[test]
fn original_ship_ground_markers_project_to_real_outdoor_terrain() {
    let world = exp();
    let player = original_player();
    let f = world
        .filter_for_unity_layer(player.layer, TriggerPolicy::Exclude)
        .unwrap();
    let begin = [-14.608537_f32, 1.7084385, -14.39];
    let last = [-7.670537_f32, 0.40343857, -14.39];
    let dir = [0.0, -1.0, 0.0];
    let mut support = Vec::new();
    for i in 0..8 {
        let t = i as f32 / 7.0;
        let x = begin[0] + (last[0] - begin[0]) * t;
        let o = [x, 7.7084385, begin[2]];
        let hit = world.raycast(o, dir, 15.0, f).unwrap().unwrap();
        let body = world
            .sweep_capsule(o, player.dimensions, dir, 15.0, f)
            .unwrap()
            .unwrap();
        assert_eq!(hit.source.collider_id, "level4:4325", "x={x}");
        assert_eq!(body.source.collider_id, "level4:4325", "x={x}");
        assert!(hit.world_normal[1] > 0.97);
        assert!(body.collider_normal_world[1] > 0.97 && !body.initial_penetration);
        near(hit.world_point[1], body.collider_witness_world[1], 0.025);
        support.push(hit.world_point[1]);
    }
    near(support[0], -3.893092, 3e-4);
    near(support[7], -3.759458, 3e-4);
    assert!((support[0] - begin[1]).abs() > 5.0);
    assert!((support[7] - last[1]).abs() > 4.0);
    // Inspect an authored navigation fixture separately. It is not a grounded spawn point.
    let a = world.anchor("level4:2191").unwrap();
    assert_eq!(a.name, "PlayerShipNavmesh");
    let pt = a.position_unity;
    assert!(world
        .raycast([pt[0], pt[1] + 6.0, pt[2]], dir, 12.0, f)
        .unwrap()
        .is_none());
}

#[test]
fn native_factory_entrance_platform_and_interaction_wall_stay_distinct() {
    let world = exp();
    let player = original_player();
    let f = world
        .filter_for_unity_layer(player.layer, TriggerPolicy::Exclude)
        .unwrap();
    let a = world.anchor("level4:1842").unwrap();
    let p = a.position_unity;
    assert_eq!(a.name, "telePoint");
    let floor_query = [p[0], p[1] + 6.0, p[2]];
    let floor = world
        .raycast(floor_query, [0.0, -1.0, 0.0], 12.0, f)
        .unwrap()
        .unwrap();
    let bare_terrain = world
        .raycast(
            floor_query,
            [0.0, -1.0, 0.0],
            15.0,
            CollisionFilter {
                only_source: Some("level4:4325"),
                ..f
            },
        )
        .unwrap()
        .unwrap();
    let capsule_floor = world
        .sweep_capsule(floor_query, player.dimensions, [0.0, -1.0, 0.0], 12.0, f)
        .unwrap()
        .unwrap();
    assert_eq!(floor.source.collider_id, "level4:4286");
    assert_eq!(capsule_floor.source.collider_id, "level4:4286");
    near(floor.world_point[1], 2.916252, 3e-4);
    near(capsule_floor.collider_witness_world[1], 2.916252, 3e-4);
    near(bare_terrain.world_point[1], 0.069806, 3e-4);
    let pos = [
        p[0] + 1.5,
        floor.world_point[1] + player.dimensions.height * 0.5 + player.skin_width,
        p[2],
    ];
    let wall = world
        .raycast(pos, [-1.0, 0.0, 0.0], 5.0, f)
        .unwrap()
        .unwrap();
    assert_eq!(wall.source.collider_id, "level4:4525");
    assert_eq!(wall.source.transform_id, "level4:1817");
    assert_eq!(wall.source.layer, 9);
    assert!(!wall.source.fields.trigger);
    near(wall.distance_m, 1.935398, 2e-4);
    assert!(wall.world_normal[0] > 0.999);
    let cap = world
        .sweep_capsule(pos, player.dimensions, [-1.0, 0.0, 0.0], 5.0, f)
        .unwrap()
        .unwrap();
    assert_eq!(cap.source.collider_id, "level4:4525");
    assert!(!cap.initial_penetration);
    near(
        cap.distance_m + player.dimensions.radius,
        wall.distance_m,
        5e-4,
    );
    let fire = world.anchor("level4:1523").unwrap().position_unity;
    let fire_floor = world
        .raycast([fire[0], fire[1] + 6.0, fire[2]], [0.0, -1.0, 0.0], 12.0, f)
        .unwrap()
        .unwrap();
    assert_eq!(fire_floor.source.collider_id, "level4:4408");
    near(fire_floor.world_point[1], 25.337470, 3e-4);
}

#[test]
fn native_tank_and_nonuniform_pipe_keep_true_capsule_axis_and_radii() {
    let world = exp();
    let f = world
        .filter_for_unity_layer(3, TriggerPolicy::Exclude)
        .unwrap();
    for id in ["level4:4866", "level4:4868"] {
        let (s, k) = world.source(id).unwrap();
        assert_eq!(k, Representation::AxisCapsule);
        assert_eq!(s.fields.direction, Some(2));
        let c = s.box_center().unwrap();
        // Independent expected axes from the serialized double matrix; the
        // actual cast uses Parry f32 narrow phase on world-space endpoints.
        let basis = |axis: usize| {
            let delta = std::array::from_fn::<_, 3, _>(|i| s.unity_world[i][axis]);
            let norm = delta.iter().map(|x| x * x).sum::<f64>().sqrt();
            (delta.map(|x| (x / norm) as f32), norm as f32)
        };
        let (x, sx) = basis(0);
        let (_, sy) = basis(1);
        let (z, sz) = basis(2);
        let radius = s.fields.radius.unwrap() * sx.max(sy);
        let half = (s.fields.height.unwrap() * sz / 2.0).max(radius);
        for (dir, dimension) in [(x, radius), (z, half)] {
            let origin = std::array::from_fn(|i| c[i] + dir[i] * (dimension + 2.0));
            let hit = world
                .raycast(
                    origin,
                    dir.map(|x| -x),
                    8.0,
                    CollisionFilter {
                        only_source: Some(id),
                        ..f
                    },
                )
                .unwrap()
                .unwrap();
            assert_eq!(hit.source.collider_id, id);
            near(hit.distance_m, 2.0, 1e-3);
        }
    }
}
