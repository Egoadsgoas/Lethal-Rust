//! Offline route diagnosis on the real seed-139 colliders and ordinary movement controller.
//! Starts at the measured inside entrance solely to isolate an interior leg. Not an end-to-end pass.
use super::*;

// Local-only path planner: keeps original capsule, slope, step offset, filters, and collisions.
// It may propose a path; only a subsequent real controller replay can validate it.
use crate::factory_walk_steering::corner;
fn plan_capsule(w:&Walk,target:Vec3,reference:&[Vec3])->F<Vec<Vec3>>{
 use std::collections::{BinaryHeap,HashMap};use std::cmp::Reverse;
 let world=w.indoor.as_ref().ok_or("no Factory")?;let cap=w.dims();let start=w.center;let offset=w.capsule_y;
 let cell=std::env::var("LRE_QA_FACTORY_WALK_CELL").ok().and_then(|s|s.parse::<f32>().ok()).unwrap_or(0.55).clamp(0.23,0.8);
 let step=w.s.player.step_offset;let walkable=w.s.player.slope_limit_degrees.to_radians().cos();
 type Key=(i32,i32,i32);let mut open=BinaryHeap::<Reverse<(i32,i32,Key)>>::new();
 struct Node{p:Vec3,g:i32,from:Option<Key>}
 let key=|p:Vec3|(((p[0]-start[0])/cell).round() as i32,((p[1]-start[1])*3.).round() as i32,((p[2]-start[2])/cell).round() as i32);
 let center_goal=add(target,[0.,offset,0.]);let startk=key(start);let near=|p:Vec3|length(sub(p,center_goal)); let mut best=start;let mut nodes=HashMap::<Key,Node>::new();
 nodes.insert(startk,Node{p:start,g:0,from:None});open.push(Reverse((0,0,startk)));
 let empty=|p:Vec3|->F<bool>{Ok(world.overlaps_player_capsule(p,cap.radius,cap.height,u32::MAX)?.is_empty())};
 let mut steps=0usize;
 while let Some(Reverse((_,g,k)))=open.pop(){let n=&nodes[&k];if g!=n.g{continue}let at=n.p;steps+=1;
 if near(at)<near(best){best=at}if near(at)<0.64{let mut p=k;let mut out=vec![];loop{let n=&nodes[&p];out.push(sub(n.p,[0.,offset,0.]));if let Some(prev)=n.from{p=prev}else{break}}out.reverse();eprintln!("planner reached within {:.2}m after {steps} expansions; {} waypoints",near(at),out.len());return Ok(out)}
 if steps>220000{return Err(format!("capsule search limit; nearest center={best:?}, remaining {:.2}m",near(best)).into())}
 for (dx,dz) in [(1,0),(0,1),(-1,0),(0,-1),(1,1),(1,-1),(-1,1),(-1,-1)]{
 let x=start[0]+(k.0+dx) as f32*cell;let z=start[2]+(k.2+dz) as f32*cell;
 // A navigation mesh may connect geometrically adjacent but closed generated sockets.
 // Do not constrain the physics search around that shortcut; search every real connected floor.
 let d=[x-at[0],0.,z-at[2]];let dist=length(d);let dir=mul(d,1./dist);
 for lift in [0.025,step*0.52,step+0.006,0.90,1.33]{let p=add(at,[0.,lift,0.]);let tip=[x,p[1],z];
 if !empty(p)?||!empty(tip)?{continue}
 if world.cast_player_capsule(p,dir,dist,cap.radius,cap.height,u32::MAX)?.is_some(){continue}
 let Some(h)=world.cast_player_capsule(tip,DOWN,lift+cell*1.25+0.05,cap.radius,cap.height,u32::MAX)? else{continue};
 if h.initial_intersection || h.collider_normal_world[1]<walkable{continue}
 let dest=[x,tip[1]-h.distance_m+0.015,z];
 if dest[1]-at[1]>lift+0.025 || !empty(dest)?{continue}let kk=key(dest);let ng=g+(dist*100.).round() as i32;
 if nodes.get(&kk).is_some_and(|n|n.g<=ng){continue}
 nodes.insert(kk,Node{p:dest,g:ng,from:Some(k)});let ff=ng+(near(dest)*108.) as i32;open.push(Reverse((ff,ng,kk)));break;}
 }}
 for i in [14usize,22,32,41,46,50,53,54,55,61,65,68,70,72,76,80,85,90,95,100,107,113,124,138,150,165]{if let Some(&v)=reference.get(i){let q=add(v,[0.,offset,0.]);let p=nodes.values().min_by(|a,b|length(sub(a.p,q)).total_cmp(&length(sub(b.p,q)))).unwrap().p; let delta=sub(q,p);let l=length(delta);let hit=if l>0.15 {world.cast_player_capsule(p,delta,l,cap.radius,cap.height,u32::MAX)?.map(|h|(h.owner_slot,h.original_collider,h.distance_m))}else{None};
 let h=world.raycast_with_triggers(add(q,[0.,0.4,0.]),DOWN,4.,world.player_layers().unwrap_or(u32::MAX),None,false)?; eprintln!("source wp {i}: desired={q:?}, closest={p:?}, err={:.3}m, blocker={hit:?}, support={:?}",length(sub(p,q)),h.map(|s|(s.original_collider,s.point,s.normal)));}}
 Err(format!("capsule graph exhausted: {steps} reachable; closest {best:?}, remaining {:.2}m; source step {step}, radius {}, height {}",near(best),cap.radius,cap.height).into())
}

