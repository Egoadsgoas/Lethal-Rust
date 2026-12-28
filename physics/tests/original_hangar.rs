use lre_original_physics::*;
use std::{path::Path, sync::OnceLock};

fn world() -> &'static ShipCollision {
    static DATA: OnceLock<ShipCollision> = OnceLock::new();
    DATA.get_or_init(|| {
        ShipCollision::load(
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../assets/ship-collision-fixture/manifest.json"),
        )
        .unwrap()
    })
}
fn within(a: f32, b: f32, epsilon: f32) {
    assert!((a - b).abs() <= epsilon, "{a} != {b} ± {epsilon}");
}

#[test]
fn original_counts_and_settings_stay_exact() {
    let w = world();
    assert_eq!(w.root, "level3:2750");
    assert_eq!(w.source_scene, "level3");
    assert_eq!(
        w.stats(),
        ImportStats {
            source_count: 117,
            active_solids: 89,
            active_sensors: 23,
            inactive: 5,
            cuboids: 106,
            authored_negative_box_sizes: 1,
            affine_box_hulls: 0,
            static_trimeshes: 7,
            convex_hulls: 4,
            unique_obj_files: 10,
            raw_player_shapes_not_imported: 88,
        }
    );
    let p = w.physics_settings.as_ref().unwrap();
    assert_eq!(p.source_id, "globalgamemanagers:10");
    assert_eq!(p.gravity_unity.y, -32.0);
    within(p.default_contact_offset, 0.01, 1e-6);
    assert_eq!(p.layer_names[&3], "Player");
    assert_eq!(p.layer_collision_matrix[3], 0xF3AB2B37);
    let source = w.source("level3:4208").unwrap();
    assert_eq!(source.0.fields.size.unwrap().z, -0.38);
    assert_eq!(source.1, Representation::Cuboid);
    assert_eq!(
        w.source("level3:4197")
            .unwrap()
            .0
            .collision_mesh
            .as_ref()
            .unwrap()
            .source_id,
        "sharedassets3.assets:1210"
    );
    assert_eq!(
        w.source("level3:4205").unwrap().1,
        Representation::UncookedConvexHull
    );
}

#[test]
fn actual_spawn_capsule_and_ship_mesh_floor() {
    let w = world();
    let p = w.original_player_capsule("level3:4684").unwrap();
    assert_eq!(p.center_world, [4.08, 1.541, -12.84]);
    assert_eq!(
        (p.dimensions.radius, p.dimensions.height, p.center_local.y),
        (0.4, 2.5, 1.28)
    );
    assert_eq!(
        (
            p.skin_width,
            p.step_offset,
            p.slope_limit_degrees,
            p.min_move_distance
        ),
        (0.08, 0.44, 48.0, 0.001)
    );
    let f = w
        .filter_for_unity_layer(p.layer, TriggerPolicy::Exclude)
        .unwrap();
    let h = w
        .raycast(p.center_world, [0.0, -2.0, 0.0], 3.0, f)
        .unwrap()
        .unwrap();
    assert_eq!(h.source.collider_id, "level3:4197");
    within(h.world_point[1], 0.241715, 1e-5);
    assert!(h.world_normal[1] > 0.999);
    let contact = w
        .sweep_capsule(p.center_world, p.dimensions, [0.0, -1.0, 0.0], 1.0, f)
        .unwrap()
        .unwrap();
    assert_eq!(contact.source.collider_id, "level3:4197");
    assert!(!contact.initial_penetration);
    assert!(contact.collider_normal_world[1] > 0.999);
    within(contact.collider_witness_world[1], h.world_point[1], 1e-5);
    // Axis-aligned lower hemisphere bottom projects to the same floor point:
    within(
        contact.distance_m,
        p.center_world[1] - p.dimensions.height / 2.0 - h.world_point[1],
        3e-5,
    );
    assert!(w
        .overlaps_capsule(p.center_world, p.dimensions, f)
        .unwrap()
        .is_empty());
}

#[test]
fn actual_hangar_sidewall_blocks_ray_and_capsule() {
    let w = world();
    let p = w.original_player_capsule("level3:4684").unwrap();
    let f = w
        .filter_for_unity_layer(p.layer, TriggerPolicy::Exclude)
        .unwrap();
    let o = [1.5, 1.9, -13.6];
    let d = [0.0, 0.0, 1.0];
    let h = w.raycast(o, d, 6.0, f).unwrap().unwrap();
    let c = w
        .sweep_capsule(o, p.dimensions, d, 6.0, f)
        .unwrap()
        .unwrap();
    assert_eq!(h.source.collider_id, "level3:4197");
    assert_eq!(c.source.collider_id, "level3:4197");
    within(h.distance_m, 1.565144, 2e-5);
    within(c.distance_m, 1.119467, 4e-4);
    assert!(c.distance_m < h.distance_m && c.collider_normal_world[2] < -0.8);
}

