//! Source-bound QA planner for the outside half of a return, independent from interior proof.
use super::*;
#[test]
#[ignore="explicit local outdoor geometry"]
fn plan_factory_exit_to_ship_ladder() -> F<()> {
 use std::collections::{BinaryHeap,HashMap};use std::cmp::Reverse;
 let root=Path::new(env!("CARGO_MANIFEST_DIR")).parent().ok_or("no root")?;
 let mut w=Walk::new(Arc::new(Source::load(root)?))?;w.use_source_step=true;
 w.attach_outdoor(ShipCollision::load_experimentation(root.join("assets/experimentation-world-fixture/collision-manifest.json"))?)?;
 let inside=Path::new("target/qa-major-smart-20261228b/carry-final/earned-inventory-factory-roundtrip.json");
 let prev:Value=serde_json::from_slice(&std::fs::read(root.join(inside))?)?;let door=&prev["door_roundtrip"]["transitions"][1];
 check(door["inside"]==false&&door["destination"]=="level4:5053","no original exit spawn")?;
 w.apply_door_endpoint(serde_json::from_value(door["to_unity"].clone())?,None)?;for _ in 0..45{w.tick([0.;3])?}
 let dest:Value=serde_json::from_slice(&std::fs::read(root.join("ladder-port/target/catwalk-6896-to-moon.json"))?)?;
 let goal_root:Vec3=serde_json::from_value(dest["landed_body"].clone())?;let goal=add(goal_root,[0.,w.capsule_y,0.]);
 let start=w.center;let cell=0.56;let key=|p:Vec3|(((p[0]-start[0])/cell).round() as i32,((p[1]-start[1])*2.).round() as i32,((p[2]-start[2])/cell).round() as i32);
 let near=|p:Vec3|length(sub(p,goal));let sk=key(start);let mut open=BinaryHeap::from([Reverse((0,0,sk))]);let mut paths=HashMap::from([(sk,(start,0,None))]);let mut best=start;let mut steps=0;
 while let Some(Reverse((_,cost,k)))=open.pop(){let &(at,g,_)=&paths[&k];if g!=cost{continue}steps+=1;if near(at)<near(best){best=at}
 if near(at)<0.89{let mut p=k;let mut result=vec![];loop{let (v,_,prior)=paths[&p];result.push(sub(v,[0.,w.capsule_y,0.]));if let Some(prev)=prior{p=prev}else{break}}
 result.reverse();let out=root.join("target/qa-continuous-factory/exterior-physical-plan.json");std::fs::write(out,serde_json::to_vec(&result)?)?;eprintln!("real exterior reachable near ladder: {steps} expanded, {} nodes, {:.3}m from goal; planning only",result.len(),near(at));return Ok(())}
 if steps>110000{return Err(format!("exterior search budget exceeded: best {best:?}, {:.2}m",near(best)).into())}
 for stride in [1,2,3,4]{for (dx,dz) in [(1,0),(0,1),(-1,0),(0,-1),(1,1),(1,-1),(-1,1),(-1,-1)]{let x=start[0]+(k.0+dx*stride)as f32*cell;let z=start[2]+(k.2+dz*stride)as f32*cell;if !(-145.0..=23.).contains(&x)|| !(-90.0..=45.).contains(&z){continue}
 let d=[x-at[0],0.,z-at[2]];let dist=length(d);let dir=mul(d,1./dist);
 for lift in [0.03,0.44,1.05,1.65]{if stride>1 && lift<0.9{continue}let p=add(at,[0.,lift,0.]);let t=[x,p[1],z];
 if !w.outdoor_clear(p)?||!w.outdoor_clear(t)?||w.sweep_at(p,dir,dist)?.is_some(){continue}
 let Some(h)=w.sweep_at(t,DOWN,lift+12.0)?else{continue};if h.initial_penetration||h.collider_normal_world[1]<w.s.player.slope_limit_degrees.to_radians().cos(){continue}
 let dst=[x,t[1]-h.distance_m+0.016,z];if !w.outdoor_clear(dst)?{continue}let kk=key(dst);let new_cost=g+(dist*100.)as i32+(if lift>0.6{70}else{0});if paths.get(&kk).is_some_and(|(_,v,_)|*v<=new_cost){continue}
 paths.insert(kk,(dst,new_cost,Some(k)));open.push(Reverse((new_cost+(near(dst)*118.)as i32,new_cost,kk)));break}
 }}
 }
 Err(format!("exterior search exhausted at {steps} reachable; closest {best:?} {:.2}m; not proof of impossibility",near(best)).into())
}

// Check planner against actual fixed-step physics with source Apparatus burden, not interpolated positions.
#[test]
#[ignore="explicit local outdoor geometry"]
fn replay_factory_exit_to_ship_ladder() -> F<()> {
 let root=Path::new(env!("CARGO_MANIFEST_DIR")).parent().ok_or("no root")?;
 let mut w=Walk::new(Arc::new(Source::load(root)?))?;w.use_source_step=true;
 w.attach_outdoor(ShipCollision::load_experimentation(root.join("assets/experimentation-world-fixture/collision-manifest.json"))?)?;
 let prev:Value=serde_json::from_slice(&std::fs::read(root.join("target/qa-major-smart-20261228b/carry-final/earned-inventory-factory-roundtrip.json"))?)?;
 let door=&prev["door_roundtrip"]["transitions"][1]; w.apply_door_endpoint(serde_json::from_value(door["to_unity"].clone())?,None)?;
 let item:Value=serde_json::from_slice(&std::fs::read(root.join("assets/private-factory-fixtures/seed139-apparatus/manifest.json"))?)?;
 w.carried_extra=item["item"]["weight"].as_f64().unwrap() as f32-1.;
 w.local_hp=Some(local_health::LocalHealth::new(w.jump.meter)?);for _ in 0..45{w.tick([0.;3])?}
 let path:Vec<Vec3>=serde_json::from_slice(&std::fs::read(root.join("target/qa-continuous-factory/exterior-physical-plan.json"))?)?;
 let mut ticks=0;let mut directions=vec![]; let mut extremes=[0f32;2];
 for (i,&dst) in path.iter().enumerate(){if path.get(i+1).is_some_and(|p|p[1]<dst[1]-4.){continue}let(mut no,mut best,mut j,mut ok)=(0,f32::MAX,0,false);
 for _ in 0..420{let at=w.origin();let delta=[dst[0]-at[0],0.,dst[2]-at[2]];let d=length(delta);
 if d<0.14&&(at[1]-dst[1]).abs()<0.5{ok=true;break} if d<best-0.007{no=0;best=d}else{no+=1}
 let dir=if d>0.065{mul(delta,1./d)}else{[0.;3]};let jumping=no>=15&&j<3&&w.grounded&&w.begin_source_jump();if jumping{no=0;j+=1}
 w.tick(dir)?;directions.push((dir,jumping));ticks+=1;extremes[0]=extremes[0].min(at[1]);extremes[1]=extremes[1].max(at[1]);}
 if !ok{return Err(format!("blocked outdoor {i} at {:?}, target={dst:?}, floor {:?}, wall {:?}, ticks={ticks}",w.origin(),w.floor,w.wall).into())};}
 let p=root.join("target/qa-continuous-factory/exterior-tested-controls.json");std::fs::write(p,serde_json::to_vec(&directions)?)?;
 eprintln!("PHYSICAL OUTSIDE RETURN: {ticks} steps, body {:?}, min/max={extremes:?}",w.origin());Ok(())
}
