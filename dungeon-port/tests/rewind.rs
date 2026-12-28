use lre_original_dungeon::{entry::Factory, Experimentation};
use serde_json::Value;
use std::{
    io::{BufRead, BufReader},
    path::Path,
};

fn u(row: &Value, k: &str) -> usize {
    row[k].as_u64().unwrap() as usize
}
fn array<'a>(row: &'a Value, k: &str) -> &'a [Value] {
    row[k].as_array().unwrap()
}
fn keys(a: &Value, b: &Value, fields: &[&str], seed: i32) {
    for k in fields {
        assert_eq!(a[k], b[k], "{seed}: {k}");
    }
}
fn f32_values(row: &Value) -> Vec<f32> {
    row.as_array()
        .unwrap()
        .iter()
        .map(|x| x.as_f64().unwrap() as f32)
        .collect()
}
fn vector(a: &Value, b: &Value, is_rotation: bool, max_error: &mut f32, seed: i32) {
    let a = f32_values(a);
    let b = f32_values(b);
    assert_eq!(a.len(), b.len());
    let sign = if is_rotation && a.iter().zip(&b).map(|(x, y)| x * y).sum::<f32>() < 0. {
        -1.
    } else {
        1.
    };
    for (x, y) in a.into_iter().zip(b) {
        let d = (x - y * sign).abs();
        *max_error = (*max_error).max(d);
        assert!(
            d < 0.0002,
            "{seed}: {d} source coordinate difference {x}, {y}"
        );
    }
}
fn bounds(a: &Value, b: &Value, max_error: &mut f32, seed: i32) {
    for k in ["center", "extents"] {
        vector(&a[k], &b[k], false, max_error, seed);
    }
}
#[test]
fn factory_native_loop_unwinds_both_refs_and_bounds_without_rewinding_rng() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let file = root.join("../assets/original-factory-dungen.json");
    let f = Factory::load(&file).unwrap();
    let setup = Experimentation::load(
        &file,
        &root.join("../assets/original-spawn-serialized.json"),
    )
    .unwrap();
    let rows = BufReader::new(
        std::fs::File::open(root.join("private/oracle/rewind.jsonl"))
            .expect("run verify-rewind.ps1"),
    );
    let (mut n, mut steps, mut removals, mut continues, mut capped, mut max_error) =
        (0, 0, 0, 0, 0, 0f32);
    let (mut rewound_at_first_possible, mut source_negative_seed, mut reused_released_door) =
        (false, false, false);
    let mut unresolved_source_math = 0;
    for line in rows.lines() {
        let src: Value = serde_json::from_str(&line.unwrap()).unwrap();
        if src["kind"] == "gate" {
            continue;
        }
        assert_eq!(src["kind"], "actual");
        let seed = src["mapSeed"].as_i64().unwrap() as i32;
        let plan = f.first_main_path(&setup.first_floor(seed, true)).unwrap();
        let got = f
            .replay_proxy_main_path(&plan)
            .unwrap_or_else(|e| panic!("{seed}: {e}"));
        let got = serde_json::to_value(got).unwrap();
        keys(
            &got,
            &src,
            &["dungeonSeed", "stopReason", "consumedDraws"],
            seed,
        );
        let x = got["nextDrawBits"].as_u64().unwrap();
        let y = src["nextDrawBits"].as_u64().unwrap();
        assert_eq!(x, y, "{seed}: original continuing stream's first sample");
        let a = array(&got, "steps");
        let b = array(&src, "steps");
        assert_eq!(a.len(), b.len(), "{seed}: steps");
        for (x, y) in a.iter().zip(b) {
            if !y["boundaryTrace"].is_null() {
                // Check the open interoperability gap, not an accepted substitute.
                // The independent adapter takes the strict >0 branch at +7.6µm;
                // Rust's model lands on 0, accepts the first pair and retains the RNG.
                assert_eq!((seed, u(x, "slot"), u(y, "slot")), (-4055, 14, 14));
                keys(
                    x,
                    y,
                    &["slot", "queued", "consumedDraws", "acceptedPrefab"],
                    seed,
                );
                let r = &y["boundaryTrace"];
                assert_eq!(r["pair"], x["previousDoor"]);
                assert_eq!(r["incoming"], x["incomingDoor"]);
                assert_eq!(r["blocked"], Value::Bool(true));
                assert_eq!(x["nearBounds"]["againstSlot"], r["closest"]["againstSlot"]);
                assert_eq!(u(&x["nearBounds"], "againstSlot"), 12);
                assert_eq!(x["nearBounds"]["signedMarginMeters"].as_f64().unwrap(), 0.);
                let reference = r["closest"]["signedMarginMeters"].as_f64().unwrap();
                assert!(reference > 0. && reference < 0.00005);
                assert_ne!(x["attempts"], y["attempts"]);
                unresolved_source_math += 1;
                continue;
            }
            keys(
                x,
                y,
                &[
                    "slot",
                    "queued",
                    "attempts",
                    "failedOverlapChecks",
                    "acceptedPrefab",
                    "previousDoor",
                    "incomingDoor",
                    "consumedDraws",
                ],
                seed,
            );
            assert_eq!(
                (x["depth"].as_f64().unwrap() as f32).to_bits(),
                (y["depth"].as_f64().unwrap() as f32).to_bits()
            );
            steps += 1;
        }
        let x = array(&got, "rewinds");
        let y = array(&src, "rewinds");
        assert_eq!(x.len(), y.len(), "{seed}: rewinds");
        for (r, w) in x.iter().zip(y) {
            keys(
                r,
                w,
                &[
                    "failedSlot",
                    "adjustedJ",
                    "nextJ",
                    "removedPrefab",
                    "freedPredecessor",
                    "freedRemoved",
                    "survivingBounds",
                    "survivingConnections",
                    "consecutiveRewinds",
                    "totalRewinds",
                    "consumedDraws",
                ],
                seed,
            );
            bounds(
                &r["removedBounds"],
                &w["removedBounds"],
                &mut max_error,
                seed,
            );
            let j = u(r, "failedSlot");
            assert!(j > 5 && u(r, "nextJ") == j - 1 && u(r, "adjustedJ") == j - 2);
            let q = a
                .iter()
                .position(|failed| {
                    u(failed, "slot") == j
                        && failed["acceptedPrefab"].is_null()
                        && failed["consumedDraws"] == r["consumedDraws"]
                })
                .unwrap();
            let next = &a[q + 1];
            assert_eq!(u(next, "slot"), j - 1);
            assert!(u(next, "consumedDraws") >= u(r, "consumedDraws"));
            reused_released_door |= next["previousDoor"] == r["freedPredecessor"]["door"];
            rewound_at_first_possible |= j == 6;
            source_negative_seed |= seed < 0;
            removals += 1;
        }
        let p = array(&got, "placements");
        let q = array(&src, "placements");
        assert_eq!(p.len(), q.len(), "{seed}: final placements");
        for (x, y) in p.iter().zip(q) {
            // Different chosen socket after the separately evidenced unresolved native
            // boundary can propagate through subsequent transforms for this trace.
            if !b.iter().all(|step| step["boundaryTrace"].is_null()) && u(x, "slot") >= 14 {
                keys(
                    x,
                    y,
                    &["slot", "prefab", "tile", "tileSet", "consumedDraws"],
                    seed,
                );
                continue;
            }
            keys(
                x,
                y,
                &[
                    "slot",
                    "prefab",
                    "tile",
                    "tileSet",
                    "sourceSocket",
                    "previousDoor",
                    "incomingDoor",
                    "consumedDraws",
                ],
                seed,
            );
            vector(
                &x["positionLocalToRoot"],
                &y["positionLocalToRoot"],
                false,
                &mut max_error,
                seed,
            );
            vector(
                &x["rotationLocalToRoot"],
                &y["rotationLocalToRoot"],
                true,
                &mut max_error,
                seed,
            );
            vector(
                &x["worldSocketPointLocalToRoot"],
                &y["worldSocketPointLocalToRoot"],
                false,
                &mut max_error,
                seed,
            );
            bounds(&x["proxyBounds"], &y["proxyBounds"], &mut max_error, seed);
        }
        if p.len() == plan.slots.len() && !x.is_empty() {
            continues += 1;
        }
        if x.len() == 20 {
            assert_eq!(
                got["stopReason"],
                "InnerGenerate retry requested (not executed)"
            );
            capped += 1;
        }
        n += 1;
    }
    assert!(n >= 20 && steps > 300 && removals > 40 && continues > 5 && capped >= 2);
    assert!(rewound_at_first_possible && source_negative_seed && reused_released_door);
    assert_eq!(
        unresolved_source_math, 1,
        "native contact uncertainty is explicitly tracked"
    );
    println!("−4055 j=14: one unresolved strict-zero AABB contact; no complete Unity placement parity for this seed.");
    println!("{n} original Factory seeds; {steps} exact attempted slots; {removals} reciprocal edge/AABB removals; {continues} recovered, {capped} exact total-20 stops; RNG next draws exact; max adapter error {max_error:.9}");
}
