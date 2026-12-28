use lre_original_dungeon::{entry::Factory, Experimentation};
use serde_json::Value;
use std::{
    collections::BTreeSet,
    io::{BufRead, BufReader},
    path::Path,
};

fn items<'a>(v: &'a Value, k: &str) -> &'a [Value] {
    v[k].as_array().unwrap()
}
fn eq(g: &Value, s: &Value, keys: &[&str], seed: i32) {
    for k in keys {
        assert_eq!(g[k], s[k], "seed {seed}: {k}");
    }
}
fn f(v: &Value) -> f32 {
    v.as_f64().unwrap() as f32
}
fn near(g: &Value, s: &Value, quat: bool, delta: &mut f32, seed: i32) {
    let a = g.as_array().unwrap();
    let b = s.as_array().unwrap();
    assert_eq!(a.len(), b.len());
    let sign = if quat && a.iter().zip(b).map(|(x, y)| f(x) * f(y)).sum::<f32>() < 0. {
        -1.
    } else {
        1.
    };
    for (x, y) in a.iter().zip(b) {
        let e = (f(x) - f(y) * sign).abs();
        *delta = delta.max(e);
        assert!(e < 0.0002, "seed {seed}: numerical placement {e}");
    }
}
fn physical(g: &Value, s: &Value, delta: &mut f32, seed: i32) {
    near(
        &g["positionLocalToRoot"],
        &s["positionLocalToRoot"],
        false,
        delta,
        seed,
    );
    near(
        &g["rotationLocalToRoot"],
        &s["rotationLocalToRoot"],
        true,
        delta,
        seed,
    );
    for k in ["center", "extents"] {
        near(
            &g["proxyBounds"][k],
            &s["proxyBounds"][k],
            false,
            delta,
            seed,
        );
    }
}
fn pair(g: &Value, s: &Value, seed: i32) {
    eq(
        g,
        s,
        &[
            "prefab",
            "tileSet",
            "weightRow",
            "sourceSocket",
            "previousDoor",
            "nextDoor",
        ],
        seed,
    );
    for k in ["tileWeight", "doorwayWeight"] {
        assert_eq!(f(&g[k]).to_bits(), f(&s[k]).to_bits(), "{seed}: exact {k}");
    }
}
#[test]
fn original_factory_local_branch_budget_and_first_proxy_are_source_matched() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let asset = root.join("../assets/original-factory-dungen.json");
    let e = Experimentation::load(
        &asset,
        &root.join("../assets/original-spawn-serialized.json"),
    )
    .unwrap();
    let fct = Factory::load(&asset).unwrap();
    let rows = BufReader::new(
        std::fs::File::open(root.join("private/oracle/branch.jsonl"))
            .expect("run verify-branches.ps1"),
    );
    let (
        mut n,
        mut accepted,
        mut budgets,
        mut node_zero,
        mut pairs,
        mut bounds,
        mut rejects,
        mut free_cap,
        mut max_err,
    ) = (0, 0, 0, 0, 0, 0, 0, 0, 0f32);
    let mut archetypes = BTreeSet::new();
    let mut ranges = BTreeSet::new();
    for x in rows.lines() {
        let src: Value = serde_json::from_str(&x.unwrap()).unwrap();
        let seed = src["mapSeed"].as_i64().unwrap() as i32;
        let p = fct.first_main_path(&e.first_floor(seed, true)).unwrap();
        let got = fct
            .first_branch_proxy(&p)
            .unwrap_or_else(|e| panic!("{seed}: {e}"));
        let g = serde_json::to_value(got).unwrap();
        eq(
            &g,
            &src,
            &[
                "dungeonSeed",
                "mainDraws",
                "assignmentDraws",
                "consumedDraws",
                "nextDrawBits",
            ],
            seed,
        );
        let a = items(&g, "mainPathBudgets");
        let b = items(&src, "mainPathBudgets");
        assert_eq!(
            a, b,
            "{seed}: exact original Local assignment and authored identities"
        );
        for x in a {
            if let Some(id) = x["archetype"].as_str() {
                archetypes.insert(id.to_owned());
                let roll = x["rolledBranchCount"].as_u64().unwrap() as usize;
                assert!((11..=15).contains(&roll));
                assert_eq!(x["branchCount"], roll.min(items(x, "unusedDoors").len()));
                free_cap += usize::from(roll > items(x, "unusedDoors").len());
            } else {
                assert!(x["rolledBranchCount"].is_null());
                assert_eq!(x["branchCount"], 0);
                assert!(x["mainSlot"] == 0 || x["mainSlot"] == p.slots.len() - 1);
                node_zero += 1;
            }
            budgets += 1;
        }
        let x = &g["firstBranch"];
        let y = &src["firstBranch"];
        eq(
            x,
            y,
            &[
                "branchId",
                "mainSlot",
                "originalArchetype",
                "authoredDepthRange",
                "plannedDepth",
                "depthDraw",
                "branchDepth",
                "tilesets",
            ],
            seed,
        );
        assert_eq!(
            f(&x["normalizedDepth"]).to_bits(),
            f(&y["normalizedDepth"]).to_bits()
        );
        assert_eq!(x["branchId"], 0);
        assert_eq!(x["branchDepth"], 0);
        ranges.insert(x["plannedDepth"].as_i64().unwrap());
        let gx = &x["proposed"];
        let sy = &y["proposed"];
        eq(
            gx,
            sy,
            &["slot", "weightRows", "consumedDraws", "accepted"],
            seed,
        );
        assert_eq!(f(&gx["depth"]).to_bits(), f(&sy["depth"]).to_bits());
        let a = items(gx, "queued");
        let b = items(sy, "queued");
        assert_eq!(a.len(), b.len(), "{seed}: actual first branch queue");
        for (u, v) in a.iter().zip(b) {
            pair(u, v, seed);
            pairs += 1;
        }
        let a = items(gx, "attempts");
        let b = items(sy, "attempts");
        assert_eq!(a.len(), b.len(), "{seed}: actual first branch consumption");
        for (u, v) in a.iter().zip(b) {
            pair(&u["pair"], &v["pair"], seed);
            physical(u, v, &mut max_err, seed);
            let block = !u["collisionWithSlot"].is_null();
            assert_eq!(
                block,
                v["collided"].as_bool().unwrap(),
                "{seed}: independent branch AABB gate"
            );
            rejects += usize::from(block);
            bounds += 1;
        }
        let a = &x["accepted"];
        let b = &y["accepted"];
        assert_eq!(a.is_null(), b.is_null());
        if !a.is_null() {
            eq(
                a,
                b,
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
            physical(a, b, &mut max_err, seed);
            near(
                &a["worldSocketPointLocalToRoot"],
                &b["worldSocketPointLocalToRoot"],
                false,
                &mut max_err,
                seed,
            );
            accepted += 1;
        }
        n += 1;
    }
    assert!(
        n >= 15 && accepted > 7 && budgets >= 240 && free_cap > 150 && bounds > 10 && pairs > 200
    );
    assert_eq!(node_zero, 2 * n);
    assert_eq!(archetypes.len(), 2);
    assert_eq!(ranges, [2, 3, 4].into_iter().collect());
    println!("{n} genuine source seeds; {budgets} original budget rows ({node_zero} Start/Goal zero without RNG; {free_cap} doorway clamps); {pairs} exact ranked source pairs, {bounds} bounds outcomes ({rejects} collisions), {accepted} actual first-branch proxy admissions; bitwise following RNG across all; max transform delta {max_err:.9}.");
}
