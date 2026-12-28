#![cfg(feature="first-placement")]
use lre_original_dungeon::placement::recast_reference::RecastReference;
use serde_json::Value;use std::path::Path;
fn v(x:&Value)->[f32;3]{serde_json::from_value(x.clone()).unwrap()}
fn dist(a:[f32;3],b:[f32;3])->f32{(0..3).map(|i|(a[i]-b[i]).powi(2)).sum::<f32>().sqrt()}
#[test]
fn rust_replays_real_recast_polygons_with_independent_native_queries(){
 let root=Path::new(env!("CARGO_MANIFEST_DIR")).join("private/nav-bake");let mut player=[0.;2];
 for(i,prof)in ["serialized-auto-field","radius-third-sensitivity"].iter().enumerate(){
    let path=root.join(format!("mesh-{prof}.json"));let m=RecastReference::load(&path).unwrap();let j:Value=serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
    assert_eq!(j["original_face_1220_orientation_probe"]["obj_winding"],0);assert!(j["original_face_1220_orientation_probe"]["native_indices"].as_u64().unwrap()>0);
    assert_eq!(j["slots"],serde_json::json!([0,1,2]));let start=v(&j["witnesses"]["startBody"]);
    for(k,w)in j["witnesses"].as_object().unwrap(){
       let end=v(w);let backend=v(&j["backend_nearest"][k]);let s=m.nearest(end,0.5).unwrap().unwrap();let delta=dist(backend,s.point);
       assert!(delta<0.00015,"{prof}/{k} native backend nearest {backend:?} rust {:?}",s.point);
       let (polys,way)=m.corridor(start,end,0.5).unwrap().unwrap_or_else(||panic!("{prof}/{k}: no shared-edge corridor"));
       let oracle=j["backend_paths_from_start"][k].as_array().unwrap();assert!(!oracle.is_empty());assert!(dist(v(oracle.last().unwrap()),*way.last().unwrap())<0.00015);
       assert_eq!(way.len(),polys.len()+1);for a in &way{assert!(m.nearest(*a,0.0002).unwrap().is_some());}
       if k=="startBody"{player[i]=s.point[1];}
       println!("{prof} / {k}: {} actual nav polys / {} endpoint cells / native nearest delta {:.8}m / snap {:.5}m / {} reference path waypoints",m.polygon_count(),polys.len(),delta,s.distance,oracle.len());
    }
    assert!(m.corridor([start[0],start[1]+50.,start[2]],start,0.5).unwrap().is_none());assert!(m.nearest(start,f32::NAN).is_err());
 }
 assert!((player[0]-player[1]).abs()>0.05 && (player[0]-player[1]).abs()<0.08);
}

