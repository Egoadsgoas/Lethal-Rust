use lre_original_progress_save::{assets::ItemCatalogue, restore, Defaults, Progress};
use std::path::PathBuf;
fn load(relative: &str) -> serde_json::Value {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(relative);
    serde_json::from_slice(&std::fs::read(path).expect("run extract_items.py first")).unwrap()
}
#[test]
fn empty_native_slot_restores_actual_game_defaults() {
    let f = Defaults::from_extracted(&load("../assets/original-gameplay-serialized.json"), 123, 0)
        .unwrap();
    let r = restore(&Progress::default(), &f).unwrap();
    assert_eq!(r.target, f.starting_profit);
    assert_eq!(r.days_left, f.deadline_days);
    assert_eq!(r.credits, f.starting_credits);
    assert_eq!((r.story, r.seed, r.level_idx), (vec![0], 123, 0));
}
#[test]
fn deserialize_ordered_all_items_list() {
    let a = ItemCatalogue::from_extracted(&load("local-item-catalogue.json")).unwrap();
    assert_eq!(a.catalog.len(), 89);
    assert_eq!(a.catalog.iter().filter(|x| x.is_scrap).count(), 69);
    assert_eq!(a.catalog.iter().filter(|x| x.save_variable).count(), 7);
    assert_eq!(a.items_list, "sharedassets3.assets:34517");
}
