#![cfg(feature="first-placement")]
use lre_original_dungeon::{entry::Factory,placement::{FactoryEcs,full_floor::manifest_for_room},Experimentation};
use serde_json::{json,Value};use std::{path::Path,collections::{BTreeMap,BTreeSet}};
fn rec(path:&Path,seed:i32)->Value{
    std::fs::read_to_string(path).unwrap().lines().map(|l|serde_json::from_str::<Value>(l).unwrap()).find(|s|s["mapSeed"]==seed).unwrap()
}
#[test]
fn mount_all_final_room_geometry_from_private_fixtures(){
    let root=Path::new(env!("CARGO_MANIFEST_DIR"));let a=root.join("../assets");let file=a.join("original-factory-dungen.json");
    let f=Factory::load(&file).unwrap();let e=Experimentation::load(&file,&a.join("original-spawn-serialized.json")).unwrap();
    let seed=139;let p=f.first_main_path(&e.first_floor(seed,true)).unwrap();
    let (end,layout)=f.checked_final_proxies(&p,&rec(&root.join("private/oracle/branch-pass.jsonl"),seed),&rec(&root.join("private/oracle/final-pass.jsonl"),seed)).unwrap();
    assert_eq!(layout.map_seed(),139);let wrong=f.first_main_path(&e.first_floor(3,true)).unwrap();
    assert!(!layout.matches_plan(&wrong));
    assert!(matches!(FactoryEcs::from_verified_final_floor(&a,&f,&wrong,&layout),Err(e) if e.contains("different mission plan")));
    let mut stale=p.clone();stale.authored_length+=1;assert!(!layout.matches_plan(&stale));
    let world=FactoryEcs::from_verified_final_floor(&a,&f,&p,&layout).unwrap();
    assert_eq!(world.tiles.len(),71);assert_eq!(world.query_build_count(),1);assert_eq!(world.doorway_links().len(),end.connections.len());assert_eq!(end.overlap_links.len(),12);
    let mut orig_graph=BTreeSet::new();for d in &end.connections{orig_graph.insert((d.a,d.a_door.as_str(),d.b,d.b_door.as_str()));}
    let mut seen=BTreeSet::new();for d in world.doorway_links(){assert!(seen.insert((world.source_slot(d.previous_entity).unwrap(),d.previous_door.as_str(),world.source_slot(d.next_entity).unwrap(),d.next_door.as_str())));}
    assert_eq!(seen,orig_graph);
    let mut shape_reps=BTreeMap::new();let mut possible=BTreeMap::new();let mut room_rows=Vec::new();
    let aroot=a.canonicalize().unwrap();let mut prefabs=BTreeSet::new();let mut tris=0;let mut shape_count=0;let mut instances=0;
    for (&ent,t) in &world.tiles{
        let slot=world.source_slot(ent).unwrap();let expected=layout.room(slot).unwrap().placement();assert_eq!(expected.prefab,t.prefab);
        let path=manifest_for_room(&a,&t.prefab).unwrap();let rel=path.strip_prefix(&aroot).unwrap().to_string_lossy().replace('\\',"/");
        if !possible.contains_key(&t.prefab){let m:Value=serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();possible.insert(t.prefab.clone(),(m["original_colliders"].as_array().unwrap().len(),m["instances"].as_array().unwrap().len()));}
        let (num,renderers)=possible[&t.prefab];let owned=world.collider_components.values().filter(|x|x.owner==ent).count();assert_eq!(num,owned);
        if slot==3{assert!(t.prefab.ends_with(":5297"));assert_eq!(num,128);}
        let tr:usize=world.collider_components.values().filter(|x|x.owner==ent).map(|x|x.triangle_count).sum();
        prefabs.insert(t.prefab.clone());tris+=tr;shape_count+=num;instances+=renderers;
        room_rows.push(json!({"sourceSlot":slot,"sourceFixture":format!("assets/{rel}"),"original":t,"nativeShapes":owned,"sourceRenderers":renderers,"trianglesCollider":tr}));
    }
    assert_eq!(prefabs.len(),17);assert_eq!(shape_count,world.collider_components.len());assert_eq!(world.probe_rays().len(),shape_count);
    let mut hits=0;for &(id,from,dir) in world.probe_rays(){
        let c=&world.collider_components[&id];*shape_reps.entry(c.representation).or_insert(0usize)+=1;
        let h=world.raycast_with_triggers(from,dir,0.22,u32::MAX,Some(id),true).unwrap();
        if let Some(h)=h{assert_eq!(h.entity,id);assert_eq!(h.original_collider,c.source);hits+=1;}
    }
    println!("seed139: {} actual source room instances / {} prefab fixtures, {} doors ({} overlapping), {} physical shapes ({shape_reps:?}), {} collision triangles, {} enabled input mesh renderer instances (not rendered); per-shape ray hits {hits}/{shape_count}",world.tiles.len(),prefabs.len(),seen.len(),end.overlap_links.len(),shape_count,tris,instances);
    assert_eq!(hits,shape_count,"one or more source colliders failed their own geometry probe");
    if let Some(path)=std::env::var_os("LRE_FACTORY_FULL_RECEIPT"){
        std::fs::write(path,serde_json::to_string_pretty(&json!({"schema":1,"mapSeed":seed,"dungeonSeed":p.dungeon_seed,
        "scope":"complete headless original Factory tile geometry for this seed, not dynamic objects, NavMesh or complete game",
        "roomInstances":room_rows,"connections":&end.connections,"overlapConnections":&end.overlap_links,
        "nativeShapes":shape_count,"representations":shape_reps,"triangleInstancesCollider":tris,"enabledMeshRendererInputs":instances,
        "perShapeRays":hits,"affineHullPhysXParity":false,"liveUnityCompared":false})).unwrap()).unwrap();
    }
}
