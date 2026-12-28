use lre_original_dungeon::Experimentation;
use serde::Deserialize;
use std::{
    collections::BTreeMap,
    io::{BufRead, BufReader},
    path::{Path, PathBuf},
};
fn root(s: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join(s)
}
fn load() -> Experimentation {
    Experimentation::load(
        &root("../assets/original-factory-dungen.json"),
        &root("../assets/original-spawn-serialized.json"),
    )
    .expect("genuine room flow records")
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Row {
    map_seed: i32,
    culler: bool,
    weighted_row: usize,
    dungeon_type: i32,
    flow_ref: String,
    length_multiplier: f32,
    dungeon_seed: i32,
    should_randomize_seed: bool,
    restrict_to_bounds: bool,
    placement_bounds_size: Option<[f32; 3]>,
    adjacent_culling_depth: Option<i32>,
    ambience_ref: Option<String>,
}
#[test]
fn original_input_and_reseeding_are_not_prefab_defaults_or_static_floor_layout() {
    let a = load();
    let sources = a.source_ids();
    assert_eq!(sources["scene"], "Level1Experimentation");
    assert_eq!(sources["roundManager"], "level3:6947");
    assert_eq!(sources["runtimeDungeon"], "level4:4993");
    assert_eq!(
        sources["orderedWeights"],
        serde_json::json!([[0, 300], [1, 1], [4, 3]])
    );
    let first = a.first_floor(42, true);
    let same = a.first_floor(42, true);
    let other = a.first_floor(67, true);
    assert_eq!(first, same);
    assert!(!first.should_randomize_seed);
    assert_ne!(first.dungeon_seed, 42);
    assert_ne!(first.dungeon_seed, 255);
    assert_ne!(first.dungeon_seed, other.dungeon_seed);
    assert!(first.extracted_flow_prefabs_available);
    assert_eq!(first.length_multiplier, 1.5);
    assert_eq!(
        first.ambience_ref.as_deref(),
        Some("sharedassets3.assets:34531")
    );
    assert_eq!(a.first_floor(42, false).adjacent_culling_depth, None);
}
#[test]
fn differential_source_generate_new_floor_with_original_mono_seed_stream() {
    let a = load();
    let file = root("private/oracle/vectors.jsonl");
    let mut coverage = BTreeMap::new();
    let mut first = BTreeMap::new();
    let mut n = 0;
    for line in BufReader::new(
        std::fs::File::open(file).expect("run verify.ps1 for the original reference"),
    )
    .lines()
    {
        let v: Row = serde_json::from_str(&line.unwrap()).unwrap();
        let p = a.first_floor(v.map_seed, v.culler);
        assert_eq!(p.weighted_row, v.weighted_row, "weight row: {}", v.map_seed);
        assert_eq!(p.dungeon_type, v.dungeon_type, "round type: {}", v.map_seed);
        assert_eq!(p.flow_ref, v.flow_ref, "genuine flow PPtr: {}", v.map_seed);
        assert_eq!(
            p.length_multiplier.to_bits(),
            v.length_multiplier.to_bits(),
            "length multiplier: {}",
            v.map_seed
        );
        assert_eq!(
            p.dungeon_seed, v.dungeon_seed,
            "actual second RNG value: {}",
            v.map_seed
        );
        assert_eq!(
            p.should_randomize_seed, v.should_randomize_seed,
            "seed flag: {}",
            v.map_seed
        );
        assert_eq!(
            p.restrict_to_bounds, v.restrict_to_bounds,
            "restrict: {}",
            v.map_seed
        );
        assert_eq!(
            p.placement_bounds_size, v.placement_bounds_size,
            "bounds size: {}",
            v.map_seed
        );
        assert_eq!(
            p.adjacent_culling_depth, v.adjacent_culling_depth,
            "culling: {}",
            v.map_seed
        );
        assert_eq!(
            p.ambience_ref, v.ambience_ref,
            "original ambience: {}",
            v.map_seed
        );
        if p.dungeon_type == 4 {
            assert_eq!(p.placement_bounds_size, Some([112., 140., 112.]));
            assert_eq!(
                p.ambience_ref.as_deref(),
                Some("sharedassets3.assets:34532")
            );
            assert!(!p.extracted_flow_prefabs_available);
        }
        if p.dungeon_type == 1 {
            assert_eq!(p.length_multiplier, 1.0);
            assert!(!p.extracted_flow_prefabs_available);
        }
        *coverage.entry(p.dungeon_type).or_insert(0) += 1;
        first.entry(p.dungeon_type).or_insert(p.map_seed);
        n += 1;
    }
    assert_eq!(n, 16_392);
    assert_eq!(coverage.keys().copied().collect::<Vec<_>>(), [0, 1, 4]);
    assert!(coverage[&1] > 20 && coverage[&4] > 60);
    println!("{n} exact original setups; 0 mismatches; cases by type {coverage:?}; first checked seed by type {first:?}");
}
