use lre_original_progress_save::{restore_items, Descriptor, Progress, Ship};
use serde_json::json;

#[test]
fn corrupted_ordinals_cannot_shift_compact_values_to_a_neighbor() {
    let descriptor = |scrap, data| Descriptor {
        id: format!("item-{scrap}-{data}"),
        prefab: Some("test".into()),
        is_scrap: scrap,
        save_variable: data,
    };
    let catalog = [descriptor(true, false), descriptor(false, true), descriptor(true, true)];
    let ship = Ship { min: [-1.;3], max: [1.;3], respawn: [0.;3], random_x: vec![] };
    let good: Progress = serde_json::from_value(json!({"schema":1,"keys":{
        "shipGrabbableItemIDs":[0,1,2], "shipGrabbableItemPos":[[0,0,0],[1,1,1],[0,0,0]],
        "shipScrapValues":[123,45], "shipItemSaveData":[17,88]
    }})).unwrap();
    let restore = |p: &Progress| restore_items(p, &catalog, &ship);
    let rows = restore(&good).unwrap();
    assert_eq!(rows.iter().map(|r| (r.scrap,r.data)).collect::<Vec<_>>(),
        [(Some(123),None),(None,Some(17)),(Some(45),Some(88))]);
    for (key, bad) in [
        ("shipGrabbableItemIDs", json!([4,1,2])),
        ("shipGrabbableItemIDs", json!([3,1,2])),
        ("shipGrabbableItemIDs", json!([-1,1,2])),
        ("shipGrabbableItemPos", json!(vec![[0,0,0]; 4])),
        ("shipScrapValues", json!([9])),
        ("shipScrapValues", json!([9,10,11])),
        ("shipItemSaveData", json!([8])),
        ("shipItemSaveData", json!([8,1,7])),
    ] {
        let mut v = good.clone();
        v.keys.insert(key.to_owned(), bad);
        assert!(restore(&v).is_err(), "{key}");
        v.keys.remove(key);
        assert!(restore(&v).is_err(), "missing {key}");
    }
    assert!(restore(&Progress::default()).unwrap().is_empty());
}
