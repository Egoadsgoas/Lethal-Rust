use lre_factory_scrap_handoff::{BoundGeometry, Catalog};
use lre_original_dungeon::{
    entry::Factory,
    placement::{prop_visibility::FloorActivity, FactoryEcs},
    Experimentation,
};
use serde_json::Value as J;
use std::{collections::BTreeSet, fs, path::Path};
fn row(p: &Path) -> J {
    fs::read_to_string(p)
        .unwrap()
        .lines()
        .map(|l| serde_json::from_str::<J>(l).unwrap())
        .find(|r| r["mapSeed"] == 139)
        .unwrap()
}
#[test]
fn materialized_seed139_matches_all_postgeneration_scrap_owners() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let a = root.join("assets");
    let file = a.join("original-factory-dungen.json");
    let f = Factory::load(&file).unwrap();
    let exp = Experimentation::load(&file, &a.join("original-spawn-serialized.json")).unwrap();
    let plan = f.first_main_path(&exp.first_floor(139, true)).unwrap();
    let b = row(&root.join("dungeon-port/private/oracle/branch-pass.jsonl"));
    let e = row(&root.join("dungeon-port/private/oracle/final-pass.jsonl"));
    let (_, layout) = f.checked_final_proxies(&plan, &b, &e).unwrap();
    let w = FactoryEcs::from_verified_final_floor(&a, &f, &plan, &layout).unwrap();
    let c = Catalog::load(&root.join("scrap-port/original-scrap-sources.json")).unwrap();
    let g = BoundGeometry::bind(&c, &w).unwrap();
    let doc: J = serde_json::from_slice(
        &fs::read(a.join("private-factory-fixtures/seed139-active-prop-state.json")).unwrap(),
    )
    .unwrap();
    let mask = FloorActivity::from_source_replay(&doc, &w).unwrap();
    let active = g.generated_active(&mask).unwrap();
    let have = active
        .iter()
        .map(|x| (x.slot, x.component))
        .collect::<BTreeSet<_>>();
    let source = doc["activeScrapMarkers"]
        .as_array()
        .unwrap()
        .iter()
        .map(|x| {
            (
                x["slot"].as_u64().unwrap() as usize,
                x["marker"].as_str().unwrap(),
            )
        })
        .collect::<BTreeSet<_>>();
    assert_eq!(have, source);
    assert_eq!(active.len(), 38);
    let anchors = active
        .iter()
        .filter_map(|x| x.direct_anchor())
        .collect::<Vec<_>>();
    assert_eq!(anchors.len(), 8);
    assert!(anchors.iter().all(|p| p.iter().all(|n| n.is_finite())));
    let mut bad = doc.clone();
    bad["tileObjectStates"][0]["prefab"] = "other".into();
    assert!(FloorActivity::from_source_replay(&bad, &w).is_err());
    println!("{} physical rooms, {} authored scrap instances -> {} generated active; {} exact direct anchors (remaining {} need nav), 0 actors created; independent bound marker-set matches",w.tiles.len(),g.marker_count(),active.len(),anchors.len(),active.len()-anchors.len());
}