#[test]
fn door_surface_and_player_sweep_use_real_sources() {
    let w = world();
    let p = w.original_player_capsule("level3:4684").unwrap();
    let f = w
        .filter_for_unity_layer(p.layer, TriggerPolicy::Exclude)
        .unwrap();
    let direction = [-1.0, 0.0, 0.0];
    let ray = w
        .raycast([1.0, 2.1, -14.0], direction, 8.0, f)
        .unwrap()
        .unwrap();
    assert_eq!(ray.source.collider_id, "level3:4238");
    within(ray.distance_m, 6.523149, 2e-5);
    assert!(ray.world_normal[0] > 0.99);
    for id in ["level3:4214", "level3:4238"] {
        let (source, kind) = w.source(id).unwrap();
        assert_eq!(kind, Representation::Cuboid);
        assert!(source.name.starts_with("HangarDoor") && !source.fields.trigger);
        let c = source.box_center().unwrap();
        let o = [c[0] + 3.0, c[1], c[2]];
        let filter = CollisionFilter {
            only_source: Some(id),
            ..f
        };
        let hit = w.raycast(o, direction, 6.0, filter).unwrap().unwrap();
        let sweep = w
            .sweep_capsule(o, p.dimensions, direction, 6.0, filter)
            .unwrap()
            .unwrap();
        let bounds = w.world_bounds(id).unwrap();
        assert_eq!(sweep.source.collider_id, id);
        assert!(!sweep.initial_penetration);
        within(hit.world_point[0], bounds[1][0], 5e-6);
        within(hit.distance_m - sweep.distance_m, p.dimensions.radius, 1e-4);
    }
    let nearer = w
        .sweep_capsule([1.0, 1.9, -14.0], p.dimensions, direction, 8.0, f)
        .unwrap()
        .unwrap();
    assert_eq!(nearer.source.collider_id, "level3:4272"); // actual framing clips the wider sweep first
    assert!(nearer.distance_m < ray.distance_m);
}

#[test]
fn enabled_triggers_do_not_block_and_disabled_triggers_are_excluded() {
    let w = world();
    let p = w.original_player_capsule("level3:4684").unwrap();
    let c = w.source("level3:4335").unwrap().0.box_center().unwrap();
    let o = w.source("level3:4230").unwrap().0.box_center().unwrap();
    let solids = CollisionFilter {
        only_source: Some("level3:4335"),
        ..Default::default()
    };
    assert!(w
        .overlaps_capsule(c, p.dimensions, solids)
        .unwrap()
        .is_empty());
    let sensor = CollisionFilter {
        layer_mask: 1 << 13,
        triggers: TriggerPolicy::Only,
        ..solids
    };
    let overlap = w.overlaps_capsule(c, p.dimensions, sensor).unwrap();
    assert_eq!(overlap.len(), 1);
    assert!(overlap[0].fields.enabled && overlap[0].fields.trigger);
    assert_eq!(overlap[0].name, "ShipDoorClosed");
    let wrong_layer = CollisionFilter {
        layer_mask: 1 << 8,
        ..sensor
    };
    assert!(w
        .overlaps_capsule(c, p.dimensions, wrong_layer)
        .unwrap()
        .is_empty());
    let disabled = CollisionFilter {
        only_source: Some("level3:4230"),
        ..sensor
    };
    assert!(!w.source("level3:4230").unwrap().0.fields.enabled);
    assert!(w
        .overlaps_capsule(o, p.dimensions, disabled)
        .unwrap()
        .is_empty());
}

#[test]
fn static_player_mask_rejects_placement_and_invalid_query_data_is_reported() {
    let w = world();
    let p = w.original_player_capsule("level3:4684").unwrap();
    let c = w.source("level3:4208").unwrap().0.box_center().unwrap();
    let o = [c[0] + 0.3, c[1], c[2]];
    let chosen = CollisionFilter {
        only_source: Some("level3:4208"),
        ..Default::default()
    };
    assert_eq!(
        w.raycast(o, [-1.0, 0.0, 0.0], 0.6, chosen)
            .unwrap()
            .unwrap()
            .source
            .layer,
        26
    );
    let physics = CollisionFilter {
        only_source: chosen.only_source,
        ..w.filter_for_unity_layer(p.layer, TriggerPolicy::Exclude)
            .unwrap()
    };
    assert!(w
        .raycast(o, [-1.0, 0.0, 0.0], 0.6, physics)
        .unwrap()
        .is_none());
    assert!(w
        .filter_for_unity_layer(32, TriggerPolicy::Exclude)
        .is_err());
    assert!(w.raycast(o, [0.0, 0.0, 0.0], 0.6, chosen).is_err());
    assert!(w
        .overlaps_capsule(
            o,
            Capsule {
                radius: 0.4,
                height: 0.4
            },
            chosen
        )
        .is_err());
}

#[test]
fn recorded_ship_floor_grazing_cast_blocks_without_claiming_penetration() {
    let w = world();
    let p = w.original_player_capsule("level3:4687").unwrap();
    let f = w.filter_for_unity_layer(p.layer, TriggerPolicy::Exclude).unwrap();
    let c = [3.2424963, 1.4902247, -14.640892];
    assert!(w.overlaps_capsule(c, p.dimensions, f).unwrap().is_empty());
    let contact = w.sweep_capsule(c, p.dimensions, [0., -1., 0.], 0.15, f).unwrap().unwrap();
    assert_eq!(contact.source.collider_id, "level3:4197");
    assert!(contact.distance_m < 0.001 && contact.collider_normal_world[1] > 0.99);
    assert!(!contact.initial_penetration, "nearby floor contact is not an initial overlap");
    let embedded = [c[0], c[1] - 0.01, c[2]];
    assert!(w.overlaps_capsule(embedded, p.dimensions, f).unwrap().iter().any(|s| s.collider_id == "level3:4197"));
    let hit = w.sweep_capsule(embedded, p.dimensions, [0., -1., 0.], 0.15, f).unwrap().unwrap();
    assert_eq!(hit.source.collider_id, "level3:4197");
    assert!(hit.initial_penetration, "true penetration of the same mesh must still be rejected");
}
