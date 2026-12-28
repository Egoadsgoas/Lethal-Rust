#![cfg(feature="native-nav-approx")]
use lre_factory_scrap_handoff::{BoundGeometry,Catalog,native_round::NativeRound,native_nav::NativeApprox};
use lre_original_dungeon::{entry::Factory,placement::{FactoryEcs,prop_visibility::FloorActivity},Experimentation};
use lre_original_scrap_port::{Source,PlacementSource};
use serde_json::{Value,json};
use std::path::Path;
fn read(p:&Path)->Value{serde_json::from_slice(&std::fs::read(p).unwrap()).unwrap()}
fn row(p:&Path)->Value{std::fs::read_to_string(p).unwrap().lines().map(|l|serde_json::from_str::<Value>(l).unwrap()).find(|r|r["mapSeed"]==139).unwrap()}
#[test]
#[ignore="explicit read-only active local Recast and source floor evidence"]
fn genuine_seed139_native_supported_round(){
 let root=Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
 let a=root.join("assets");let file=a.join("original-factory-dungen.json");
 let f=Factory::load(&file).unwrap();let e=Experimentation::load(&file,&a.join("original-spawn-serialized.json")).unwrap();
 let p=f.first_main_path(&e.first_floor(139,true)).unwrap();let(_,layout)=f.checked_final_proxies(&p,&row(&root.join("dungeon-port/private/oracle/branch-pass.jsonl")),&row(&root.join("dungeon-port/private/oracle/final-pass.jsonl"))).unwrap();
 let mut w=FactoryEcs::from_verified_final_floor(&a,&f,&p,&layout).unwrap();
 let src=read(&a.join("private-factory-fixtures/seed139-active-prop-state.json"));
 let added=read(&a.join("private-factory-fixtures/seed139-postgen-collision.json"));
 let mask=FloorActivity::from_source_replay(&src,&w).unwrap();
 let cat=Catalog::load(&root.join("scrap-port/original-scrap-sources.json")).unwrap();
 let game=Source::load(&root.join("scrap-port/original-scrap-sources.json")).unwrap();
 let input=root.join("target/qa-crawler-world-20261228/seed139-active-nav-input.json");
 let reference=root.join("target/qa-native-scrap-nav-20261228/fresh-active-reference.json");
 {let g=BoundGeometry::bind(&cat,&w).unwrap();assert!(NativeApprox::bind(&a,&g,&mask,&input,&reference).is_err(),"pre-postgen collider layout must not pass");}
 let applied=w.apply_postgen_static(&src,&added,&mask).unwrap();
 assert_eq!(applied.preserved+applied.added.len(),1948);
 let g=BoundGeometry::bind(&cat,&w).unwrap();
 assert!(NativeApprox::bind(&a,&g,&mask,&input,&root.join("dungeon-port/private/nav-bake/full139-calibrated.json")).is_err());
 let provider=NativeApprox::bind(&a,&g,&mask,&input,&reference).unwrap();
 let round=NativeRound::from_generated_floor(&g,&mask,&game,"sharedassets3.assets:34528").unwrap();
 assert_eq!((round.markers().len(),round.direct_inputs(),round.nav_inputs(),round.prepared().spawned.len(),round.pending_nav()),(38,8,30,11,9));
 let observed=provider.inspect(&game,&round).unwrap();
 let mut ok=0;
 let inspect:Vec<_>=observed.into_iter().map(|(marker,v)|match v{
   Ok(w)=>{ok+=1;println!("PASS {} {}, candidate {:?}, support {:?} {}, checked {}",w.item,marker,w.baked_point,w.support,w.support_collider,w.candidates_checked);json!({"marker":marker,"supported":true,"witness":w})},
   Err(e)=>{println!("BLOCK {marker}: {e}");json!({"marker":marker,"supported":false,"error":e})}
 }).collect();
 let complete=provider.resolve_complete(&game,&round);
 let mut summary=json!({"passed_supported_placements":ok,"expected":11,"nativeApproximation":true,"unitySamplePositionVerified":false,"actualUnityNavMesh":false,"enemyRuntimeSpawnAllowed":false,"activePhysicalColliders":1948,"activeBakedPolygons":4594,"activeBakedTriangles":127833,"mapSeed":139,"inspected":inspect,
 "scope":"Real source & active mesh bind, independently baked Recast candidate, physical support and capsule clearance. Exact item extent fit and actor spawn not asserted."});
 match complete{
    Ok(c)=>{assert_eq!(ok,11);assert_eq!(c.placements.len(),11);assert_eq!(c.placements.iter().filter(|x|matches!(x.source,PlacementSource::NativeRecastSupportApprox)).count(),9);assert_eq!(c.placements.iter().map(|x|x.synchronized_scrap_value).sum::<i32>(),round.prepared().synchronized_value_total);for(a,b)in c.placements.iter().zip(&round.prepared().spawned){assert_eq!((&a.item,&a.prefab,&a.marker,a.roster_index,a.synchronized_scrap_value),(&b.item,&b.prefab,&b.marker,b.roster_index,b.synchronized_scrap_value));}
      summary["all_or_nothing_complete"]=json!(true);summary["placements"]=json!(c.placements);},
    Err(e)=>{assert_ne!(ok,11);summary["all_or_nothing_complete"]=json!(false);summary["blocked"]=json!(e);},
 }
 std::fs::write(root.join("target/qa-native-scrap-nav-20261228/native-supported-round.json"),serde_json::to_vec_pretty(&summary).unwrap()).unwrap();
 if ok!=11{panic!("only {ok}/11 physically supported, complete round blocked (see receipt)")}
}
