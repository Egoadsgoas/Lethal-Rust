use lre_original_physics::*;
use std::path::Path;
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../assets/ship-collision-fixture/manifest.json");
    let world = ShipCollision::load(path)?;
    println!("stats={:?}", world.stats());
    let player = world.original_player_capsule("level3:4684")?;
    println!("player={player:?}");
    let filter = world.filter_for_unity_layer(player.layer, TriggerPolicy::Exclude)?;
    println!("layer={:#X}", filter.layer_mask);
    for id in [
        "level3:4197",
        "level3:4195",
        "level3:4214",
        "level3:4238",
        "level3:4261",
        "level3:4285",
        "level3:4230",
        "level3:4335",
    ] {
        let (source, kind) = world.source(id).unwrap();
        println!(
            "{} {} ({kind:?}) bounds={:?} center={:?}",
            id,
            source.name,
            world.world_bounds(id),
            source.box_center()
        );
    }
    for (name, o, d, max) in [
        ("start floor", [4.08, 1.31, -12.84], [0.0, -1.0, 0.0], 3.0),
        ("mid floor", [2.7, 1.31, -14.0], [0.0, -1.0, 0.0], 3.0),
        ("central wall +Z", [1.5, 2.1, -13.6], [0.0, 0.0, 1.0], 6.0),
        ("central wall -Z", [1.5, 2.1, -13.6], [0.0, 0.0, -1.0], 6.0),
        ("left door", [-5.749, 2.2, -16.051], [1.0, 0.0, 0.0], 4.0),
        ("toward door", [1.0, 2.1, -14.0], [-1.0, 0.0, 0.0], 8.0),
        ("outside door", [-8.3, 2.0, -14.0], [1.0, 0.0, 0.0], 8.0),
    ] {
        let h = world.raycast(o, d, max, filter)?;
        println!(
            "{name}: {:?}",
            h.map(|h| (
                h.source.collider_id.as_str(),
                h.source.name.as_str(),
                h.distance_m,
                h.world_point,
                h.world_normal
            ))
        );
    }
    for (name, center, dir, max) in [
        (
            "start downward",
            [4.08, 1.541, -12.84],
            [0.0, -1.0, 0.0],
            2.0,
        ),
        ("mid downward", [2.7, 1.9, -14.0], [0.0, -1.0, 0.0], 2.0),
        ("capsule wall +Z", [1.5, 1.9, -13.6], [0.0, 0.0, 1.0], 6.0),
        (
            "capsule towards door",
            [1.0, 1.9, -14.0],
            [-1.0, 0.0, 0.0],
            8.0,
        ),
        (
            "capsule exterior door",
            [-8.3, 2.0, -14.0],
            [1.0, 0.0, 0.0],
            8.0,
        ),
    ] {
        let h = world.sweep_capsule(center, player.dimensions, dir, max, filter)?;
        println!(
            "{name}: {:?}",
            h.map(|h| (
                h.source.collider_id.as_str(),
                h.distance_m,
                h.collider_witness_world,
                h.collider_normal_world,
                h.initial_penetration
            ))
        );
    }
    for id in [
        "level3:4214",
        "level3:4238",
        "level3:4261",
        "level3:4285",
        "level3:4230",
        "level3:4335",
    ] {
        let (source, _) = world.source(id).unwrap();
        let kind = if source.fields.trigger {
            TriggerPolicy::Only
        } else {
            TriggerPolicy::Exclude
        };
        let filter = CollisionFilter {
            only_source: Some(id),
            triggers: kind,
            ..filter
        };
        let center = source.box_center().unwrap();
        let origin = [center[0] + 3.0, center[1], center[2]];
        let ray = world.raycast(origin, [-1.0, 0.0, 0.0], 6.0, filter)?;
        let capsule =
            world.sweep_capsule(origin, player.dimensions, [-1.0, 0.0, 0.0], 6.0, filter)?;
        println!(
            "specific {id}: center={center:?} ray={:?} capsule={:?}",
            ray.map(|h| (h.distance_m, h.world_point, h.world_normal)),
            capsule.map(|h| (
                h.distance_m,
                h.collider_witness_world,
                h.collider_normal_world,
                h.initial_penetration
            ))
        );
    }
    Ok(())
}