#[test]
#[ignore="explicit local source geometry and CPU-intensive player route"]
fn walk_actual_factory_apparatus_interior() -> F<()> {
 let root=Path::new(env!("CARGO_MANIFEST_DIR")).parent().ok_or("no project")?;
 let f=factory_floor::CertifiedFloor::from_source_override(root,139)?;
 let mut w=Walk::new(Arc::new(Source::load(root)?))?;w.use_source_step=true;
 let read=|s:&str|->F<Value>{Ok(serde_json::from_slice(&std::fs::read(root.join(s))?)?)};
 let cam=read("dungeon-port/private/seed139-inside-camera.json")?;
 w.apply_door_endpoint(serde_json::from_value(cam["bodyOrigin"].clone())?,Some(f.geometry.clone()))?;
 for _ in 0..48{w.tick([0.;3])?}
 if std::env::var_os("LRE_QA_FACTORY_WALK_CROUCH").is_some(){w.stance_used=true;w.gait.crouching=true;for _ in 0..120{w.tick([0.;3])?}}
 let mut path:Vec<Vec3>=serde_json::from_value(read("dungeon-port/private/seed139-authenticated-player-walk.json")?)?;
 let override_path=std::env::var_os("LRE_QA_FACTORY_WALK_WAYPOINTS");
 if let Some(p)=override_path{path=serde_json::from_slice(&std::fs::read(p)?)?;}
 if std::env::var_os("LRE_QA_FACTORY_PLAN_CAPSULE").is_some(){
  let target=*path.last().ok_or("no goal")?;path=plan_capsule(&w,target,&path)?;
  std::fs::write(root.join("target/qa-continuous-factory/planned.json"),serde_json::to_vec(&path)?)?;
 }
 let run=|w:&mut Walk, path:&[Vec3],which:&str|->F<usize>{
 let mut ticks=0;let mut skip=0usize;for (i,&dst) in path.iter().enumerate(){if i<skip{continue}let mut quiet=0;let mut best=f32::MAX;let mut reached=false;let mut jumped=false;
 for _ in 0..500{
 let at=w.origin();let delta=[dst[0]-at[0],0.,dst[2]-at[2]];let d=length(delta);
 if d<0.115 && (at[1]-dst[1]).abs()<0.43 {reached=true;break} if d<best-0.007{best=d;quiet=0}else{quiet+=1}
 if quiet>=20&&!jumped&&w.grounded{jumped=w.begin_source_jump();quiet=0;} if quiet>=65{if let Some((n,seq))=corner(w,&path[i..]){for (dir,k,jump) in seq{if jump {check(w.begin_source_jump(),"planner selected unrepeatable jump")?}for _ in 0..k{w.tick(dir)?;ticks+=1;}}skip=i+n+1;reached=true;break}
 let dir=unit(delta)?;let h=w.sweep(dir,1.5)?;let floor=w.sweep(DOWN,0.2)?;let obs=h.map(|v|(v.id,v.distance_m,v.collider_normal_world,v.initial_penetration));
 return Err(format!("{which} waypoint {i}/{}; stable {quiet} ticks; body={at:?}, target={dst:?}, ray={obs:?}, support={:?}, ticks={ticks}, meters={:.3}",path.len(),floor.map(|c|c.id),w.meters).into())}
 w.tick(unit(delta)?)?;ticks+=1; }check(reached,"waypoint tick budget exceeded")?;
 }Ok(ticks)};
 let n=run(&mut w,&path,"outbound")?;let end=w.origin();
 let manifest=read("assets/private-factory-fixtures/seed139-apparatus/manifest.json")?;
 let obj:Vec3=serde_json::from_value(manifest["spawnPosition"].clone())?;
 let reach=length(sub(w.eye(),obj));check(reach < 3.0,&format!("route ended at door, not within interaction range, eye distance {reach:.2}"))?;
 // Use this item’s actual movement burden on the return (no fake ownership or sale).
 w.carried_extra=(manifest["item"]["weight"].as_f64().ok_or("no real item weight")? as f32-1.).clamp(0.,9.);
 path.reverse();let back=run(&mut w,&path,"inbound")?;
 eprintln!("PHYSICAL INTERIOR OUT AND BACK INPUT: {n} + {back} ticks; start/end {:?}, interact position {:?}, object {:?}; no native pickup or full-cycle claim",w.origin(),end,obj);Ok(())
}
