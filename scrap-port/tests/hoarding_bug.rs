//! Source-bound identity and ownership regression. Contacts/path results are
//! injected deterministic observations, not a live spawned enemy/NavMesh claim.
use lre_original_scrap_port::{Source,Placed,PlacementSource};
use lre_original_scrap_port::hoarding_bug::*;
use std::path::Path;
fn id(x:u64)->EntityId{EntityId::new(x).unwrap()}
fn inputs()->(Source,BugSource){
 let here=Path::new(env!("CARGO_MANIFEST_DIR"));
 (Source::load(&here.join("original-scrap-sources.json")).unwrap(),BugSource::load(here.parent().unwrap()).unwrap())
}
fn bg(n:u64,anchor:u64)->BugAdmission{
 BugAdmission{entity:id(n),generation:139,actually_spawned:true,runtime_navigation_ready:true,
 nest:Nest{anchor:id(anchor),position:[-10.,-220.,75.]},nest_observed:true,nest_in_ship_room:false}
}
fn add_bug(w:&mut HoardingLedger<'_>,src:&BugSource,n:u64){w.admit_bug(src,&src.enemy_type,bg(n,900+n)).unwrap()}
fn contact(w:&HoardingLedger<'_>,actor:u64,item:u64)->Contact{
 Contact{generation:139,actor:id(actor),item:id(item),expected_revision:w.item(id(item)).unwrap().revision,physically_confirmed:true}
}
/// Test uses actual Experimentation Item roster and GrabbableObject bindings.
/// Fixture positions model caller observations, and instance IDs are test identities.
fn admit(w:&mut HoardingLedger<'_>,src:&Source,n:u64,name:&str,ship:bool){
 let item=src.items.iter().find(|i|i.name==name).unwrap();
 let l=src.levels.iter().find(|r|r.scene=="Experimentation"||r.name.contains("Experimentation")).unwrap();
 let slot=l.roster.iter().position(|v|v.item.as_deref()==Some(&item.id))
   .or_else(||src.levels.iter().find_map(|r|r.roster.iter().position(|v|v.item.as_deref()==Some(&item.id)))).unwrap();
 let level=if l.roster.get(slot).and_then(|r|r.item.as_deref())==Some(&item.id){l}else{src.levels.iter().find(|r|r.roster.get(slot).and_then(|r|r.item.as_deref())==Some(&item.id)).unwrap()};
 let marker=&src.experiment_prefix.enabled_authored_markers_in_fixture_order[0];
 let row=Placed{roster_index:slot,item:item.id.clone(),prefab:item.root_grabbable.root.clone(),marker:marker.id.clone(),
 world:marker.world,source:PlacementSource::Marker,individual_initial_scrap_value:item.min_value,synchronized_scrap_value:item.min_value};
 let bound=src.bind_drop(&level.id,&row).unwrap();
 assert_eq!(bound.config_ref,item.id);assert_eq!(bound.prefab,item.root_grabbable.root);
 w.admit_scrap(ObservedScrap{id:id(n),item_config:bound.config_ref,prefab_root:bound.prefab,scrap_value:row.synchronized_scrap_value,position:row.world,in_ship_room:ship,generation:139}).unwrap();
 assert!(std::ptr::eq(w.item(id(n)).unwrap().item,item));
}
#[test]
fn actual_hoarder_source_and_admission_gates(){
 let(src,cfg)=inputs();assert_eq!(cfg.enemy_type,"sharedassets1.assets:17490");assert_eq!(cfg.prefab,"sharedassets1.assets:3110");assert_eq!(cfg.ai,"sharedassets1.assets:17724");assert_eq!(cfg.power_level,1.);assert_eq!(cfg.max_count,10);assert_eq!(cfg.diversity_power_level,1);assert_eq!(cfg.chase_animator_parameter,"Chase");
 let mut w=HoardingLedger::new(&src,139).unwrap();
 let mut a=bg(10,100);
 a.runtime_navigation_ready=false;assert!(w.admit_bug(&cfg,&cfg.enemy_type,a).is_err());
 a.runtime_navigation_ready=true;a.actually_spawned=false;assert!(w.admit_bug(&cfg,&cfg.enemy_type,a).is_err());
 a.actually_spawned=true;a.nest_in_ship_room=true;assert!(w.admit_bug(&cfg,&cfg.enemy_type,a).is_err());
 a.nest_in_ship_room=false;assert!(w.admit_bug(&cfg,"wrong source",a).is_err());
 assert_eq!(w.state(id(10)),None);w.admit_bug(&cfg,&cfg.enemy_type,a).unwrap();assert_eq!(w.state(id(10)),Some(State::Searching));
}
#[test]
fn ship_unknown_nav_and_exact_identity_rejected(){
 let(src,cfg)=inputs();let mut w=HoardingLedger::new(&src,139).unwrap();add_bug(&mut w,&cfg,10);
 admit(&mut w,&src,1,"Airhorn",true);admit(&mut w,&src,2,"Large axle",false);
 let obs=w.item(id(2)).unwrap();let bad=ObservedScrap{id:id(3),item_config:&obs.item.id,prefab_root:&src.items.iter().find(|i|i.name=="Airhorn").unwrap().root_grabbable.root,scrap_value:obs.value,position:[0.;3],in_ship_room:false,generation:139};
 assert!(w.admit_scrap(bad).is_err());assert!(w.item(id(3)).is_none());
 assert_eq!(w.choose(id(10),|i,_|{assert_eq!(i,id(2));Route::Unobserved}).unwrap(),Destination::None);
 let dest=w.choose(id(10),|i,_|{assert_eq!(i,id(2));Route::Reachable{cost:5.0}}).unwrap();
 assert!(matches!(dest,Destination::Loot{item,..} if item==id(2)));
 let c=contact(&w,10,2);let p=match w.item(id(2)).unwrap().location{Location::Loose{position,..}=>position,_=>unreachable!()};
 w.observe_loose_position(id(2),c.expected_revision,139,p,true).unwrap();assert!(w.enemy_pickup(c).is_err());assert_eq!(w.choose(id(10),|_,_|panic!("ship objects aren't candidates")).unwrap(),Destination::None);
}
#[test]
fn same_race_actor_nest_and_theft_without_value_or_identity_duplication(){
 let(src,cfg)=inputs();let mut w=HoardingLedger::new(&src,139).unwrap();add_bug(&mut w,&cfg,10);add_bug(&mut w,&cfg,11);
 // Distinct live identities sharing one true config; no catalogue-ID aliasing.
 admit(&mut w,&src,1,"Large axle",false);admit(&mut w,&src,2,"Large axle",false);
 let before=w.live_loot_value();
 for b in [10,11]{assert!(matches!(w.choose(id(b),|_,_|Route::Reachable{cost:7.}).unwrap(),Destination::Loot{item,..} if item==id(1)));}
 let b1=contact(&w,10,1);let b2=contact(&w,11,1);let player=contact(&w,200,1);
 let mut invalid=b1;invalid.physically_confirmed=false;assert!(w.enemy_pickup(invalid).is_err());assert_eq!(w.item(id(1)).unwrap().revision,0);
 w.enemy_pickup(b1).unwrap();
 assert_eq!(w.item(id(1)).unwrap().held_by_enemy,Some(id(10)));assert_eq!(w.item(id(1)).unwrap().held_by_player,None);
 assert!(w.enemy_pickup(b2).is_err());assert!(w.player_pickup(player).is_err());assert_eq!(w.live_loot_value(),before);
 assert_eq!(w.choose(id(10),|_,_|Route::Unobserved).unwrap(),Destination::None);assert_eq!(w.state(id(10)),Some(State::Returning(id(1))));
 let dest=w.choose(id(10),|_,_|Route::Reachable{cost:3.}).unwrap();assert_eq!(dest,Destination::Nest(bg(10,910).nest));
 let mut n=NestArrival{generation:139,enemy:id(10),item:id(1),expected_revision:1,anchor:id(99999),physically_confirmed:true,grounded_drop_position:bg(10,910).nest.position};
 assert!(w.deposit(n).is_err());assert_eq!(w.item(id(1)).unwrap().held_by_enemy,Some(id(10)));
 n.anchor=id(910);n.physically_confirmed=false;assert!(w.deposit(n).is_err());n.physically_confirmed=true;w.deposit(n).unwrap();
 let after=w.item(id(1)).unwrap();assert_eq!(after.revision,2);assert_eq!(after.claimed_by,Some(id(10)));assert_eq!(after.held_by_enemy,None);assert!(matches!(after.location,Location::Nest{owner,..} if owner==id(10)));
 // Unrelated bug observes another candidate before the theft. The nest owner,
 // not all enemies, receives the atomic anger edge.
 assert!(matches!(w.choose(id(11),|_,_|Route::Reachable{cost:2.}).unwrap(),Destination::Loot{item,..} if item==id(2)));
 let stolen=w.player_pickup(contact(&w,200,1)).unwrap();assert_eq!(stolen.angered,vec![id(10)]);
 assert_eq!(w.choose(id(10),|_,_|panic!("anger has actual player target")).unwrap(),Destination::Player(id(200)));
 assert_eq!(w.item(id(1)).unwrap().held_by_player,Some(id(200)));assert_eq!(w.item(id(1)).unwrap().held_by_enemy,None);
 assert_eq!(w.item(id(2)).unwrap().claimed_by,None);
 assert!(w.player_pickup(contact(&w,201,1)).is_err());
 assert!(w.clear_anger(id(10),id(200),140,true).is_err());assert!(w.clear_anger(id(10),id(200),139,false).is_err());
 w.player_drop(contact(&w,200,1),n.grounded_drop_position,false).unwrap();
 w.clear_anger(id(10),id(200),139,true).unwrap();
 assert!(matches!(w.choose(id(10),|i,_|Route::Reachable{cost:i.get() as f32}).unwrap(),Destination::Loot{item,..} if item==id(1)));
 w.enemy_pickup(contact(&w,10,1)).unwrap();
 assert!(w.remove_bug(id(10),139,true,None).is_err());assert_eq!(w.item(id(1)).unwrap().held_by_enemy,Some(id(10)));
 w.remove_bug(id(10),139,true,Some(n.grounded_drop_position)).unwrap();
 let after=w.item(id(1)).unwrap();assert_eq!(after.claimed_by,None);assert_eq!(after.held_by_enemy,None);assert_eq!(after.held_by_player,None);assert_eq!(w.live_loot_value(),before);
}
#[test]
fn approaching_bug_gets_angry_if_real_target_picked_first(){
 let(src,cfg)=inputs();let mut w=HoardingLedger::new(&src,139).unwrap();add_bug(&mut w,&cfg,10);admit(&mut w,&src,1,"Airhorn",false);
 w.choose(id(10),|_,_|Route::Reachable{cost:1.0}).unwrap();
 let enemy=contact(&w,10,1);let p=w.player_pickup(contact(&w,99,1)).unwrap();assert_eq!(p.angered,vec![id(10)]);assert!(w.enemy_pickup(enemy).is_err());assert_eq!(w.item(id(1)).unwrap().held_by_player,Some(id(99)));assert_eq!(w.state(id(10)),Some(State::Angry(id(99))));
}
