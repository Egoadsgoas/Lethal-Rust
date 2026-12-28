use lre_factory_scrap_handoff::{BoundGeometry,Catalog};
use lre_original_dungeon::{entry::Factory,placement::{FactoryEcs,full_floor::manifest_for_room},Experimentation};
use serde_json::Value;use std::{path::Path,collections::{BTreeMap,BTreeSet}};
fn captures(p:&Path)->BTreeMap<i32,Value>{
    std::fs::read_to_string(p).unwrap().lines().map(|l|{let v:Value=serde_json::from_str(l).unwrap();(v["mapSeed"].as_i64().unwrap() as i32,v)}).collect()
}
#[test]
fn every_certified_floor_materializes_exact_marker_owners(){
 let root=Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();let a=root.join("assets");let file=a.join("original-factory-dungen.json");
 let f=Factory::load(&file).unwrap();let exp=Experimentation::load(&file,&a.join("original-spawn-serialized.json")).unwrap();
 let b=captures(&root.join("dungeon-port/private/oracle/branch-pass.jsonl"));let end=captures(&root.join("dungeon-port/private/oracle/final-pass.jsonl"));
 let flags=root.join("scrap-port/original-scrap-sources.json");let c=Catalog::load(&flags).unwrap();
 let raw:Value=serde_json::from_slice(&std::fs::read(flags).unwrap()).unwrap();
 let mut checked=(0,0,0,0,0);let mut blocked=Vec::new();let mut kinds=BTreeSet::new();
 for seed in [-4082,-3977,3,28,103,107,122,129,139,147,153]{
    let p=f.first_main_path(&exp.first_floor(seed,true)).unwrap();let (_,l)=f.checked_final_proxies(&p,&b[&seed],&end[&seed]).unwrap();
    let w=match FactoryEcs::from_verified_final_floor(&a,&f,&p,&l){Ok(w)=>w,Err(e)=>{eprintln!("BLOCKED {seed}: {e}");blocked.push((seed,e));continue;}};
    let geom=BoundGeometry::bind(&c,&w).unwrap();
    let (mut verified,mut pos_checks)=(0,0);
    for (&ent,t) in &w.tiles{
        kinds.insert(t.prefab.clone());
        let authored=raw["factory_tiles"].as_array().unwrap().iter().find(|r|r["prefab"]==t.prefab).unwrap();
        let markers=authored["markers"].as_array().unwrap();
        let mut file=None;
        if seed==139 && !markers.is_empty(){file=Some(serde_json::from_slice::<Value>(&std::fs::read(manifest_for_room(&a,&t.prefab).unwrap()).unwrap()).unwrap());}
        for m in markers{
            let bound=geom.resolve(ent,m["id"].as_str().unwrap()).unwrap();assert_eq!(bound.prefab,t.prefab);assert_eq!(m["game_object"],bound.game_object);
            assert_eq!(m["transform"],bound.transform);verified+=1;
            if let Some(data)=&file{
                let tf=data["source_tile_transform_nodes"].as_array().unwrap().iter().find(|n|n["source_transform_id"]==bound.transform).unwrap();
                let mat=&tf["matrix_tile_relative_unity_row_major"];let src:[f64;3]=std::array::from_fn(|i|mat[i][3].as_f64().unwrap());
                let rot=t.local_rotation;let norm=rot.iter().map(|v|v*v).sum::<f64>().sqrt();let [x,y,z,s]=rot.map(|n|n/norm);
                let rs=[[1.-2.*(y*y+z*z),2.*(x*y-s*z),2.*(x*z+s*y)],[2.*(x*y+s*z),1.-2.*(x*x+z*z),2.*(y*z-s*x)],[2.*(x*z-s*y),2.*(y*z+s*x),1.-2.*(x*x+y*y)]];
                for i in 0..3{let v=(t.world_position[i]+(0..3).map(|k|rs[i][k]*src[k]).sum::<f64>()) as f32;
                    assert!((v-bound.authored.world[i]).abs()<0.00005,"source marker transformation disagrees");}
                pos_checks+=1;
            }
        }
    }
    assert_eq!(geom.marker_count(),verified);assert_eq!(geom.mounted_rooms(),l.iter().count());assert!(geom.inspect_discovery(None).is_err());
    println!("seed {seed}: {} fitted room instances / {} physical shapes / {verified} real mounted marker instances / {pos_checks} independent pose checks",w.tiles.len(),w.collider_components.len());
    checked.0+=1;checked.1+=w.tiles.len();checked.2+=w.collider_components.len();checked.3+=verified;checked.4+=pos_checks;
 }
 println!("Totals floors/rooms/colliders/markers/cross-checked world poses: {checked:?}; {} unique geometry fixtures; noncompleted {blocked:?}",kinds.len());
 assert!(blocked.is_empty());assert_eq!(checked.1,654);assert!(checked.4>100);
}
