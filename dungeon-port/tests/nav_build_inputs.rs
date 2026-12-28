#![cfg(feature="first-placement")]
use lre_original_dungeon::{entry::Factory,placement::{FactoryEcs,nav_build_inputs::FactoryNavSource},Experimentation};
use serde_json::Value;use std::{path::Path,collections::BTreeMap};
fn rec(path:&Path,seed:i32)->Value{
 std::fs::read_to_string(path).unwrap().lines().map(|l|serde_json::from_str::<Value>(l).unwrap()).find(|s|s["mapSeed"]==seed).unwrap()
}
#[test]
fn actual_floor_source_mesh_queries_are_distinct_from_baked_navigation(){
 let root=Path::new(env!("CARGO_MANIFEST_DIR"));let assets=root.join("../assets");let file=assets.join("original-factory-dungen.json");
 let f=Factory::load(&file).unwrap();let e=Experimentation::load(&file,&assets.join("original-spawn-serialized.json")).unwrap();
 let p=f.first_main_path(&e.first_floor(139,true)).unwrap();let (_,layout)=f.checked_final_proxies(&p,&rec(&root.join("private/oracle/branch-pass.jsonl"),139),&rec(&root.join("private/oracle/final-pass.jsonl"),139)).unwrap();
 let w=FactoryEcs::from_verified_final_floor(&assets,&f,&p,&layout).unwrap();assert_eq!(w.certified_map_seed(),Some(139));assert!(FactoryEcs::default().certified_map_seed().is_none());let sources=FactoryNavSource::load(&assets).unwrap();
 let camera:Value=serde_json::from_slice(&std::fs::read(root.join("private/seed139-inside-camera.json")).unwrap()).unwrap();
 let q:[f32;3]=serde_json::from_value(camera["bodyOrigin"].clone()).unwrap();let down=w.raycast([q[0],q[1]+0.5,q[2]],[0.,-1.,0.],3.,1<<8,None).unwrap().unwrap();
 assert_eq!(down.original_collider,"sharedassets3.assets:29662");
 let mut counts=BTreeMap::new();let mut room_hit=None;
 for (&owner,room)in &w.tiles{
    if counts.contains_key(&room.prefab){continue;}
    let g=sources.source_for_room(&assets,&w,owner).unwrap();
    counts.insert(room.prefab.clone(),g.geometry_counts());
    if g.slot==1{
       assert!(g.nearest_mesh_point(q,-1.).is_err());assert!(g.nearest_mesh_point([f32::NAN,0.,0.],5.).is_err());
       assert!(g.nearest_mesh_point([q[0],q[1]+100.,q[2]],0.25).unwrap().is_none());
       let h=g.nearest_mesh_point(q,8.).unwrap().unwrap();
       assert_eq!(h.face,1220);assert!((h.point[1]-down.point[1]).abs()>0.018 && (h.point[1]-down.point[1]).abs()<0.020);assert!((h.distance-0.16814).abs()<0.0001);
       assert_eq!(h.renderer,"sharedassets3.assets:24574");assert_eq!(h.original_mesh,"sharedassets3.assets:910");
       let back=g.nearest_mesh_point(h.point,0.001).unwrap().unwrap();assert!(back.distance<0.001);
       println!("seed139 ordinary player root {:?}: nearest original rendered build-input triangle {h:?}; independently hit physics {:?} at {:?}",q,down.original_collider,down.point);
       room_hit=Some(h);
    }
 }
 assert_eq!(counts.len(),17);assert!(room_hit.is_some());println!("Geometry source mesh count / triangles per unique physical room: {counts:?}");
}

