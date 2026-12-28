#![cfg(feature="first-placement")]
use std::path::Path;
use lre_original_dungeon::{entry::Factory,placement::{Entity,FactoryEcs,OriginalRoomFixture,SourceTile,StartRoomSource},Experimentation};
use serde_json::Value;
fn rec(root:&Path,file:&str,seed:i32)->Value{
    std::fs::read_to_string(root.join(file)).unwrap().lines().map(|l|serde_json::from_str::<Value>(l).unwrap()).find(|s|s["mapSeed"]==seed).unwrap()
}
#[test]
fn mount_both_true_stair_clones_on_different_startroom_doors(){
    let root=Path::new(env!("CARGO_MANIFEST_DIR"));let a=root.join("../assets");
    let file=a.join("original-factory-dungen.json");
    let f=Factory::load(&file).unwrap();let e=Experimentation::load(&file,&a.join("original-spawn-serialized.json")).unwrap();
    let plan=f.first_main_path(&e.first_floor(139,true)).unwrap();
    let (_,cert)=f.checked_final_proxies(&plan,&rec(root,"private/oracle/branch-pass.jsonl",139),&rec(root,"private/oracle/final-pass.jsonl",139)).unwrap();
    let head=SourceTile::load(&a.join("factory-first-tile-fixture/manifest.json"),&a.join("ship-collision-fixture/manifest.json")).unwrap();
    let start=StartRoomSource::load(&a.join("factory-start-room-fixture/manifest.json")).unwrap();
    let stair=OriginalRoomFixture::load(&a.join("factory-small-stair-tile-fixture/manifest.json"),&f).unwrap();
    let mut scene=FactoryEcs::default();assert!(scene.admit_verified_branch(&stair,&cert,20).is_err());
    let first=scene.admit_first(&head,&plan).unwrap();let second=scene.admit_second(&start,&f,&plan).unwrap();
    let main=scene.admit_next_room(&stair,&f,&plan).unwrap();
    let branch=scene.admit_verified_branch(&stair,&cert,20).unwrap();
    assert_eq!([first,second,main,branch].map(|x|scene.source_slot(x).unwrap()),[0,1,2,20]);
    assert!(scene.admit_verified_branch(&stair,&cert,20).is_err());
    assert!(scene.admit_verified_branch(&stair,&cert,3).is_err()); // actual main slot 3 is StairHoleTile :5297
    assert_eq!((scene.tiles.len(),scene.doorway_links().len(),scene.collider_components.len()),(4,3,75));
    assert_eq!(scene.query_build_count(),4,"incrementally admitted rooms must immediately be queryable");
    let physical=&scene.tiles;
    assert_ne!(physical[&main].world_position,physical[&branch].world_position);
    assert_eq!(physical[&main].main_path_depth,2);assert_eq!(physical[&branch].main_path_depth,1);
    let links=scene.doorway_links();assert_eq!(links[2].previous_entity,second);assert_eq!(links[2].next_entity,branch);
    assert_eq!(links[2].previous_door,"sharedassets3.assets:35874");assert_eq!(links[2].next_door,"sharedassets3.assets:37242");
    assert_ne!(links[1].previous_door,links[2].previous_door);
    let mut copies=std::collections::BTreeMap::<Entity,Vec<String>>::new();let mut triangles=0;
    for &(entity,point,dir) in scene.probe_rays(){
        let c=&scene.collider_components[&entity];if c.owner!=main && c.owner!=branch{continue;}
        let hit=scene.raycast_with_triggers(point,dir,0.2,u32::MAX,Some(entity),true).unwrap().unwrap();
        assert_eq!(hit.entity,entity);assert!((hit.distance_m-0.1).abs()<0.0004);
        assert_eq!(c.source,hit.original_collider);copies.entry(c.owner).or_default().push(c.source.clone());
        triangles+=c.triangle_count;
    }
    assert_eq!(copies[&main].len(),31);assert_eq!(copies[&main],copies[&branch]);assert_eq!(triangles,4826);
    let door_main=scene.tiles[&main].doorway_world_position;let door_branch=scene.tiles[&branch].doorway_world_position;
    let along=[(door_branch[0]-door_main[0]) as f32,0.,(door_branch[2]-door_main[2]) as f32];
    let span=(along[0].powi(2)+along[2].powi(2)).sqrt();let axis=along.map(|n|n/span);
    let divisions=64;let mut floors=Vec::new();
    for i in 0..=divisions{
        let d=-1.0+(span+2.0)*i as f32/divisions as f32;
        let eye=[door_main[0] as f32+axis[0]*d, door_main[1] as f32+1.,door_main[2] as f32+axis[2]*d];
        let h=scene.raycast(eye,[0.,-1.,0.],5.,scene.player_layers().unwrap(),None).unwrap();
        let data=h.map(|r|(scene.source_slot(scene.collider_components[&r.entity].owner).unwrap(),r.point[1],r.normal[1]));
        floors.push(data);
    }
    let series=floors.iter().map(|v|v.map(|p|p.0)).collect::<Vec<_>>();
    let mut owners=series.clone();owners.dedup();
    assert_eq!(owners,[Some(2),Some(1),Some(20)]);assert_eq!(floors.len(),65);
    let ship:Value=serde_json::from_slice(&std::fs::read(a.join("ship-collision-fixture/manifest.json")).unwrap()).unwrap();
    let cc=ship["separate_player_shapes"].as_array().unwrap().iter().find(|r|r["collider_id"]=="level3:4687").unwrap();
    assert_eq!(cc["type"],"CharacterController");assert_eq!(cc["layer"],3);
    let num=|key:&str|cc["fields"][key].as_f64().unwrap() as f32;
    let radius=num("m_Radius");let height=num("m_Height");
    let offset=cc["fields"]["m_Center"]["y"].as_f64().unwrap() as f32;
    let centers=(0..=divisions).map(|i|{
        let d=-1.0+(span+2.0)*i as f32/divisions as f32;
        [door_main[0] as f32+axis[0]*d,floors[i as usize].unwrap().1+offset,door_main[2] as f32+axis[2]*d]
    }).collect::<Vec<_>>();
    let mut obstruction=Vec::new();
    for (i,pair) in centers.windows(2).enumerate(){
        if let Some((entity,toi))=scene.first_player_capsule_contact(pair[0],pair[1],radius,height).unwrap(){
            obstruction.push((i,scene.collider_components[&entity].source.clone(),toi));}}
    let mut down=centers[0];down[1]-=1.;
    assert!(scene.first_player_capsule_contact(centers[0],down,radius,height).unwrap().is_some(),"positive downward sweep failed");
    assert!(obstruction.is_empty(),"source player-sized route obstructed: {obstruction:?}");
    println!("original character volume radius={radius} height={height}, {} clear of 64 sweeps; first blocker {:?}",64-obstruction.len(),obstruction.first());
    println!("physical floor diagnostic {span:.3}m between the socket positions; native floor owners along line extended 1m: {owners:?}; endpoints {:?} {:?}",floors[0],floors[divisions as usize]);
    if let Some(path)=std::env::var_os("LRE_FACTORY_PHYSICAL_RECEIPT"){
        let meshes=["assets/factory-first-tile-fixture/manifest.json","assets/factory-start-room-fixture/manifest.json",
                    "assets/factory-small-stair-tile-fixture/manifest.json","assets/factory-small-stair-tile-fixture/manifest.json"];
        let rooms=[first,second,main,branch].into_iter().zip(meshes).map(|(id,manifest)|{
            serde_json::json!({"sourceSlot":scene.source_slot(id).unwrap(),"sourceFixture":manifest,"entity":id,
                "original":&scene.tiles[&id],"nativeShapes":scene.collider_components.values().filter(|c|c.owner==id).count()})
        }).collect::<Vec<_>>();
        let receipt=serde_json::json!({"schema":1,"mapSeed":139,"dungeonSeed":plan.dungeon_seed,
          "source":"FactoryEcs fourth physical room, original graph and reference-checked poses",
          "scope":"private headless source mapping; not a runtime asset, renderer route or complete level",
          "rooms":rooms,"doorLinks":links,"verifiedCloneProbes":62,"cloneTriangles":triangles,
          "clearance":{"distanceMeters":span+2.,"floorSamples":floors.len(),"floorOwners":[2,1,20],"capsuleSource":"level3:4687","radius":radius,"height":height,"clearSweeps":64-obstruction.len(),"controlFloorHit":true},
          "firstMainSlotOutsideThisSlice":{"slot":3,"prefab":cert.room(3).unwrap().placement().prefab}});
        std::fs::write(path,serde_json::to_string_pretty(&receipt).unwrap()).unwrap();
    }
    println!("seed 139 physical slots [0,1,2,20]: 4 real room entities / 75 colliders / two distinct real SmallStairTile poses; 62 per-clone ray checks / {triangles} stair triangles. StartRoom paths {} -> {} and {} -> {}. This earlier four-room subset deliberately stops before :5297; full_floor covers the complete seed. Native NavMesh is not claimed.",links[1].previous_door,links[1].next_door,links[2].previous_door,links[2].next_door);
}
