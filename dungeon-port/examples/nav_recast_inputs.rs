//! Private headless diagnostic exporter. Does not launch Unity or produce playable navigation.
use lre_original_dungeon::{entry::Factory,placement::{FactoryEcs,nav_build_inputs::FactoryNavSource},Experimentation};
use serde_json::{json,Value};use std::{path::Path,collections::{BTreeMap,BTreeSet},env};
fn read(p:&Path)->Value{serde_json::from_slice(&std::fs::read(p).unwrap()).unwrap()}
fn rec(path:&Path,seed:i32)->Value{
 std::fs::read_to_string(path).unwrap().lines().map(|l|serde_json::from_str::<Value>(l).unwrap()).find(|s|s["mapSeed"]==seed).unwrap()
}
fn main(){
 let root=Path::new(env!("CARGO_MANIFEST_DIR"));let assets=root.join("../assets");let file=assets.join("original-factory-dungen.json");
 let active=env::args().nth(1).as_deref()==Some("--active-floor");let full=active||env::args().nth(1).as_deref()==Some("--full");let mut requested=if full{BTreeSet::new()}else{env::args().skip(1).map(|a|a.parse::<usize>().unwrap()).collect::<BTreeSet<_>>()};
 assert!(full||!requested.is_empty()); let f=Factory::load(&file).unwrap();let e=Experimentation::load(&file,&assets.join("original-spawn-serialized.json")).unwrap();
 let p=f.first_main_path(&e.first_floor(139,true)).unwrap();let (_,layout)=f.checked_final_proxies(&p,&rec(&root.join("private/oracle/branch-pass.jsonl"),139),&rec(&root.join("private/oracle/final-pass.jsonl"),139)).unwrap();
 let w=FactoryEcs::from_verified_final_floor(&assets,&f,&p,&layout).unwrap();assert_eq!(w.certified_map_seed(),Some(139));let src=FactoryNavSource::load(&assets).unwrap();
 if full{requested=w.tiles.keys().map(|&id|w.source_slot(id).unwrap()).collect();}
 let authored=read(&assets.join("private-factory-fixtures/factory-nav-collect-sources.json"));let source=read(&assets.join("factory-first-tile-fixture/manifest.json"))["source_generation_origin"].clone();
 assert!(source["ancestry"].as_array().unwrap().iter().all(|n|n["localScale"]==json!({"x":1.,"y":1.,"z":1.})&&n["localRotation"]["w"]==1.0));let origin=source["world_position_unity"].clone();
 let cam=read(&root.join("private/seed139-inside-camera.json"));let mut witnesses=BTreeMap::new();witnesses.insert("startBody".to_string(),cam["bodyOrigin"].clone());
 let mask=if active{let receipt=read(&assets.join("private-factory-fixtures/seed139-active-prop-state.json"));
   for v in receipt["floorNodePoses"].as_array().unwrap(){witnesses.insert(format!("vent:{}:{}",v["slot"].as_u64().unwrap(),v["marker"].as_str().unwrap()),v["position"].clone());}
   Some(lre_original_dungeon::placement::prop_visibility::FloorActivity::from_source_replay(&receipt,&w).unwrap())
 }else{None};
 let mut rooms=vec![]; let mut count=0;
 for (&owner,r)in &w.tiles{
    let slot=w.source_slot(owner).unwrap();if !requested.contains(&slot){continue;}
    let g=match &mask{Some(mask)=>src.source_for_active_room(&assets,&w,owner,mask),None=>src.source_for_room(&assets,&w,owner)}.unwrap();let mut sets=vec![];
    for (renderer,mesh,layer,kind,vertices,faces) in g.diagnostic_sets(){count+=faces.len();sets.push(json!({"renderer":renderer,"mesh":mesh,"layer":layer,"kind":format!("{kind:?}"),"vertices":vertices,"faces":faces}));}
    let endpoint=r.doorway_world_position;witnesses.insert(format!("slot{slot}:door"),json!(endpoint));
    let ops=src.operations(&w,owner).unwrap();
    let boxes=ops.volumes.iter().map(|b|json!({"id":b.component,"kind":b.kind,"area":b.area,"center":b.center,"axes":b.axes,"half":b.half,"sourceControls":b.authored_conditionals,"requiresStationarity":b.requires_stationarity})).collect::<Vec<_>>();
    let links=ops.links.iter().map(|q|json!({"id":q.component,"from":q.from,"to":q.to,"bidirectional":q.bidirectional,"area":q.area,"costOverride":q.cost,"sourceControls":q.authored_conditionals})).collect::<Vec<_>>();
    rooms.push(json!({"applied_source_filters":{"world_boxes":boxes,"world_links":links,"source_modifiers":ops.source_mesh_modifiers},"slot":slot,"prefab":r.prefab,"sets":sets,"world_position":r.world_position,"local_rotation":r.local_rotation,"source_components":authored["templates"][&r.prefab]["nav_components"]}));
 }
 assert_eq!(rooms.len(),requested.len());let out=json!({"schema":1,"mapSeed":139,"profile":"reference-diagnostic-subset","geometryConvention":"Unity source vertices, native winding; source metres","fullBake":false,"origin":origin,"agentSettings":authored["original_project_settings"]["m_Settings"][0],"areaSettings":authored["original_project_settings"]["areas"],"witnesses":witnesses,"rooms":rooms,"input_triangles":count});
 let dest=root.join(if active{"../target/qa-crawler-world-20261228/seed139-active-nav-input.json"}else if full{"private/nav-bake/full139-input.json"}else{"private/nav-bake/reference-input.json"});let part=dest.with_extension("json.pending");std::fs::write(&part,serde_json::to_vec(&out).unwrap()).unwrap();
 let equal=dest.is_file()&&std::fs::read(&dest).unwrap()==std::fs::read(&part).unwrap();
 if equal{std::fs::remove_file(&part).unwrap();println!("unchanged source geometry: {} rooms / {count} triangles",requested.len());return;}
 if dest.exists(){let bak=root.join(format!("private/nav-bake/reference-input-{:?}.bak",std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis()));std::fs::copy(&dest,bak).unwrap();}
 std::fs::rename(part,dest).unwrap();println!("{} real rooms / {count} authorized input triangles",requested.len());
}

