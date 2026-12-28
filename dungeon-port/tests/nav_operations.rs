#![cfg(feature="first-placement")]
use lre_original_dungeon::{entry::Factory,placement::{FactoryEcs,nav_build_inputs::FactoryNavSource,recast_reference::RecastReference},Experimentation};
use serde_json::Value;use std::{path::Path,collections::BTreeSet};
fn read(p:&Path)->Value{serde_json::from_slice(&std::fs::read(p).unwrap()).unwrap()}
fn rec(path:&Path,seed:i32)->Value{std::fs::read_to_string(path).unwrap().lines().map(|l|serde_json::from_str::<Value>(l).unwrap()).find(|s|s["mapSeed"]==seed).unwrap()}
fn sub(v:[f64;3],w:[f64;3])->[f64;3]{std::array::from_fn(|i|v[i]-w[i])}
fn v(a:&Value)->[f32;3]{serde_json::from_value(a.clone()).unwrap()}
#[test]
fn source_volume_and_links_keep_room_identity_and_do_not_create_traversals(){
 let root=Path::new(env!("CARGO_MANIFEST_DIR"));let a=root.join("../assets");let file=a.join("original-factory-dungen.json");
 let f=Factory::load(&file).unwrap();let e=Experimentation::load(&file,&a.join("original-spawn-serialized.json")).unwrap();let p=f.first_main_path(&e.first_floor(139,true)).unwrap();let (_,l)=f.checked_final_proxies(&p,&rec(&root.join("private/oracle/branch-pass.jsonl"),139),&rec(&root.join("private/oracle/final-pass.jsonl"),139)).unwrap();
 let w=FactoryEcs::from_verified_final_floor(&a,&f,&p,&l).unwrap();let s=FactoryNavSource::load(&a).unwrap();let(mut links,mut volumes,mut obstacles,mut mod_components)=(0,0,0,0);let mut first_three=vec![];let mut unique=BTreeSet::new();
 for (&id,_)in &w.tiles{let ops=s.operations(&w,id).unwrap();let slot=w.source_slot(id).unwrap();mod_components+=ops.source_mesh_modifiers.len();
    for q in ops.links{assert!(unique.insert((q.slot,q.component)));assert!(q.area<=31);assert!(sub(q.to,q.from).iter().map(|v|v*v).sum::<f64>()>1e-10);links+=1;}
    for b in ops.volumes{
       assert!(unique.insert((b.slot,b.component.clone())));if b.area.is_some(){volumes+=1}else{obstacles+=1;}
       assert!(b.intersects_segment(b.center,b.center).unwrap());let n=b.axes[0];let outside=std::array::from_fn(|i|b.center[i]+n[i]*(b.half[0]+0.01));assert!(!b.intersects_segment(outside,outside).unwrap());
       if b.slot<3{first_three.push(b);}
    }
    assert!(slot<200);
 }
 let valid=first_three.iter().find(|r|r.component=="sharedassets3.assets:36505").unwrap();
 assert_eq!(valid.area,Some(1));assert!(valid.area_disallowed((-8193i32) as u32));assert_eq!(valid.authored_conditionals,0);
 assert!(!first_three.iter().any(|r|r.component=="sharedassets3.assets:36411")); // layer 0 excluded by source mask 35072
 assert_eq!(links,91);
 let bp=root.join("private/nav-bake");let mesh=RecastReference::load(&bp.join("mesh-radius-third-sensitivity.json")).unwrap();
 let j=read(&bp.join("mesh-radius-third-sensitivity.json"));let(_,path)=mesh.corridor(v(&j["witnesses"]["startBody"]),v(&j["witnesses"]["slot2:door"]),0.5).unwrap().unwrap();
 let mut overlaps=BTreeSet::new();for ray in path.windows(2){for b in &first_three{if b.intersects_segment(ray[0].map(f64::from),ray[1].map(f64::from)).unwrap(){overlaps.insert((b.slot,b.component.clone(),b.area,b.requires_stationarity));}}}
 println!("Actual selected authored operations seed139: {links} links, {volumes} build volumes, {obstacles} candidate carving obstacles, {mod_components} native modifier components. First three slots: {} relevant source boxes, {:?} intersects reference corridor (not native pixel/carve evidence).",first_three.len(),overlaps);
}

