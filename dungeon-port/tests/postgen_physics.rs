#![cfg(feature="first-placement")]
use lre_original_dungeon::{entry::Factory,placement::{prop_visibility::FloorActivity,FactoryEcs},Experimentation};
use serde_json::Value as J;use std::{collections::BTreeSet,fs,path::Path};
fn row(p:&Path)->J{fs::read_to_string(p).unwrap().lines().map(|l|serde_json::from_str::<J>(l).unwrap()).find(|r|r["mapSeed"]==139).unwrap()}
fn read(p:&Path)->J{serde_json::from_slice(&fs::read(p).unwrap()).unwrap()}
#[test]fn all_stock_static_shapes_on_the_completed_dungeon_are_queryable_without_ghosts(){
 let root=Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();let a=root.join("assets");let file=a.join("original-factory-dungen.json");let f=Factory::load(&file).unwrap();let exp=Experimentation::load(&file,&a.join("original-spawn-serialized.json")).unwrap();
 let p=f.first_main_path(&exp.first_floor(139,true)).unwrap();let b=row(&root.join("dungeon-port/private/oracle/branch-pass.jsonl"));let e=row(&root.join("dungeon-port/private/oracle/final-pass.jsonl"));
 let (_,layout)=f.checked_final_proxies(&p,&b,&e).unwrap();let mut w=FactoryEcs::from_verified_final_floor(&a,&f,&p,&layout).unwrap();
 let m=read(&a.join("private-factory-fixtures/seed139-active-prop-state.json"));let g=read(&a.join("private-factory-fixtures/seed139-postgen-collision.json"));let activity=FloorActivity::from_source_replay(&m,&w).unwrap();
 let old=w.probe_rays().to_vec();assert_eq!(old.len(),3745);
 let mut wrong=g.clone();wrong["extra"][0]["slot"]=400.into();assert!(w.apply_postgen_static(&m,&wrong,&activity).is_err());assert_eq!(w.probe_rays().len(),3745);
 let r=w.apply_postgen_static(&m,&g,&activity).unwrap();assert_eq!((r.preserved,r.excluded.len(),r.added.len()),(1696,2049,252));
 let disabled:BTreeSet<_>=r.excluded.iter().copied().collect();for&(id,p,q)in &old{if disabled.contains(&id){assert!(w.raycast_with_triggers(p,q,0.22,u32::MAX,Some(id),true).unwrap().is_none(),"ghost {:?}",id)}}
 let mut count=0;for &(id,p,q)in w.probe_rays(){let hit=w.raycast_with_triggers(p,q,0.22,u32::MAX,Some(id),true).unwrap();assert_eq!(hit.map(|s|s.entity),Some(id),"lost active {:?}",id);count+=1}
 assert_eq!(count,r.preserved+r.added.len());assert!(w.apply_postgen_static(&m,&g,&activity).is_err());println!("71 rooms, {count} currently queryable shapes = {} retained + {} real supplemental ({} doorway/{} newly active original tile). {} disabled shapes reject their exact previous ray. Not a motor/navigation/ordinary EXE proof.",r.preserved,r.added.len(),r.added.iter().filter(|s|s.doorway.is_some()).count(),r.added.iter().filter(|s|s.doorway.is_none()).count(),r.excluded.len());
}
