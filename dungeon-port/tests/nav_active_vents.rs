#![cfg(feature = "first-placement")]
use lre_original_dungeon::placement::recast_reference::RecastReference;
use serde_json::Value;
use std::{fs, path::Path};
fn point(v: &Value) -> [f32; 3] {
    serde_json::from_value(v.clone()).unwrap()
}
fn dist(a: [f32; 3], b: [f32; 3]) -> f32 {
    (0..3).map(|i| (a[i] - b[i]).powi(2)).sum::<f32>().sqrt()
}
#[test]
fn seed139_vent_anchors_on_active_room_geometry() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let path = root.join("private/nav-bake/active139-vent-reference.json");
    let m: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    let r = RecastReference::load(&path).unwrap();
    let generated: Value = serde_json::from_slice(
        &fs::read(root.join("../assets/private-factory-fixtures/seed139-active-prop-state.json"))
            .unwrap(),
    )
    .unwrap();
    let start = point(&m["witnesses"]["startBody"]);
    let mut summary = vec![];
    for vent in generated["floorNodePoses"].as_array().unwrap() {
        let k = format!(
            "vent:{}:{}",
            vent["slot"].as_u64().unwrap(),
            vent["marker"].as_str().unwrap()
        );
        let p = point(&vent["position"]);
        assert!(dist(p, point(&m["witnesses"][&k])) < 1e-4);
        let hit = r
            .nearest(p, 0.35)
            .unwrap()
            .expect("vent floor outside one agent radius");
        let backend = point(&m["backend_nearest"][&k]);
        assert!(dist(hit.point, backend) < 0.0002);
        let (cross, path) = r
            .corridor(start, p, 0.35)
            .unwrap()
            .expect("vent not connected to starting island");
        let native = m["backend_paths_from_start"][&k].as_array().unwrap();
        assert!(dist(*path.last().unwrap(), point(native.last().unwrap())) < 0.0002);
        assert!(cross.len() > 1 && native.len() > 1);
        summary.push((k, hit.distance, cross.len()));
    }
    assert_eq!(summary.len(), 5);
    assert_eq!(m["input_triangles"], 127833);
    assert_eq!(r.polygon_count(), 4594);
    println!("real source floor-node anchors: {summary:?}. Connectivity on uncarved Rust/Recast geometry, not original Unity gameplay spawn.");
}
