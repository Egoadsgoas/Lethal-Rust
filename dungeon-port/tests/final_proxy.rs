#![cfg(feature="entry-oracle")]
use lre_original_dungeon::{entry::Factory,Experimentation};
use serde_json::Value;
use std::{collections::{BTreeMap,BTreeSet},path::Path};
fn inputs(p:&Path)->BTreeMap<i32,Value> {
    let source=std::fs::read_to_string(p).expect("run verify-branch-pass.ps1, then verify-final-proxy.ps1");
    let mut m=BTreeMap::new();
    for row in source.lines(){let v:Value=serde_json::from_str(row).unwrap();let key=v["mapSeed"].as_i64().unwrap() as i32;assert!(m.insert(key,v).is_none());}m
}
#[test]
fn original_pruning_socket_closure_and_rng(){
 let root=Path::new(env!("CARGO_MANIFEST_DIR"));
 let asset=root.join("../assets/original-factory-dungen.json");
 let f=Factory::load(&asset).unwrap();
 let exp=Experimentation::load(&asset,&root.join("../assets/original-spawn-serialized.json")).unwrap();
 let branch=inputs(&root.join("private/oracle/branch-pass.jsonl"));let end=inputs(&root.join("private/oracle/final-pass.jsonl"));
 assert_eq!(branch.keys().collect::<Vec<_>>(),end.keys().collect::<Vec<_>>());assert_eq!(end.len(),15);
 let mut count=0;let mut pruned=0;let mut surviving=0;let mut linked=0;let mut ids=BTreeSet::new();
 for (seed,ref_end) in &end{
     let p=f.first_main_path(&exp.first_floor(*seed,true)).unwrap();
     match f.checked_final_proxies(&p,&branch[seed],ref_end) {
        Ok((trace,rooms))=>{
            assert!(ids.insert(*seed));let n=rooms.iter().count();assert_eq!(n,trace.survivors.len());
            println!("seed {seed}: {n} surviving proxies; {} original removals, {} overlap links",trace.removed.len(),trace.overlap_links.len());
            surviving+=n;count+=1;pruned+=trace.removed.len();linked+=trace.overlap_links.len();
            if *seed==3{
                let mut tampered=ref_end.clone();tampered["end"]["survivors"][0]=99.into();
                assert!(f.checked_final_proxies(&p,&branch[seed],&tampered).err().unwrap().contains("survivors"));
            }
        },
        Err(e)=>{assert!([42,60,83,189].contains(seed)&&e.starts_with("unverified branch"),"seed {seed}: {e}");
            println!("seed {seed}: previous phase blocked: {e}");
            let cv=&ref_end["contact"];let req=cv["request"].as_u64().unwrap() as usize;
            let ca=cv["attempts"].as_array().unwrap();let mut inspected=false;
            f.branch_pass_observe(&p,|i,x,places|{
                if i!=req{return;} inspected=true;
                for (j,(r,s)) in x.attempts.iter().zip(ca).enumerate(){
                    assert_eq!(s["pair"]["prefab"],r.pair.prefab);
                    assert_eq!(s["pair"]["nextDoor"],r.pair.next_door);assert_eq!(s["pair"]["previousDoor"],r.pair.previous_door);
                    let pos=s["positionLocalToRoot"].as_array().unwrap();
                    let delta=(0..3).map(|k|(f64::from(r.position_local_to_root[k])-pos[k].as_f64().unwrap()).abs()).fold(0.,f64::max);
                    let mismatch=r.collision_with_slot.is_some()!=s["collided"].as_bool().unwrap();
                    if mismatch || j+1==ca.len().min(x.attempts.len()){
                       let parent=branch[seed]["requests"][req]["parent"].as_u64().unwrap() as usize;
                       let (other,margin)=places.iter().map(|t|{
                           let overlap=r.proxy_bounds.native_axis_overlap(t.proxy_bounds);
                           (t.slot,overlap.into_iter().fold(f32::INFINITY,f32::min)-if t.slot==parent{0.01}else{0.})
                       }).max_by(|a,b|a.1.total_cmp(&b.1)).unwrap();
                       println!("  contact request {req} candidate {j}, prefab {}, doors {} / {}, pos component delta {delta:.9} m; Rust blocked {:?}, C# adapter blocked {}; nearest decision room {other} margin {margin:.9} m",r.pair.prefab,r.pair.previous_door,r.pair.next_door,r.collision_with_slot,s["collided"]);
                    }
                }
            }).unwrap();assert!(inspected);}
     }
 }
 println!("original pre-instantiation end: {count} matched, {surviving} survivors, {pruned} pruned, {linked} overlapping-door connections");
 assert!(count>=11 && pruned>0 && linked>0);
}
