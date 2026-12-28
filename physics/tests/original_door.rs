use lre_original_physics::{door::HangarDoorAnimation, *};
use std::path::{Path, PathBuf};
fn assets() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../assets")
}
fn start() -> (ShipCollision, HangarDoorAnimation) {
    let a = assets();
    (
        ShipCollision::load(a.join("ship-collision-fixture/manifest.json")).unwrap(),
        HangarDoorAnimation::load(a.join("original-ship-door-curves.json")).unwrap(),
    )
}
fn close(x: f64, y: f64, eps: f64) {
    assert!((x - y).abs() <= eps, "{x} != {y} ± {eps}");
}
const ORIGIN: Vec3 = [-4.9, 1.9, -14.2];
const DIRECTION: Vec3 = [-1.0, 0.0, 0.0];
const TRAVEL: f32 = 1.9;

#[test]
fn original_open_close_moves_collision_without_synthetic_blockers() {
    let (mut world, clips) = start();
    let player = world.original_player_capsule("level3:4687").unwrap();
    let mask = world
        .filter_for_unity_layer(player.layer, TriggerPolicy::Exclude)
        .unwrap();
    let cap = player.dimensions;
    let original = world.stats();
    let original_filter = CollisionFilter {
        only_source: Some("level3:4238"),
        ..mask
    };
    let ground = world.world_bounds("level3:4197").unwrap();
    let high = world.source("level3:4219").unwrap().0.unity_world;
    let (_, end) = clips.clip_range("ShipDoorOpen").unwrap();
    let closed = world
        .apply_hangar_door_clip(&clips, "ShipDoorOpen", -1.0)
        .unwrap();
    assert_eq!(closed.sampled_seconds, 0.0);
    let r = world
        .raycast(ORIGIN, DIRECTION, TRAVEL, mask)
        .unwrap()
        .unwrap();
    let s = world
        .sweep_capsule(ORIGIN, cap, DIRECTION, TRAVEL, mask)
        .unwrap()
        .unwrap();
    assert_eq!(r.source.collider_id, "level3:4238");
    assert_eq!(s.source.collider_id, "level3:4238");
    assert!(!s.initial_penetration);
    close(r.distance_m as f64, 0.62314844, 2e-6);
    close(s.distance_m as f64, 0.22310872, 3e-4);
    assert!(world
        .raycast(ORIGIN, DIRECTION, TRAVEL, original_filter)
        .unwrap()
        .is_some());
    let partial = world
        .apply_hangar_door_clip(&clips, "ShipDoorOpen", end * 0.5)
        .unwrap();
    assert_eq!(partial.source_clip, "sharedassets3.assets:1272");
    let r = world
        .raycast(ORIGIN, DIRECTION, TRAVEL, mask)
        .unwrap()
        .unwrap();
    assert_eq!(r.source.collider_id, "level3:4214");
    let full = world
        .apply_hangar_door_clip(&clips, "ShipDoorOpen", end + 10.0)
        .unwrap();
    assert_eq!(full.sampled_seconds, end);
    assert_eq!(full.poses.len(), 3);
    assert!(world
        .raycast(ORIGIN, DIRECTION, TRAVEL, mask)
        .unwrap()
        .is_none());
    assert!(world
        .raycast(ORIGIN, DIRECTION, TRAVEL, original_filter)
        .unwrap()
        .is_none());
    assert!(world
        .sweep_capsule(ORIGIN, cap, DIRECTION, TRAVEL, mask)
        .unwrap()
        .is_none());
    let cube = full
        .poses
        .iter()
        .find(|p| p.collider_id == "level3:4219")
        .unwrap();
    close(cube.local_position[1], -14.220000267028809, 1e-12);
    assert!(cube.world_bounds[1][1] < -12.0);
    assert_eq!(
        world.world_bounds(cube.collider_id).unwrap(),
        cube.world_bounds
    );
    assert_eq!(world.source("level3:4219").unwrap().0.unity_world, high);
    assert_eq!(world.world_bounds("level3:4197").unwrap(), ground);
    let (_, end) = clips.clip_range("ShipDoorClose").unwrap();
    world
        .apply_hangar_door_clip(&clips, "ShipDoorClose", end)
        .unwrap();
    assert!(world
        .raycast(ORIGIN, DIRECTION, TRAVEL, original_filter)
        .unwrap()
        .is_some());
    assert!(world
        .sweep_capsule(ORIGIN, cap, DIRECTION, TRAVEL, mask)
        .unwrap()
        .is_some());
    assert_eq!(world.stats(), original);
}

#[test]
fn all_clips_match_exported_original_source_checkpoints() {
    let (mut world, clips) = start();
    let path = assets().join("original-ship-door-curves.json");
    let asset: serde_json::Value = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
    for doc in asset["clips"].as_array().unwrap() {
        let name = doc["name"].as_str().unwrap();
        let clips_times = clips.clip_range(name).unwrap();
        for (t, which) in [(clips_times.0, "start_pose"), (clips_times.1, "end_pose")] {
            let actual = world.apply_hangar_door_clip(&clips, name, t).unwrap();
            for pose in actual.poses {
                let target = &world.source(pose.collider_id).unwrap().0.name;
                for (i, key) in ["x", "y", "z"].into_iter().enumerate() {
                    let v = doc[which][target]["localPosition"][key].as_f64().unwrap();
                    close(pose.local_position[i], v, 1e-9);
                    if let Some(v) = doc[which][target]["localScale"][key].as_f64() {
                        close(pose.local_scale[i], v, 1e-9);
                    }
                }
            }
        }
    }
}

#[test]
fn runtime_sensors_are_not_toggled_by_motion_and_invalid_clip_is_atomic() {
    let (mut world, clips) = start();
    let closed = world.source("level3:4335").unwrap().0.fields.enabled;
    let opened = world.source("level3:4230").unwrap().0.fields.enabled;
    let bounds = world.world_bounds("level3:4219");
    assert!(world
        .apply_hangar_door_clip(&clips, "ShipDoorOpen", f64::NAN)
        .is_err());
    assert!(world
        .apply_hangar_door_clip(&clips, "InventedClip", 0.0)
        .is_err());
    assert_eq!(world.world_bounds("level3:4219"), bounds);
    let (_, end) = clips.clip_range("ShipDoorOpenInOrbit").unwrap();
    world
        .apply_hangar_door_clip(&clips, "ShipDoorOpenInOrbit", end)
        .unwrap();
    assert_eq!(
        world.source("level3:4335").unwrap().0.fields.enabled,
        closed
    );
    assert_eq!(
        world.source("level3:4230").unwrap().0.fields.enabled,
        opened
    );
    assert!(closed && !opened);
}
