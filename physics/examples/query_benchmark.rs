use lre_original_physics::*;
use serde::Deserialize;
use std::{hint::black_box, path::Path, time::Instant};

#[derive(Deserialize)]
struct Trace {
    frames: Vec<Frame>,
}
#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Frame {
    center: Vec3,
    eye: Vec3,
    look: Vec3,
    world_input: Vec3,
}

const HASH_OFFSET: u64 = 14695981039346656037;
fn fold(acc: u64, x: u64) -> u64 {
    (acc ^ x).wrapping_mul(1099511628211)
}
fn coord(acc: u64, xyz: Vec3) -> u64 {
    xyz.into_iter()
        .fold(acc, |a, b| fold(a, b.to_bits() as u64))
}
fn id_tag(s: &str) -> u64 {
    // All imported IDs use "level3:NNNN"; record all bytes for a stable audit digest.
    s.bytes().fold(HASH_OFFSET, |a, b| fold(a, b as u64))
}
fn point(h: Option<PointHit<'_>>) -> u64 {
    h.map_or(0, |h| {
        coord(
            coord(
                fold(id_tag(&h.source.collider_id), h.distance_m.to_bits() as u64),
                h.world_point,
            ),
            h.world_normal,
        )
    })
}
fn sweep(h: Option<SweepHit<'_>>) -> u64 {
    h.map_or(0, |h| {
        coord(
            coord(
                fold(
                    fold(id_tag(&h.source.collider_id), h.distance_m.to_bits() as u64),
                    h.initial_penetration as u64,
                ),
                h.collider_witness_world,
            ),
            h.collider_normal_world,
        )
    })
}
fn sub(a: Vec3, b: Vec3) -> Vec3 {
    std::array::from_fn(|i| a[i] - b[i])
}
fn bench<F: Fn(Frame) -> u64>(name: &str, count: usize, frames: &[Frame], loops: usize, f: F) {
    // Warming every operation first ensures the steady-state trace does not include loader/allocator startup.
    let warm = frames
        .iter()
        .copied()
        .fold(HASH_OFFSET, |h, p| fold(h, f(p)));
    black_box(warm);
    let began = Instant::now();
    let mut digest = HASH_OFFSET;
    for _ in 0..loops {
        for &frame in frames {
            digest = fold(digest, black_box(f(black_box(frame))));
        }
    }
    let elapsed = began.elapsed();
    let totals = loops * frames.len() * count;
    println!(
        "{name},{totals},{:.3},{digest:016x}",
        elapsed.as_secs_f64() * 1e9 / totals as f64
    );
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../assets/ship-collision-fixture/manifest.json");
    let rpath =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../ship-walk/private-output/walk-report.json");
    let trace: Trace = serde_json::from_slice(&std::fs::read(rpath)?)?;
    assert!(!trace.frames.is_empty());
    let loops: usize = std::env::args()
        .nth(1)
        .map(|s| s.parse().unwrap())
        .unwrap_or(100);
    assert!((1..=10_000).contains(&loops));
    let world = ShipCollision::load(path)?;
    let cap = world.original_player_capsule("level3:4687")?.dimensions;
    let solid = world.filter_for_unity_layer(3, TriggerPolicy::Exclude)?;
    let all_triggers = CollisionFilter {
        triggers: TriggerPolicy::Only,
        ..Default::default()
    };
    let use_terminal = CollisionFilter {
        only_source: Some("level3:4232"),
        ..Default::default()
    };
    let frames = &trace.frames;
    println!("case,queries,nanoseconds_per_query,digest");
    bench("view_ray", 1, frames, loops, |f| {
        point(
            world
                .raycast(f.eye, sub(f.look, f.eye), 8.0, solid)
                .unwrap(),
        )
    });
    bench("targeted_terminal_ray", 1, frames, loops, |f| {
        point(
            world
                .raycast(f.eye, sub([7.03, 1.8, -15.72], f.eye), 4.0, use_terminal)
                .unwrap(),
        )
    });
    bench("walk_capsule", 3, frames, loops, |f| {
        let v = if f.world_input == [0.0; 3] {
            [1.0, 0.0, 0.0]
        } else {
            f.world_input
        };
        let h = sweep(world.sweep_capsule(f.center, cap, v, 0.077, solid).unwrap());
        let d = sweep(
            world
                .sweep_capsule(f.center, cap, [0.0, -1.0, 0.0], 0.117, solid)
                .unwrap(),
        );
        let floor = sweep(
            world
                .sweep_capsule(f.center, cap, [0.0, -1.0, 0.0], 0.008, solid)
                .unwrap(),
        );
        fold(fold(h, d), floor)
    });
    bench("capsule_overlap", 2, frames, loops, |f| {
        let solid = world.overlaps_capsule(f.center, cap, solid).unwrap();
        let trig = world.overlaps_capsule(f.center, cap, all_triggers).unwrap();
        let d = solid
            .iter()
            .fold(HASH_OFFSET, |a, h| fold(a, id_tag(&h.collider_id)));
        trig.iter().fold(fold(d, trig.len() as u64), |a, h| {
            fold(a, id_tag(&h.collider_id))
        })
    });
    Ok(())
}
