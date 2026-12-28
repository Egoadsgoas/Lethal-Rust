//! Independent observations from the same Experimentation collision assets as the runtime.
//! Does not advance a player, adjust physics tolerances, or prove a whole-game route.
use lre_original_physics::{CollisionFilter, ShipCollision, TriggerPolicy};
use std::path::Path;

#[test]
#[ignore = "requires local Experimentation and ship collision fixtures"]
fn surface_on_south_ladder_approach_and_bounded_bridge_profile(
) -> Result<(), Box<dyn std::error::Error>> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .ok_or("project root")?;
    let moon = ShipCollision::load_experimentation(
        root.join("assets/experimentation-world-fixture/collision-manifest.json"),
    )?;
    let ship = ShipCollision::load(root.join("assets/ship-collision-fixture/manifest.json"))?;
    let player = ship.original_player_capsule("level3:4687")?;
    let filter = |id| CollisionFilter {
        only_source: Some(id),
        triggers: TriggerPolicy::Exclude,
        ..Default::default()
    };
    let down = [0.0, -1.0, 0.0];
    let terrain = filter("level4:4325");
    for (name, p) in [
        ("reported live stop", [-68.75581, -0.81699216, -35.5084]),
        (
            "nearest independently checked sweep",
            [-68.74878, -0.8151307, -35.47882],
        ),
    ] {
        let cast = moon
            .sweep_capsule(
                [p[0], p[1] + 0.1, p[2]],
                player.dimensions,
                down,
                0.5,
                terrain,
            )?
            .ok_or("missing grounded support")?;
        let overlaps = moon.overlaps_capsule(p, player.dimensions, terrain)?;
        println!("{name}: center={p:?}, capsule clearance over terrain={:.4} mm, exact overlap count={}, normal={:?}",
            (cast.distance_m-0.1)*1000.0, overlaps.len(), cast.collider_normal_world);
        if name.starts_with("nearest") {
            assert!(overlaps.is_empty());
        }
    }
    let mut min_rise = f32::INFINITY;
    let mut max_rise = f32::NEG_INFINITY;
    let mut rays = 0usize;
    for i in 0..=1190 {
        let z = -66.0 + i as f32 * 0.1;
        let ground = moon
            .raycast([-72., 25., z], down, 60., terrain)?
            .ok_or("missing terrain")?
            .world_point[1];
        let mut top = None::<f32>;
        let pieces = ["level4:4303", "level4:4255", "level4:4266"];
        for piece in pieces {
            if let Some(hit) = moon.raycast([-75., 25., z], down, 60., filter(piece))? {
                top = Some(top.map_or(hit.world_point[1], |prev| prev.max(hit.world_point[1])));
            }
        }
        let rise = top.ok_or("bridge top absent")? - ground;
        min_rise = min_rise.min(rise);
        max_rise = max_rise.max(rise);
        for height in [0.10, 0.50, 1.28, 2.40] {
            let mut hit = false;
            for piece in pieces {
                hit |= moon
                    .raycast(
                        [-72., ground + height, z],
                        [-1., 0., 0.],
                        14.,
                        filter(piece),
                    )?
                    .is_some();
            }
            assert!(
                hit,
                "open wall cross section at z={z} y={height} above terrain"
            );
            rays += 1;
        }
    }
    assert!(min_rise > player.step_offset);
    println!("{rays} blocked approach-height rays over 1191 stations; wall top {min_rise:.3}..{max_rise:.3} m over east-side terrain. Covers the bounded search corridor only.");
    Ok(())
}

#[test]
#[ignore = "compares live-turn and reference-turn capsule queries on local collision fixtures"]
fn south_ladder_turn_13() -> Result<(), Box<dyn std::error::Error>> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .ok_or("project root")?;
    let moon = ShipCollision::load_experimentation(
        root.join("assets/experimentation-world-fixture/collision-manifest.json"),
    )?;
    let ship = ShipCollision::load(root.join("assets/ship-collision-fixture/manifest.json"))?;
    let player = ship.original_player_capsule("level3:4687")?;
    let solid = moon.filter_for_unity_layer(player.layer, TriggerPolicy::Exclude)?;
    for (case, x, y, z) in [
        (
            "live NB eye converted",
            -72.192276,
            0.26120472 - 2.3599033 + 1.28,
            -41.571877,
        ),
        ("exact witness", -72.21990967, -0.81693530, -41.58992386),
        ("east 5cm", -72.16991, -0.81693530, -41.58992386),
        ("east 15cm", -72.06991, -0.81693530, -41.58992386),
        ("west 5cm", -72.26991, -0.81693530, -41.58992386),
    ] {
        let floor = moon
            .sweep_capsule([x, y + 0.1, z], player.dimensions, [0., -1., 0.], 1., solid)?
            .ok_or("no floor")?;
        let gap = floor.distance_m - 0.10;
        let aligned = y - gap + 0.002;
        println!(
            "{case}: p={:?} resting floor {} vertical clearance={:.4} mm normal={:?}",
            [x, y, z],
            floor.source.collider_id,
            gap * 1000.,
            floor.collider_normal_world
        );
        for (cy, tag) in [(y, "actual"), (aligned, "2mm above sensed support")] {
            let c = [x, cy, z];
            let ov = moon.overlaps_capsule(c, player.dimensions, solid)?;
            let dy = moon
                .sweep_capsule(c, player.dimensions, [0., 0., -1.], 0.08, solid)?
                .map(|h| {
                    (
                        h.source.collider_id.to_string(),
                        h.distance_m,
                        h.initial_penetration,
                        h.collider_normal_world,
                    )
                });
            let lift = moon
                .sweep_capsule(
                    c,
                    player.dimensions,
                    [0., 1., 0.],
                    player.step_offset,
                    solid,
                )?
                .map(|h| {
                    (
                        h.source.collider_id.to_string(),
                        h.distance_m,
                        h.initial_penetration,
                    )
                });
            let moved = moon.overlaps_capsule([x, cy, z - 0.08], player.dimensions, solid)?;
            assert_eq!(floor.source.collider_id, "level4:4325");
            assert!(floor.collider_normal_world[1] > 0.9999);
            if case == "live NB eye converted" && tag == "actual" {
                assert!(gap < 0.0 && gap > -0.001);
                assert_eq!(ov.len(), 1);
                assert_eq!(ov[0].collider_id, "level4:4325"); // the only actual barrier
                assert!(dy
                    .as_ref()
                    .is_some_and(|(id, _, overlap, _)| id == "level4:4325" && *overlap));
            } else {
                assert!(ov.is_empty() && dy.is_none() && lift.is_none() && moved.is_empty());
            }
            println!(" {tag} y={cy:.8} overlaps_start={:?}, -Z 8cm sweep={dy:?}, stepUp={lift:?}, overlaps_end={:?}",ov.iter().map(|s|&s.collider_id).collect::<Vec<_>>(),moved.iter().map(|s|&s.collider_id).collect::<Vec<_>>());
        }
    }
    Ok(())
}
