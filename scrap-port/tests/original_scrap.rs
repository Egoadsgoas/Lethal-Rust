use lre_original_scrap_port::{
    plan_only, run, stock_nav_query, Context, Marker, NativeNavResult, Source,
};
use lre_original_spawn::{SeededRandom, SpawnRandom};
use serde::Deserialize;
use serde_json::Value;
use std::path::Path;
fn load() -> Source {
    Source::load(&Path::new(env!("CARGO_MANIFEST_DIR")).join("original-scrap-sources.json"))
        .unwrap()
}
#[derive(Deserialize)]
struct Oracle {
    level_id: String,
    seed: i32,
    prior: usize,
    dungeon: i32,
    challenge: bool,
    boost: i32,
    amount: f32,
    value: f32,
    markers: Vec<Marker>,
    synthetic_hit: bool,
    expected: Value,
    next_sample_bits: u64,
}
fn context(src: &Source) -> Context {
    Context {
        dungeon_type: 0,
        challenge: false,
        increased_scrap_spawn_rate_index: None,
        bound_amount_multiplier: src.multiplier.scrap_amount,
        bound_value_multiplier: src.multiplier.scrap_value,
    }
}
#[test]
#[ignore = "uses source-pinned C# differential fixture"]
fn compare_original_scrap_oracle() {
    let src = load();
    let vf = Path::new(env!("CARGO_MANIFEST_DIR")).join("target/source-scrap-fixtures.json");
    let vectors: Vec<Oracle> = serde_json::from_slice(&std::fs::read(vf).unwrap()).unwrap();
    assert_eq!(vectors.len(), 1536);
    let mut max_position_delta = 0.0_f32;
    let mut spawned_rows = 0;
    let mut exercised = [0usize; 5];
    for (i, c) in vectors.into_iter().enumerate() {
        let l = src.levels.iter().find(|r| r.id == c.level_id).unwrap();
        let k = Context {
            dungeon_type: c.dungeon,
            challenge: c.challenge,
            increased_scrap_spawn_rate_index: usize::try_from(c.boost).ok(),
            bound_amount_multiplier: c.amount,
            bound_value_multiplier: c.value,
        };
        let mut r = SeededRandom::new(c.seed.wrapping_add(5));
        for _ in 0..c.prior {
            r.next_double();
        }
        let out = run(&mut r, l, &src.items, k, &c.markers, |_, q| {
            if c.synthetic_hit {
                let mut p = q.query_position;
                p[1] += 0.125;
                NativeNavResult::ObservedHit(p)
            } else {
                NativeNavResult::ObservedMiss
            }
        })
        .unwrap_or_else(|e| panic!("case {i}: {e}"));
        for result in &out.spawned {
            let item=src.bind_drop(&l.id,result).expect("reference spawn must bind its true prefab-root GrabbableObject");
            assert_eq!(item.config_ref,result.item);
            assert_eq!(item.prefab,result.prefab);
            assert_eq!(item.initial_fall_time.to_bits(),0);
            assert!(item.initial_world_euler_deg.into_iter().all(f32::is_finite));
        }
        let mut got = serde_json::to_value(out).unwrap();
        let mut expected = c.expected;
        let a = got["spawned"].as_array_mut().unwrap();
        let b = expected["spawned"].as_array_mut().unwrap();
        assert_eq!(a.len(), b.len(), "case {i} spawn count");
        spawned_rows += a.len();
        for (u, v) in a.iter_mut().zip(b.iter_mut()) {
            let x = u.as_object_mut().unwrap().remove("world").unwrap();
            let y = v.as_object_mut().unwrap().remove("world").unwrap();
            let delta = position_delta(&x, &y)
                .unwrap_or_else(|| panic!("case {i} invalid xyz coordinates {x} {y}"));
            assert!(delta <= 2e-6, "case {i} positions {x} {y}");
            max_position_delta = max_position_delta.max(delta);
        }
        let float_got = got
            .as_object_mut()
            .unwrap()
            .remove("source_sync_delay_seconds")
            .unwrap();
        let float_ref = expected
            .as_object_mut()
            .unwrap()
            .remove("source_sync_delay_seconds")
            .unwrap();
        assert_eq!(float_got.as_f64().unwrap(), float_ref.as_f64().unwrap());
        assert_eq!(got, expected, "case {i} ordered source flow");
        assert_eq!(
            r.next_double().to_bits(),
            c.next_sample_bits,
            "case {i} source RNG cursor"
        );
        exercised[0] += (got["list_reset_retries"].as_u64().unwrap() > 0) as usize;
        exercised[1] += (got["missing_markers"].as_u64().unwrap() > 0) as usize;
        exercised[2] += (got["nav_queries"].as_u64().unwrap() > 0) as usize;
        exercised[3] += (got["value_correction"] == "DiscountHighTotal") as usize;
        exercised[4] += (got["value_correction"] == "RaiseLowTotal") as usize;
    }
    assert!(exercised.into_iter().all(|n| n > 3));
    println!("1536 source-pinned scrap flows, {spawned_rows} ordered placement records, {max_position_delta:.8}m max float delta; retry/skip/nav/high/low coverage {exercised:?}; every next RNG sample exact.");
}
#[test]
fn actual_source_round_desk_and_missing_nav_fail_closed() {
    let src = load();
    let l = src
        .levels
        .iter()
        .find(|r| r.id == "sharedassets3.assets:34528")
        .unwrap();
    let c = src
        .levels
        .iter()
        .find(|r| r.id == "sharedassets3.assets:34522")
        .unwrap();
    assert_eq!((l.min_scrap, l.max_scrap, l.roster.len()), (8, 12, 23));
    assert!(!c.scrap_enabled && c.roster.is_empty());
    assert_eq!(src.multiplier.source_id, "level3:6947");
    assert_eq!(src.multiplier.scrap_value, 0.4);
    assert_eq!(src.company_desk["desk_component"], "level7:3320");
    assert_eq!(src.company_desk["trigger_collider"], "level7:3052");
    assert_eq!(
        src.company_desk["trigger_events"][0]["method"],
        "PlaceItemOnCounter"
    );
    assert_eq!(src.company_desk["container"], "level7:3394");
    let key = src.items.iter().find(|i| i.id == "sharedassets1.assets:17513").unwrap();
    assert_eq!(key.id, "sharedassets1.assets:17513");
    assert!(!key.is_scrap);
    let actual = &src
        .experiment_prefix
        .enabled_authored_markers_in_fixture_order;
    assert_eq!(actual.len(), 1);
    assert_eq!(actual[0].id, "sharedassets3.assets:35570");
    assert_eq!(
        actual[0].group.as_deref(),
        Some("sharedassets1.assets:17576")
    );
    assert!(!actual[0].copy_position);
    let mut k = SeededRandom::new(47);
    assert!(plan_only(&mut k, c, &src.items, context(&src)).is_err());
    let mut expected = k.clone();
    let e = run(&mut k, l, &src.items, context(&src), actual, |_, _| {
        NativeNavResult::NotObserved
    })
    .unwrap_err();
    assert!(e.starts_with("native NavMesh outcome not observed"));
    assert_eq!(
        k.next_double().to_bits(),
        expected.next_double().to_bits(),
        "no partial consumption on unresolved native NavMesh"
    );
}
#[test]
fn native_nav_consumes_unused_y() {
    let mut r = SeededRandom::new(67);
    let c = [-12.4, -221.68, 75.01];
    let radius = 15.0;
    let q = stock_nav_query(&mut r, c, radius).unwrap();
    let mut a = SeededRandom::new(67);
    let mut roll = || (a.next_double() as f32 - 0.5) * radius;
    let x = roll();
    let _ = roll();
    let z = roll();
    assert_eq!(q.query_position, [c[0] + x, c[1], c[2] + z]);
    assert_eq!(q.area_mask, -8193);
    assert_eq!(r.next_double(), a.next_double());
}

fn position_delta(x: &Value, y: &Value) -> Option<f32> {
    let parse = |v: &Value| serde_json::from_value::<[f32; 3]>(v.clone()).ok();
    parse(x)?.into_iter().zip(parse(y)?).try_fold(0.0_f32, |max, (a, b)| {
        let d = (a - b).abs();
        d.is_finite().then_some(max.max(d))
    })
}

#[test]
fn positions_require_three_finite_coordinates_on_both_sides() {
    use serde_json::json;
    let valid = json!([1, 2, 3]);
    assert_eq!(position_delta(&valid, &valid), Some(0.0));
    for bad in [json!([]), json!([1,2]), json!([1,2,3,4]), json!([1,2,null]), json!([1,2,1e100])] {
        assert_eq!(position_delta(&valid, &bad), None);
        assert_eq!(position_delta(&bad, &valid), None);
    }
}
