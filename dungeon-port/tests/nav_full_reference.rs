#![cfg(feature="first-placement")]
use lre_original_dungeon::placement::recast_reference::RecastReference;
use serde_json::Value;use std::{path::Path,collections::BTreeSet};
fn read(p:&Path)->Value{serde_json::from_slice(&std::fs::read(p).unwrap()).unwrap()}
fn vec(v:&Value)->[f32;3]{serde_json::from_value(v.clone()).unwrap()}
fn dist(a:[f32;3],b:[f32;3])->f32{(0..3).map(|i|(a[i]-b[i]).powi(2)).sum::<f32>().sqrt()}
#[test]
fn full_seed_geometry_uses_original_auto_voxel_and_keeps_unreachable_rooms_unreachable(){
 let root=Path::new(env!("CARGO_MANIFEST_DIR"));let bp=root.join("private/nav-bake");let mesh=bp.join("full139-calibrated.json");let reference=RecastReference::load(&mesh).unwrap();let m=read(&mesh);let unity=read(&root.join("../assets/private-factory-fixtures/unity-stock-nav-witnesses.json"));
 let identical_settings=&unity["native_auto_sources"][0]["settings"];assert_eq!(identical_settings["manualCellSize"],0);assert_eq!(identical_settings["manualTileSize"],0);
 let vals=&m["recast_parameters"];for (a,b) in [("agentRadius","radius"),("agentHeight","height"),("agentClimb","climb"),("agentSlope","slope"),("cellSize","cell_size")]{assert!((identical_settings[a].as_f64().unwrap()-vals[b].as_f64().unwrap()).abs()<1e-6);}
 assert!((identical_settings["cellSize"].as_f64().unwrap()*0.5-vals["cell_height"].as_f64().unwrap()).abs()<1e-6);
 assert_eq!(m["slots"].as_array().unwrap().len(),71);assert_eq!(m["input_triangles"],67734);let start=vec(&m["witnesses"]["startBody"]);
 let(mut max_point,mut max_distance)=(0f32,0f32);let(mut rust,mut expected,mut different)=(BTreeSet::new(),BTreeSet::new(),vec![]);
 for(k,v)in m["witnesses"].as_object().unwrap(){
   let p=vec(v);let g=vec(&m["backend_nearest"][k]);let s=reference.nearest(p,0.5).unwrap().unwrap();let d=dist(s.point,g);
   max_point=max_point.max(d);max_distance=max_distance.max((s.distance-dist(p,g)).abs());
   if let Some((_,path))=reference.corridor(start,p,0.5).unwrap(){assert!(dist(*path.last().unwrap(),s.point)<1e-4);rust.insert(k);}
   let path=m["backend_paths_from_start"][k].as_array().unwrap();if !path.is_empty()&&dist(g,vec(path.last().unwrap()))<0.001{expected.insert(k);}
   if rust.contains(k)!=expected.contains(k){different.push(k);}
 }
 println!("71 slots/72 original witnesses, {} polygons; Rust reachable {} vs native backend {}; max endpoint {:.8}m/distance {:.8}m; discrepancies {:?}",reference.polygon_count(),rust.len(),expected.len(),max_point,max_distance,different);
 assert!(max_point<0.0002&&max_distance<0.0002);assert!(different.is_empty());assert!(rust.len()>=60&&rust.len()<72);
}

