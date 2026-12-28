use lre_factory_scrap_handoff::Catalog;
use lre_original_dungeon::{entry::Factory,Experimentation};
use serde_json::Value;
use std::path::Path;
#[test]
fn census_counts_cloned_templates_only_on_reference_matched_branch_graph(){
    let root=Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let a=root.join("assets/original-factory-dungen.json");
    let factory=Factory::load(&a).unwrap();
    let exp=Experimentation::load(&a,&root.join("assets/original-spawn-serialized.json")).unwrap();
    let reference=std::fs::read_to_string(root.join("dungeon-port/private/oracle/branch-pass.jsonl")).unwrap();
    let s:Value=reference.lines().map(|l|serde_json::from_str::<Value>(l).unwrap()).find(|s|s["mapSeed"]==3).unwrap();
    let plan=factory.first_main_path(&exp.first_floor(3,true)).unwrap();
    let pass=factory.replay_branch_pass(&plan).unwrap();
    let room_ids=pass.check_managed_capture(&s).unwrap();
    let file=root.join("scrap-port/original-scrap-sources.json");
    let catalog=Catalog::load(&file).unwrap();
    let counts=catalog.unpruned_proxy_census(&room_ids).unwrap();
    let source:Value=serde_json::from_reader(std::fs::File::open(file).unwrap()).unwrap();
    let expected=s["budgets"].as_array().unwrap().iter().map(|b|b["originalTile"].as_str().unwrap())
       .chain(s["requests"].as_array().unwrap().iter().filter_map(|r|r["accepted"]["prefab"].as_str())).collect::<Vec<_>>();
    assert_eq!(counts.len(),expected.len());assert_eq!(counts.len(),61);
    let mut repeated=std::collections::BTreeSet::new();let mut clones=0;let mut authored=0;let mut active=0;
    for (i,(room,id)) in counts.iter().zip(expected).enumerate(){
        let t=source["factory_tiles"].as_array().unwrap().iter().find(|t|t["prefab"]==id).unwrap();
        assert_eq!((room.slot,room.prefab.as_str()),(i,id));assert_eq!(room.authored,t["marker_count"].as_u64().unwrap() as usize);
        assert_eq!(room.authored_active_enabled,t["markers"].as_array().unwrap().iter().filter(|m|m["active"]==true && m["enabled"]==true).count());
        if !repeated.insert(id) && room.authored>0 {clones+=1}; authored+=room.authored;active+=room.authored_active_enabled;
    }
    assert!(authored>1 && clones>0);
    println!("seed 3: {} unpruned proxy rooms, {authored} authored markers ({active} authored active/enabled, {clones} repeated marker-bearing rooms). No live spawn or physical admission claimed.",counts.len());
}
