#![cfg(feature="first-placement")]
use std::{path::Path, collections::{BTreeMap,BTreeSet}};use serde_json::Value;
use rapier3d::na::{Vector3 as V,Quaternion,UnitQuaternion};
fn read(p:&Path)->Value{serde_json::from_slice(&std::fs::read(p).unwrap()).unwrap()}
fn v3(j:&Value)->V<f64>{V::from_column_slice(&serde_json::from_value::<[f64;3]>(j.clone()).unwrap())}
fn obj(j:&Value)->V<f64>{V::new(j["x"].as_f64().unwrap(),j["y"].as_f64().unwrap(),j["z"].as_f64().unwrap())}
fn quat(q:[f64;4])->UnitQuaternion<f64>{UnitQuaternion::new_normalize(Quaternion::new(q[3],q[0],q[1],q[2]))}
fn schain(j:&Value)->(V<f64>,V<f64>){let mut p=V::zeros();let mut d=V::z();for el in j.as_array().unwrap().iter().rev(){let q=&el["localRotation"];let rot=quat([q["x"].as_f64().unwrap(),q["y"].as_f64().unwrap(),q["z"].as_f64().unwrap(),q["w"].as_f64().unwrap()]);p=rot.transform_vector(&p.component_mul(&obj(&el["localScale"])))+obj(&el["localPosition"]);d=rot.transform_vector(&d);} (p,d)}
#[test] fn source_photometric_units_and_placed_neutral_poses(){
 let du=Path::new(env!("CARGO_MANIFEST_DIR"));let a=du.join("../assets");let j=read(&a.join("private-factory-fixtures/seed139-authored-lights.json"));let full=read(&du.join("private/verified-full-physical-seed139.json"));
 assert_eq!(j["mapSeed"],full["mapSeed"]);assert_eq!(j["dungeonSeed"],full["dungeonSeed"]);let t=j["templates"].as_object().unwrap();assert_eq!(t.len(),21);
 let mut q=BTreeMap::new();let mut num=0;let mut spot=0;let mut controls=0;for (prefab,v) in t{
   let m=read(&lre_original_dungeon::placement::full_floor::manifest_for_room(&a,prefab).unwrap());let mut observed=BTreeSet::new();
   for light in v["lights"].as_array().unwrap(){let id=light["id"].as_str().unwrap();assert!(observed.insert(id));num+=1;
    let native=&light["native"];let hd=&light["hdAdditional"];assert_eq!(light["hdUnit"],"lumen");
    let omega=if light["type"]=="spot"{spot+=1;assert_eq!(hd["m_SpotLightShape"],0);if hd["m_EnableSpotReflector"].as_bool().unwrap_or(hd["m_EnableSpotReflector"]==1) {2.*std::f64::consts::PI*(1.-(native["m_SpotAngle"].as_f64().unwrap()*0.5).to_radians().cos())}else{4.*std::f64::consts::PI}}else{assert_eq!(light["type"],"point");4.*std::f64::consts::PI};
    let cd=hd["m_Intensity"].as_f64().unwrap()/omega;
    assert!((native["m_Intensity"].as_f64().unwrap()-cd).abs()<0.001f64.max(cd.abs()*0.00005));
    let (p,d)=schain(&light["trsTileRelative"]);let idt=light["transformId"].as_str().unwrap();
    let node=m["source_tile_transform_nodes"].as_array().unwrap().iter().find(|r|r["source_transform_id"]==idt).unwrap();let mx=&node["matrix_tile_relative_unity_row_major"];
    for i in 0..3{assert!((mx[i][3].as_f64().unwrap()-p[i]).abs()<2.0e-7);}
    assert!((d-v3(&light["forwardTileLocal"])).norm()<2.0e-7);controls+=usize::from(light["nonLightBehaviourOrAnimatorOnLineage"].as_array().unwrap().iter().any(|z|z["type"]=="GlobalProp"||z["type"]=="LocalPropSet"));
    q.insert((prefab.clone(),id.to_owned()),(p,d));}
   if let Some(old)=m["other_typed_sources"].as_array(){let actual=old.iter().filter(|z|z["type"]=="Light").map(|z|z["source_id"].as_str().unwrap()).collect::<BTreeSet<_>>();assert_eq!(actual,observed);}
 }
 assert_eq!((num,spot),(111,48));assert!(controls>0);let rooms=full["roomInstances"].as_array().unwrap();
 let expected=rooms.iter().map(|r|t[r["original"]["prefab"].as_str().unwrap()]["lights"].as_array().unwrap().len()).sum::<usize>();
 let instances=j["instances"].as_array().unwrap();assert_eq!(instances.len(),expected);assert_eq!(expected,272);
 let mut ids=BTreeSet::new();for i in instances{let slot=i["sourceSlot"].as_u64().unwrap();let id=i["id"].as_str().unwrap();assert!(ids.insert((slot,id)));let room=&rooms.iter().find(|z|z["sourceSlot"]==slot).unwrap()["original"];assert_eq!(room["prefab"],i["prefab"]);let parent=quat(serde_json::from_value(room["localRotation"].clone()).unwrap());let (lp,ld)=q[&(i["prefab"].as_str().unwrap().to_owned(),id.to_owned())];
 assert!((parent.transform_vector(&lp)+v3(&room["worldPosition"])-v3(&i["positionUnity"])).norm()<3.0e-7);
 assert!((parent.transform_vector(&ld)-v3(&i["forwardUnity"])).norm()<3.0e-7);}
 println!("{num} unique native lights/HDAdditionalLightData with matched photometry ({spot} spot, {} point); {} possible prop-set controlled. {} original placed light poses verified in 71 physical rooms for seed139 (authored state not dynamic)",num-spot,controls,instances.len());
}
