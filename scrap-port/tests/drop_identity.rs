use lre_original_scrap_port::{Placed,PlacementSource,Source};
use std::path::Path;
use std::collections::BTreeSet;
#[test]
fn game_prefab_roots_and_stock_indices_do_not_alias_serialized_item_id() {
 let root=Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
 let s=Source::load(&root.join("scrap-port/original-scrap-sources.json")).unwrap();
 let order:serde_json::Value=serde_json::from_slice(&std::fs::read(root.join("audit/private/all-items-order-v81.json")).unwrap()).unwrap();
 let mut configs=BTreeSet::new();let mut zeroes=0;
 for i in &s.items {
    let v=&order["items"][i.source_catalogue_index]; assert_eq!(v["config_ref"],i.id);
    assert_eq!(v["serialized_item_id"],i.item_id);assert_eq!(v["name"],i.name);assert!(configs.insert(&i.id));
    if i.item_id==0 {zeroes+=1;}
 }
 assert_eq!(configs.len(),65);assert!(zeroes>20);
 for (name,idx,config,pref,component,cl,offset,rotation) in [
    ("Key",5,17513,5899,18901,"KeyItem",0.07,[0.,0.,90.]),
    ("Airhorn",17,17521,4373,18355,"NoisemakerProp",0.06,[0.,90.,90.]),
    ("Comedy",66,17534,3294,17934,"HauntedMaskItem",0.07,[-90.,0.,0.]),
    ("Gift",63,17548,7438,17785,"GiftBoxItem",0.45,[-90.,0.,0.])
 ] {
   let id=|n|format!("sharedassets1.assets:{n}");let i=s.items.iter().find(|r|r.id==id(config)).unwrap();
   assert_eq!((i.name.as_str(),i.source_catalogue_index,i.root_grabbable.root.as_str(),i.root_grabbable.component.as_str(),
     i.root_grabbable.script_class.as_str(),i.vertical_offset,i.resting_rotation),(name,idx,id(pref).as_str(),id(component).as_str(),cl,offset,rotation));
 }
 // Mismatch test only (not real discovery, not a spawned prop).
 let (level,slot)=s.levels.iter().filter_map(|l|l.roster.iter().position(|v|v.item.as_deref()==Some("sharedassets1.assets:17521")).map(|n|(l,n))).next().unwrap();
 let mut row=Placed{roster_index:slot,item:"sharedassets1.assets:17521".into(),prefab:"sharedassets1.assets:4373".into(),
    marker:"not-a-game-observation".into(),world:[0.;3],source:PlacementSource::Marker,individual_initial_scrap_value:0,synchronized_scrap_value:0};
 assert_eq!(s.bind_drop(&level.id,&row).unwrap().catalogue_index,17);
 row.prefab="sharedassets1.assets:3294".into();assert!(s.bind_drop(&level.id,&row).is_err());
 row.item="sharedassets1.assets:17534".into();assert!(s.bind_drop(&level.id,&row).is_err());
}
