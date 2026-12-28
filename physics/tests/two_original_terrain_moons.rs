use std::{path::Path,fs};
use serde_json::Value;
use lre_original_physics::{OriginalMeshMoon as Moon,ShipCollision,CollisionFilter};
#[test]fn native_vow_and_adamance_collision_samples_follow_authored_heights_not_march(){
 let a=Path::new(env!("CARGO_MANIFEST_DIR")).join("../assets");
 for (name,planet,id,count) in [("vow",Moon::Vow,"level6:9509",1338),("adamance",Moon::Adamance,"level15:7266",585)]{
  let d=a.join(format!("{name}-world-fixture"));let t:Value=serde_json::from_slice(&fs::read(d.join("terrain/verified-native.json")).unwrap()).unwrap();
  let n=t["resolution"].as_u64().unwrap()as usize;let s=1000./(n as f32-1.);let org:[f32;3]=serde_json::from_value(t["origin"].clone()).unwrap();
  let h=fs::read(d.join(t["raw_u16_le"].as_str().unwrap())).unwrap();let world=ShipCollision::load_original_mesh_moon(d.join("collision-manifest.json"),planet).unwrap();
  assert_eq!(world.stats().source_count,count);let filt=CollisionFilter{only_source:Some(id),..Default::default()};
  for j in 0..32{for k in 0..32{let x=1+k*(n-2)/32;let z=1+j*(n-2)/32;let i=2*(z*n+x);let expected=org[1]+u16::from_le_bytes([h[i],h[i+1]]) as f32*600./32766.;
   let hit=world.raycast([org[0]+x as f32*s,org[1]+180.,org[2]+z as f32*s],[0.,-1.,0.],300.,filt).unwrap().unwrap();
   assert_eq!(hit.source.collider_id,id);assert!((hit.world_point[1]-expected).abs()<0.003,"{} {} {}",name,hit.world_point[1],expected);
  }}eprintln!("{name}: 1024 rays agree with source native samples");
 }
}
#[test]fn original_tree_trigger_remains_source_identified_and_nonblocking(){
 use lre_original_physics::{TriggerPolicy,Representation};use rapier3d::na::{Matrix3,Vector3};
 let a=Path::new(env!("CARGO_MANIFEST_DIR")).join("../assets/adamance-world-fixture");
 let w=ShipCollision::load_original_mesh_moon(a.join("collision-manifest.json"),Moon::Adamance).unwrap();
 let id="level15:7176";let (row,rep)=w.source(id).unwrap();assert_eq!(rep,Representation::AffineCapsuleTriggerApprox);assert!(row.fields.trigger);
 let g:Value=serde_json::from_slice(&fs::read(a.join("collision-manifest.json")).unwrap()).unwrap();let q=g["colliders"].as_array().unwrap().iter().find(|q|q["collider_id"]==id).unwrap();
 let m:&Value=&q["worldMatrixUnityRowMajor"];let cell=|i:usize,j:usize|m[i][j].as_f64().unwrap();let a=Matrix3::from_fn(cell);
 let t=Vector3::new(cell(0,3),cell(1,3),cell(2,3));let v=&q["fields"]["m_Center"];
 let ctr=t+a*Vector3::new(v["x"].as_f64().unwrap(),v["y"].as_f64().unwrap(),v["z"].as_f64().unwrap());let f=&q["fields"];
 let r=f["m_Radius"].as_f64().unwrap();let half=f["m_Height"].as_f64().unwrap()*0.5-r;let invt=a.try_inverse().unwrap().transpose();
 let vec32=|x:Vector3<f64>|[x.x as f32,x.y as f32,x.z as f32];let mut worst=0f64;
 for i in 0..257{let y=(i as f64+0.5)/257.*2.-1.;let theta=i as f64*2.399963229728653;let cs=(1.-y*y).sqrt();
  let local=Vector3::new(cs*theta.cos(),y,cs*theta.sin());let pt=ctr+a*(local*r+Vector3::y()*(half*y.signum()));let norm=(invt*local).normalize();
  let hit=|pol|w.raycast(vec32(pt+norm*0.5),vec32(-norm),1.,CollisionFilter{only_source:Some(id),triggers:pol,..Default::default()}).unwrap();
  let only=hit(TriggerPolicy::Only).expect("real tree sensor missing");assert!(hit(TriggerPolicy::Exclude).is_none(),"terrain sensor blocked player");
  let observed=Vector3::new(only.world_point[0]as f64,only.world_point[1]as f64,only.world_point[2]as f64);let e=(observed-pt).norm();worst=worst.max(e);assert!(e<0.001,"{i} {e}");
 }eprintln!("Adamance original nonblocking sensor: 257 actual support rays, max {worst:.7}m vs authored affine capsule; PhysX parity not claimed");
}
