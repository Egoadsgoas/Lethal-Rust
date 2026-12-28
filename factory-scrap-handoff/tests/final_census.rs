use lre_factory_scrap_handoff::Catalog;
use lre_original_dungeon::{entry::Factory,Experimentation};
use serde_json::Value;
use std::path::Path;
fn record(path:&Path)->Value{
    std::fs::read_to_string(path).unwrap().lines().map(|l|serde_json::from_str::<Value>(l).unwrap()).find(|s|s["mapSeed"]==3).unwrap()
}
#[test]
fn no_pruned_slot_can_contribute_scrap_candidates(){
    let root=Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let a=root.join("assets/original-factory-dungen.json");
    let f=Factory::load(&a).unwrap();
    let exp=Experimentation::load(&a,&root.join("assets/original-spawn-serialized.json")).unwrap();
    let p=f.first_main_path(&exp.first_floor(3,true)).unwrap();
    let s=record(&root.join("dungeon-port/private/oracle/branch-pass.jsonl"));
    let e=record(&root.join("dungeon-port/private/oracle/final-pass.jsonl"));
    let (trace,rooms)=f.checked_final_proxies(&p,&s,&e).unwrap();
    let c=Catalog::load(&root.join("scrap-port/original-scrap-sources.json")).unwrap();
    let all=c.unpruned_proxy_census(&f.replay_branch_pass(&p).unwrap().check_managed_capture(&s).unwrap()).unwrap();
    let v=c.final_proxy_census(&rooms).unwrap();
    assert_eq!(trace.removed.len(),1);
    let surviving_slots=v.iter().map(|x|x.slot).collect::<Vec<_>>();assert_eq!(surviving_slots,trace.survivors);
    assert!(trace.removed.iter().all(|i|!surviving_slots.contains(i)));
    let kept=v.iter().map(|r|r.authored).sum::<usize>();
    let removed=all.iter().filter(|r|trace.removed.contains(&r.slot)).map(|r|r.authored).sum::<usize>();
    assert_eq!(all.iter().map(|r|r.authored).sum::<usize>(),kept+removed);
    for r in &v{let before=&all[r.slot];assert_eq!((&r.prefab,r.authored,r.authored_active_enabled),(&before.prefab,before.authored,before.authored_active_enabled));}
    println!("seed 3: {} surviving rooms, {kept} authored scrap-marker candidates, {removed} excluded with pruned rooms; no runtime discovery/order/NavMesh or spawned scrap asserted",v.len());
}
