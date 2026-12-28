use lre_original_physics::{ShipCollision, CollisionFilter, Representation};
use std::{fs, path::Path};
#[test]fn native_march_ground_and_placed_geometry(){
 let dir=Path::new(env!("CARGO_MANIFEST_DIR")).join("../assets/march-world-fixture");
 let world=ShipCollision::load_march(dir.join("collision-manifest.json")).unwrap();
 assert_eq!(world.source_scene,"level9");assert_eq!(world.stats().source_count,757);
 let (_,kind)=world.source("level9:6759").unwrap();assert_eq!(kind,Representation::HeightField);
 assert_eq!(world.sources().filter(|(_,s)|*s==Representation::Sphere).count(),18);
 assert_eq!(world.sources().filter(|(_,s)|*s==Representation::AxisCapsule).count(),164);
 let t:serde_json::Value=serde_json::from_slice(&fs::read(dir.join("terrain/manifest.json")).unwrap()).unwrap();
 let origin:[f32;3]=serde_json::from_value(t["world_origin_unity"].clone()).unwrap();
 let raw=fs::read(dir.join("terrain/heights.u16le")).unwrap();let filter=CollisionFilter{only_source:Some("level9:6759"),..Default::default()};
 for (x,z) in [(5,15),(32,53),(144,226),(290,450),(509,509)]{
    let i=(z*513+x)*2;let predicted=origin[1]+u16::from_le_bytes([raw[i],raw[i+1]])as f32*600./32766.;
    let p=[origin[0]+x as f32*1.85546875+0.0003,origin[1]+800.,origin[2]+z as f32*1.85546875+0.0003];
    let hit=world.raycast(p,[0.,-1.,0.],1000.,filter).unwrap().unwrap();
    assert!((hit.world_point[1]-predicted).abs()<0.01,"{x} {z}: {} {predicted}",hit.world_point[1]);
 }
}
