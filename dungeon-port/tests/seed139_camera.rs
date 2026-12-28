#![cfg(feature="first-placement")]
use lre_original_dungeon::{entry::Factory,placement::{FactoryEcs,entrance::{EntranceScene,EntranceSource,Lifecycle}},Experimentation};
use rapier3d::na::{Quaternion,UnitQuaternion,Vector3 as V};
use serde_json::{Value,json}; use std::path::Path;
fn v(j:&Value)->V<f64>{V::new(j["x"].as_f64().unwrap(),j["y"].as_f64().unwrap(),j["z"].as_f64().unwrap())}
fn arr(x:V<f64>)->[f64;3]{[x.x,x.y,x.z]}
fn marker(j:&Value, mut x:V<f64>)->V<f64>{for n in j.as_array().unwrap().iter().rev(){let q=&n["localRotation"];let rot=UnitQuaternion::new_normalize(Quaternion::new(q["w"].as_f64().unwrap(),q["x"].as_f64().unwrap(),q["y"].as_f64().unwrap(),q["z"].as_f64().unwrap()));x=rot.transform_vector(&x.component_mul(&v(&n["localScale"])))+v(&n["localPosition"]);} x}
fn row(p:&Path)->Value{std::fs::read_to_string(p).unwrap().lines().map(|l|serde_json::from_str::<Value>(l).unwrap()).find(|x|x["mapSeed"]==139).unwrap()}
fn power_rule_and_raised_lamp_ticks(root:&Path,world:&FactoryEcs,layout:&lre_original_dungeon::entry::second::continuation::branches::final_proxy::MatchedFinalProxies,link:&EntranceScene){
 use lre_original_dungeon::placement::startroom_power::*;
 let src=StartRoomLightingSource::load(&root.join("../assets/private-factory-fixtures/seed139-startroom-light-and-camera-layers.json")).unwrap();
 let frame=|n:u64|PowerFrame{frame:n,scaled_begin:n.saturating_sub(1) as f64/60.,scaled_end:n as f64/60.};
 let mut light=StartRoomPower::on_original_start_boundary(&src,layout,world,link,frame(0)).unwrap();
 assert_eq!(light.sample(),None);assert_eq!(light.on_animator_sample(0).unwrap(),Some(false));
 let mut became_on=None;let mut cutoff=None;for n in 1..=390{
   light.advance_frame(frame(n)).unwrap();let sample=light.on_animator_sample(n).unwrap();
   if n<=361{assert_eq!(sample,Some(false),"lamp prematurely on or undetermined at frame {n}")}
   if sample.is_none() && cutoff.is_none(){cutoff=Some(n)}
   if sample==Some(true) && became_on.is_none(){became_on=Some(n)}
 }
 assert_eq!(cutoff,Some(362));assert_eq!(became_on,Some(371));assert_eq!(light.sample(),Some(true));
 light.invalidate(LampInvalidation::Flicker);assert_eq!(light.sample(),None);assert_eq!(light.on_animator_sample(390).unwrap(),None);
 let mut lost=StartRoomPower::on_original_start_boundary(&src,layout,world,link,frame(0)).unwrap();assert!(lost.advance_frame(frame(12)).is_err());assert!(lost.sample().is_none());
 let mut pause=StartRoomPower::on_original_start_boundary(&src,layout,world,link,frame(0)).unwrap();for n in 1..=3000{pause.advance_frame(PowerFrame{frame:n,scaled_begin:0.,scaled_end:0.}).unwrap();assert_eq!(pause.on_animator_sample(n).unwrap(),Some(false))}
 let native=std::fs::read(root.join("private/oracle/startroom-power-off4096.bin")).unwrap();assert_eq!(native.len(),512);for s in 0i32..4096{let out=native[(s/8) as usize] & (1u8 << (s%8))==0;assert_eq!(initial_power_request(s),out,"wrong exact .NET startup draw at {s}")}
 println!("start-room :32646 original startup lamp initially OFF, partial wave unknown (frame {cutoff:?}), ON after all bands and On clip sample at frame {became_on:?} of this 60 Hz simulation. 4096 independent .NET decisions, 3000 paused frames, discontinuity/flicker invalidation passed.");
}
#[test] fn spawn_into_certified_139_floor_camera_and_support(){
 let du=Path::new(env!("CARGO_MANIFEST_DIR"));let a=du.join("../assets");let file=a.join("original-factory-dungen.json");
 let f=Factory::load(&file).unwrap();let e=Experimentation::load(&file,&a.join("original-spawn-serialized.json")).unwrap();
 let p=f.first_main_path(&e.first_floor(139,true)).unwrap();let (_,lay)=f.checked_final_proxies(&p,&row(&du.join("private/oracle/branch-pass.jsonl")),&row(&du.join("private/oracle/final-pass.jsonl"))).unwrap();
 let w=FactoryEcs::from_verified_final_floor(&a,&f,&p,&lay).unwrap();let s=EntranceSource::load(&du.join("private/entrance-source.json")).unwrap();let mut link=EntranceScene::new(&s);
 assert!(link.target("level4:5053").is_none());let spawn=link.apply(Lifecycle::SpawnSyncedProps,&s,&w).unwrap().unwrap().clone();
 power_rule_and_raised_lamp_ticks(du,&w,&lay,&link);
 let dst=link.target("level4:5053").unwrap();assert_eq!(dst.component,"sharedassets1.assets:18289");let t=V::from_column_slice(&dst.target_position);
 let cam:Value=serde_json::from_slice(&std::fs::read(du.join("../renderer/private-output/source-camera-6903.json")).unwrap()).unwrap();
 let chain=&cam["camera_trs_in_player"];assert_eq!(cam["camera_component"],"level3:3645");assert_eq!(chain.as_array().unwrap().iter().map(|n|n["id"].as_str().unwrap()).collect::<Vec<_>>(),["level3:3237","level3:3123","level3:2969","level3:2886"]);
 let eye_local=marker(chain,V::zeros());let front_local=(marker(chain,V::z())-eye_local).normalize();let yaw=UnitQuaternion::from_axis_angle(&V::y_axis(),dst.target_yaw_deg.to_radians());
 let eye=t+yaw.transform_vector(&eye_local);let forward=yaw.transform_vector(&front_local);
 let h=w.raycast([t.x as f32,(t.y+0.5) as f32,t.z as f32],[0.,-1.,0.],2.,u32::MAX,None).unwrap().expect("real non-trigger floor beneath EntranceTeleport target");
 let floor_owner=w.collider_components.get(&h.entity).unwrap().owner;let floor_owner_slot=w.source_slot(floor_owner).unwrap();assert_eq!(floor_owner_slot,1);
 assert!(h.normal[1]>0.6);assert!(eye_local.y>2.35 && eye_local.y<2.37);
 let center=[t.x as f32,(t.y+1.28) as f32,t.z as f32];let r=0.4;let ht=2.5;
 let no=w.overlaps_player_capsule(center,r,ht,u32::MAX).unwrap();assert!(no.is_empty(),"spawn capsule blocked: {no:?}");
 let floor=w.cast_player_capsule(center,[0.,-3.,0.],1.,r,ht,u32::MAX).unwrap().expect("reachable support");
 assert_eq!(floor.entity,h.entity);assert_eq!(floor.owner_slot,1);assert!(!floor.initial_intersection);
 assert!(floor.collider_normal_world[1]>0.99);assert!((floor.collider_witness_world[1]-h.point[1]).abs()<0.002);
 let expected=center[1]-ht*0.5-h.point[1];assert!((floor.distance_m-expected).abs()<0.002,"floor distance mismatch");
 let mut penetrates=center;penetrates[1]-=floor.distance_m+0.07;
 assert!(w.overlaps_player_capsule(penetrates,r,ht,u32::MAX).unwrap().contains(&floor.entity));
 let embedded=w.cast_player_capsule(penetrates,[0.,-1.,0.],1.,r,ht,u32::MAX).unwrap().unwrap();assert!(embedded.initial_intersection && embedded.distance_m<0.0001);
 assert!(w.overlaps_player_capsule(penetrates,r,ht,0).unwrap().is_empty());assert!(w.cast_player_capsule(center,[0.,-1.,0.],1.,r,ht,0).unwrap().is_none());
 assert!(w.cast_player_capsule(center,[0.,0.,0.],1.,r,ht,u32::MAX).is_err());
 let mut side=None;for d in [[1.,0.,0.],[-1.,0.,0.],[0.,0.,1.],[0.,0.,-1.]]{if let Some(contact)=w.cast_player_capsule(center,d,12.,r,ht,u32::MAX).unwrap(){let dot=(0..3).map(|i|contact.collider_normal_world[i]*d[i]).sum::<f32>();if !contact.initial_intersection && dot < -0.85 && contact.distance_m>0.005{side=Some((d,contact));break}}}
 let (wall_dir,wall)=side.expect("at least one authentic wall at this landing");println!("source player cast floor {} at {} m; wall {} at {} m; normal {:?}; overlapped floor verified",floor.original_collider,floor.distance_m,wall.original_collider,wall.distance_m,wall.collider_normal_world);
 let room=w.tiles.iter().find(|(&n,_)|w.source_slot(n)==Some(1)).unwrap().1;
 let r=json!({"schema":1,"mapSeed":139,"dungeonSeed":p.dungeon_seed,"space":"Unity numeric axes: +Y up, camera local +Z forward; convert to render basis only once","geometry":{"roomCount":w.tiles.len(),"colliderCount":w.collider_components.len()},"sourceStartRoomSlot":1,"sourceStartRoom":room,"endpoint":spawn,"bodyOrigin":arr(t),"bodyYawDeg":dst.target_yaw_deg,"cameraSource":cam["camera_component"],"cameraTrsSource":"renderer/private-output/source-camera-6903.json#/camera_trs_in_player","cameraIds":chain.as_array().unwrap().iter().map(|x|x["id"].clone()).collect::<Vec<_>>(),"cameraEyeLocal":arr(eye_local),"cameraEyeWorld":arr(eye),"cameraForwardWorld":arr(forward),"cameraLookWorld":arr(eye+forward),"cameraVerticalFovDegrees":cam["camera_parameters"]["field of view"],"supportRay":h,"supportOwnerSlot":floor_owner_slot,"capsuleCast":{"radius":r,"height":ht,"center":center,"floor":floor,"embedded":embedded,"wallDirection":wall_dir,"wall":wall},"supportDeltaY":t.y-h.point[1] as f64,"scope":"seed139 headless real physical Factory, observed SpawnSyncedProps marker, source camera neutral pose; not visual or in-game input verification"});
 println!("seed139 interior eye {:?} forward {:?} body {:?} yaw {}; actual supporting shape {} at {:?}, y gap {}",arr(eye),arr(forward),arr(t),dst.target_yaw_deg,h.original_collider,h.point,t.y-h.point[1] as f64);
 if let Some(path)=std::env::var_os("LRE_SEED139_CAMERA_RECEIPT"){std::fs::write(path,serde_json::to_string_pretty(&r).unwrap()).unwrap();}
}
