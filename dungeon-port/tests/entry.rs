use lre_original_dungeon::{
    entry::{Factory, MainPathPlan},
    Experimentation,
};
use serde::Deserialize;
use std::{
    io::{BufRead, BufReader},
    path::Path,
};
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Row {
    map_seed: i32,
    #[serde(flatten)]
    plan: MainPathPlan,
}
#[test]
fn matches_original_main_slots_and_first_doorway_candidates() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let src = root.join("../assets/original-factory-dungen.json");
    let spawns = root.join("../assets/original-spawn-serialized.json");
    let original = Experimentation::load(&src, &spawns).unwrap();
    let factory = Factory::load(&src).unwrap();
    let vector =
        std::fs::File::open(root.join("private/oracle/entry.jsonl")).expect("run verify-entry.ps1");
    let mut n = 0;
    let mut slots = 0;
    for v in BufReader::new(vector).lines() {
        let want: Row = serde_json::from_str(&v.unwrap()).unwrap();
        let base = original.first_floor(want.map_seed, true);
        let ours = factory
            .first_main_path(&base)
            .expect("genuine first-only source path");
        assert_eq!(
            ours, want.plan,
            "full source main-path and entry pair for {}",
            want.map_seed
        );
        assert_eq!(ours.entry_pair.prefab, "sharedassets3.assets:8270");
        assert_eq!(
            ours.entry_pair.doorway_component,
            "sharedassets3.assets:35480"
        );
        assert_eq!(ours.entry_pair.socket, "sharedassets3.assets:34463");
        n += 1;
        slots += ours.slots.len();
    }
    assert_eq!(n, 16_186);
    assert!(slots > 250_000);
    let rare = original.first_floor(-3869, true);
    assert!(factory.first_main_path(&rare).is_err());
    println!("{n} original Factory plans and first-doorway pairs; {slots} original main-path slot records; zero mismatches.");
}
