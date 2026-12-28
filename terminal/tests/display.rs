use lre_original_terminal::display::{Context, DisplayGraph, Screen, Stock};
use lre_original_terminal::{Case, Catalogue};
use std::path::PathBuf;
fn actual() -> serde_json::Value {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../assets/original-gameplay-serialized.json");
    serde_json::from_slice(&std::fs::read(path).expect("extract original assets first")).unwrap()
}
#[test]
fn original_terminal_entrance_and_store_hydrate_original_graph() {
    let v = actual();
    let g = DisplayGraph::load(&v).unwrap();
    let cat = Catalogue::load(&v).unwrap();
    assert_ne!(g.entrance(false, false), g.entrance(true, false));
    assert_ne!(g.entrance(true, false), g.entrance(true, true));
    assert_eq!(
        (g.nodes.len(), g.enemy_names.len(), g.story_names.len()),
        (246, 30, 16)
    );
    assert_eq!((g.vehicles.len(), g.vehicles[0].worth), (1, 370));
    assert_eq!(g.moons.len(), g.serialized_catalogue_weather.len());
    let id = cat
        .parse(&Case {
            input: "store".into(),
            ..Default::default()
        })
        .node
        .unwrap();
    let mut s = Screen::default();
    let state = Context {
        items: Some(Stock {
            sales: vec![100; g.items.len()],
            articles: g.items.clone(),
        }),
        vehicles: Some(Stock {
            sales: vec![100; g.vehicles.len()],
            articles: g.vehicles.clone(),
        }),
        on_route: Some(0),
        warranty: Some(false),
        credits: Some(69),
        ..Default::default()
    };
    let view = s.load(&g, &state, &id).unwrap();
    assert!(!view.rolled_back);
    assert!(s.text.contains(&g.items[0].name));
    assert!(s.text.contains(&g.vehicles[0].name));
    assert_eq!(s.current.as_deref(), Some(id.as_str()));
}
#[test]
fn absent_dynamic_context_does_not_invent_store_data() {
    let v = actual();
    let g = DisplayGraph::load(&v).unwrap();
    let cat = Catalogue::load(&v).unwrap();
    let id = cat
        .parse(&Case {
            input: "store".into(),
            ..Default::default()
        })
        .node
        .unwrap();
    let screen = Screen::default()
        .load(&g, &Context::default(), &id)
        .unwrap();
    assert!(screen.withheld.contains(&"[buyableItemsList]".into()));
    assert!(screen.withheld.contains(&"[buyableVehiclesList]".into()));
}
