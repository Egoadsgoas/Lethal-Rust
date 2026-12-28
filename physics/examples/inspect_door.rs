use lre_original_physics::{door::HangarDoorAnimation, *};
use std::path::Path;
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("../assets");
    let anim = HangarDoorAnimation::load(base.join("original-ship-door-curves.json"))?;
    let mut scene = ShipCollision::load(base.join("ship-collision-fixture/manifest.json"))?;
    let player = scene.original_player_capsule("level3:4687")?;
    let solids = scene.filter_for_unity_layer(3, TriggerPolicy::Exclude)?;
    let names = [
        "ShipDoorClose",
        "ShipDoorOpen",
        "ShipDoorOpenInOrbit",
        "ShipDoorPryedOpen",
    ];
    for name in names {
        let (start, end) = anim.clip_range(name).unwrap();
        for time in [start, (start + end) / 2.0, end] {
            let frame = scene.apply_hangar_door_clip(&anim, name, time)?;
            let bounds: Vec<_> = frame
                .poses
                .iter()
                .map(|p| (p.collider_id, p.world_bounds))
                .collect();
            println!("{name} {:.6}: {bounds:?}", frame.sampled_seconds);
            for z in [-14.45_f32, -14.2, -14.1, -14.0, -13.95, -13.8] {
                let c = [-4.9, 1.9, z];
                let d = [-1.0, 0.0, 0.0];
                let r = scene.raycast(c, d, 1.9, solids)?;
                let s = scene.sweep_capsule(c, player.dimensions, d, 1.9, solids)?;
                println!(
                    " {z}: ray {:?}; capsule {:?}",
                    r.map(|t| (t.source.collider_id.as_str(), t.distance_m)),
                    s.map(|t| (
                        t.source.collider_id.as_str(),
                        t.distance_m,
                        t.initial_penetration
                    ))
                );
            }
        }
    }
    Ok(())
}
