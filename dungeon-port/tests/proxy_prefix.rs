use lre_original_dungeon::{entry::Factory, Experimentation};
use serde_json::Value;
use std::{
    collections::BTreeSet,
    io::{BufRead, BufReader},
    path::Path,
};
fn vec(v: &Value) -> Vec<f32> {
    v.as_array()
        .unwrap()
        .iter()
        .map(|x| x.as_f64().unwrap() as f32)
        .collect()
}
fn list<'a>(v: &'a Value, k: &str) -> &'a [Value] {
    v[k].as_array().unwrap()
}
fn eq_labels(a: &Value, b: &Value, keys: &[&str], seed: i32) {
    for k in keys {
        assert_eq!(a[k], b[k], "{k} seed {seed}");
    }
}
fn float(a: &Value, k: &str) -> f32 {
    a[k].as_f64().unwrap() as f32
}
fn mean_delta(a: &Value, b: &Value, max: &mut f32, seed: i32, key: &str) {
    let a = vec(a);
    let b = vec(b);
    assert_eq!(a.len(), b.len());
    for (x, y) in a.into_iter().zip(b) {
        let e = (x - y).abs();
        *max = max.max(e);
        assert!(
            e < 0.0002,
            "{key} source position/bounds differed by {e}, seed {seed}; {x}≠{y}"
        );
    }
}
fn bounds(a: &Value, b: &Value, error: &mut f32, seed: i32) {
    for k in ["center", "extents"] {
        mean_delta(&a[k], &b[k], error, seed, k);
    }
}
fn transform(a: &Value, b: &Value, error: &mut f32, seed: i32) {
    mean_delta(
        &a["positionLocalToRoot"],
        &b["positionLocalToRoot"],
        error,
        seed,
        "relative position",
    );
    let qa = vec(&a["rotationLocalToRoot"]);
    let qb = vec(&b["rotationLocalToRoot"]);
    let sign = if qa.iter().zip(&qb).map(|(x, y)| x * y).sum::<f32>() < 0. {
        -1.
    } else {
        1.
    };
    for (x, y) in qa.into_iter().zip(qb) {
        let e = (x - y * sign).abs();
        *error = error.max(e);
        assert!(
            e < 0.0002,
            "original quaternion differs by {e}, seed {seed}"
        );
    }
    bounds(&a["proxyBounds"], &b["proxyBounds"], error, seed);
}
fn pairs(a: &Value, b: &Value, seed: i32) {
    eq_labels(
        a,
        b,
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
    assert_eq!(
        float(a, "doorwayWeight").to_bits(),
        float(b, "doorwayWeight").to_bits(),
        "exact original doorway draw seed {seed}"
    );
    assert_eq!(
        float(a, "tileWeight"),
        float(b, "tileWeight"),
        "source rank seed {seed}"
    );
}
#[test]
fn original_factory_nonhardcoded_proxy_placement_matches_native_methods() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let file = root.join("../assets/original-factory-dungen.json");
    let factory = Factory::load(&file).unwrap();
    let setup = Experimentation::load(
        &file,
        &root.join("../assets/original-spawn-serialized.json"),
    )
    .unwrap();
    let rows = std::fs::File::open(root.join("private/oracle/prefix.jsonl"))
        .expect("run verify-proxy-prefix.ps1 first");
    let mut cases = 0;
    let mut extensions = 0;
    let mut effective = 0;
    let mut choices = 0;
    let mut bounds_checked = 0;
    let mut rejects = 0;
    let mut observed_rooms = BTreeSet::new();
    let mut maxerr = 0f32;
    for raw in BufReader::new(rows).lines() {
        let src: Value = serde_json::from_str(&raw.unwrap()).unwrap();
        let seed = src["mapSeed"].as_i64().unwrap() as i32;
        let p = factory
            .first_main_path(&setup.first_floor(seed, true))
            .unwrap();
        let got = factory
            .plan_proxy_prefix(&p, 8)
            .unwrap_or_else(|e| panic!("seed {seed}: {e}"));
        let got = serde_json::to_value(got).unwrap();
        eq_labels(&got, &src, &["dungeonSeed", "stopReason"], seed);
        let a = list(&got, "placements");
        let b = list(&src, "placements");
        assert_eq!(a.len(), b.len(), "placed count seed {seed}");
        for (x, y) in a.iter().zip(b) {
            eq_labels(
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
            transform(x, y, &mut maxerr, seed);
            mean_delta(
                &x["worldSocketPointLocalToRoot"],
                &y["worldSocketPointLocalToRoot"],
                &mut maxerr,
                seed,
                "mounted socket",
            );
            if x["slot"].as_u64().unwrap() > 1 {
                observed_rooms.insert(x["prefab"].as_str().unwrap().to_owned());
                effective += 1;
            }
        }
        let a = list(&got, "extensions");
        let b = list(&src, "extensions");
        assert_eq!(a.len(), b.len());
        for (x, y) in a.iter().zip(b) {
            eq_labels(
                x,
                y,
                &["slot", "weightRows", "consumedDraws", "accepted"],
                seed,
            );
            assert_eq!(float(x, "depth").to_bits(), float(y, "depth").to_bits());
            let aq = list(x, "queued");
            let bq = list(y, "queued");
            assert_eq!(aq.len(), bq.len(), "generated candidate count seed {seed}");
            for (p, q) in aq.iter().zip(bq) {
                pairs(p, q, seed);
                choices += 1;
            }
            let aa = list(x, "attempts");
            let ba = list(y, "attempts");
            assert_eq!(
                aa.len(),
                ba.len(),
                "native accepted queue depth seed {seed}"
            );
            for (p, q) in aa.iter().zip(ba) {
                pairs(&p["pair"], &q["pair"], seed);
                transform(p, q, &mut maxerr, seed);
                let rejected = !p["collisionWithSlot"].is_null();
                assert_eq!(
                    rejected,
                    q["collided"].as_bool().unwrap(),
                    "native bounds decision seed {seed}"
                );
                rejects += usize::from(rejected);
                bounds_checked += 1;
            }
            extensions += 1;
        }
        cases += 1;
    }
    assert!(
        cases > 175
            && extensions > 700
            && effective > 500
            && choices > 20_000
            && bounds_checked > 500
            && rejects > 0
            && observed_rooms.len() >= 10
    );
    println!("{cases} original map seeds, {extensions} appended slots, {effective} successfully accepted proxy rooms across {} real prefabs; {choices} exact ordered pairs; {bounds_checked} native bounds outcomes ({rejects} rejected); maximum numerical adapter difference {maxerr:.9}.",observed_rooms.len());
}
