use lre_original_physics::*;
use std::path::Path;
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("../assets");
    let world = ShipCollision::load_experimentation(
        base.join("experimentation-world-fixture/collision-manifest.json"),
    )?;
    let ship = ShipCollision::load(base.join("ship-collision-fixture/manifest.json"))?;
    let player = ship.original_player_capsule("level3:4687")?;
    let f = world.filter_for_unity_layer(player.layer, TriggerPolicy::Exclude)?;
    println!(
        "outdoor stats={:?}, capsule_count={}",
        world.stats(),
        world.capsule_count()
    );
    for id in ["level4:4325", "level4:4525", "level4:4866", "level4:4868"] {
        let (s, k) = world.source(id).unwrap();
        println!(
            "{id} {} layer={} {:?} AABB={:?} center={:?}",
            s.name,
            s.layer,
            k,
            world.world_bounds(id),
            s.box_center()
        );
    }
    for (name, pt) in [
        (
            "crew groundOutsideShipSpawnPosition level3:2427",
            [-14.608537, 1.7084385, -14.39],
        ),
        (
            "crew outsideShipSpawn level3:2310",
            [-7.670537, 0.40343857, -14.39],
        ),
        (
            "navigation anchor level4:2191",
            world.anchor("level4:2191").unwrap().position_unity,
        ),
        (
            "factory main entrance anchor level4:1842",
            world.anchor("level4:1842").unwrap().position_unity,
        ),
        (
            "fire entrance level4:1523",
            world.anchor("level4:1523").unwrap().position_unity,
        ),
        (
            "dropship landing locator level4:2439",
            world.anchor("level4:2439").unwrap().position_unity,
        ),
    ] {
        let o = [pt[0], pt[1] + 6.0, pt[2]];
        let dir = [0.0, -1.0, 0.0];
        let h = world.raycast(o, dir, 12.0, f)?;
        let t = world.raycast(
            o,
            dir,
            15.0,
            CollisionFilter {
                only_source: Some("level4:4325"),
                ..f
            },
        )?;
        let s = world.sweep_capsule(o, player.dimensions, dir, 12.0, f)?;
        println!(
            "{name}: nearest {:?}; terrain {:?}; player capsule {:?}",
            h.map(|q| (q.source.collider_id.as_str(), q.world_point, q.world_normal)),
            t.map(|q| (q.source.collider_id.as_str(), q.world_point, q.world_normal)),
            s.map(|q| (
                q.source.collider_id.as_str(),
                q.distance_m,
                q.collider_witness_world,
                q.initial_penetration
            ))
        );
    }
    let a = world.anchor("level4:1842").unwrap().position_unity;
    for off in [0.5_f32, 0.8, 1.15, 1.5, 2.0, 2.5] {
        let o = [a[0] + off, a[1] + 1.0, a[2]];
        let d = [-1.0, 0.0, 0.0];
        let h = world.raycast(o, d, 5.0, f)?;
        let s = world.sweep_capsule(o, player.dimensions, d, 5.0, f)?;
        let w = world.raycast(
            o,
            d,
            5.0,
            CollisionFilter {
                only_source: Some("level4:4525"),
                ..f
            },
        )?;
        println!(
            "Entrance +{off}: ray {:?}; capsule {:?}; typed door {:?}",
            h.map(|q| (q.source.collider_id.as_str(), q.distance_m)),
            s.map(|q| (
                q.source.collider_id.as_str(),
                q.distance_m,
                q.initial_penetration
            )),
            w.map(|q| (q.source.collider_id.as_str(), q.distance_m))
        );
    }
    let s = world.source("level4:4866").unwrap().0;
    let center = s.box_center().unwrap();
    let z = s.fields.direction.unwrap();
    let a = s.world_point([1.0, 0.0, 0.0]);
    let b = s.world_point([0.0, 0.0, 0.0]);
    let p = std::array::from_fn::<_, 3, _>(|i| a[i] - b[i]);
    let norm = (p.iter().map(|x| x * x).sum::<f32>()).sqrt();
    let r = s.fields.radius.unwrap() * norm;
    let unit = p.map(|x| x / norm);
    let origin = std::array::from_fn(|i| center[i] + unit[i] * (2.0 + r));
    let hit = world.raycast(
        origin,
        unit.map(|x| -x),
        8.0,
        CollisionFilter {
            only_source: Some("level4:4866"),
            ..f
        },
    )?;
    println!(
        "authored capsule axis={z}; transverse ray {:?}",
        hit.map(|q| (q.source.collider_id.as_str(), q.distance_m, q.world_normal))
    );
    Ok(())
}
