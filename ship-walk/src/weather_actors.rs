//! Bridge from ordinary mission owner to the weather state, using only live registry IDs and
//! actual local colliders. Weather presentation is an explicit capability: no invisible damage
//! if the renderer has not implemented/acknowledged lightning and meteors.
use super::*;
use crate::{weather_live as w,apparatus_live as a};
#[derive(Default)]pub(super) struct Runtime{
 source:Option<w::Source>,visit:Option<(String,i32)>,selected:Option<w::ChosenMoon>,data_error:Option<String>,
 storm:Option<w::Storm>,meteor:Option<w::MeteorShower>,nodes:Vec<Vec3>,entrance:Option<Vec3>,
 lightning_ready:bool,approved_dropped_actor:Option<(u64,Vec3)>,meteor_ready:bool,charge:Option<(u64,Vec3,f32)>,held_pose:Option<(u64,Vec3,f32)>,events:std::collections::VecDeque<w::Event>,local_hits:u32,
}
struct Outdoor<'a>(&'a Walk);
impl w::World for Outdoor<'_>{
 fn cast(&self,from:Vec3,to:Vec3,mask:u32)->Result<Option<w::GroundHit>,String>{
  let d=sub(to,from);let reach=length(d);if !reach.is_finite()||reach<=1e-6{return Ok(None)}
  let f=CollisionFilter{layer_mask:mask,triggers:TriggerPolicy::Exclude,..Default::default()};
  let a=self.0.s.world.raycast(from,d,reach,f).map_err(|e|e.to_string())?;
  let b=if let Some((world,_))=&self.0.outdoor{world.raycast(from,d,reach,f).map_err(|e|e.to_string())?}else{None};
  let hit=match (a,b){(Some(a),Some(b))=>Some(if a.distance_m<b.distance_m{a}else{b}),(a,b)=>a.or(b)};
  Ok(hit.map(|h|w::GroundHit{world:h.world_point}))
 }
}
fn admitted_actor<'a>(actors:&[w::ConductiveActor<'a>],approval:Option<(u64,Vec3)>)->Option<w::ConductiveActor<'a>>{
 let (id,pose)=approval?;actors.iter().copied().find(|a|a.id==id&&a.item=="sharedassets1.assets:17515"&&!a.held&&a.zone==w::Zone::Outdoor&&length(sub(a.position,pose))<=0.3)
}
impl Runtime{
 fn reset_visit(&mut self){let source=self.source.take();*self=Self{source,..Default::default()};}
 pub(super) fn select(&mut self,prepared_root:&Path,scene:&str,asset:&str,seed:i32,days:i32,global:f32)->F<()>{
  if self.visit.as_ref().is_some_and(|(s,i)|s==scene&&*i==seed){return Ok(())}
  self.reset_visit();
  if self.source.is_none(){
   match w::Source::load(prepared_root){Ok(source)=>self.source=Some(source),Err(e)=>{
     eprintln!("Weather simulation unavailable: {e}");self.data_error=Some(e);self.visit=Some((scene.into(),seed));return Ok(())
   }}
  }
  let source=self.source.as_ref().unwrap();
  // First-day protection and route weather choice use the same verified map seed.
  let Some(selected)=source.planet_weathers(seed,days,1,0)?.into_iter().find(|m|m.source==asset) else{return Ok(())};
  let Ok(nodes)=source.nodes(scene) else{return Ok(())};
  self.entrance=source.entrance(scene).ok();self.nodes=nodes;
  self.storm=if selected.kind==w::STORM as i8{selected.intensity.map(|x|w::Storm::begin(seed,global,x)).transpose()?}else{None};
  self.meteor=Some(w::MeteorShower::day(source,seed));self.visit=Some((scene.into(),seed));self.selected=Some(selected);Ok(())
 }
 fn tick(&mut self,walk:&mut Walk,actors:&[w::ConductiveActor<'_>],p:w::Player,global:f32,normalized:f32,ship:Vec3,dt:f32)->F<()>{
  let Some(source)=self.source.as_ref()else{return Ok(())};let world=Outdoor(walk);
  let mut out=vec![];
  // A fresh rendered dropped actor pose is the admission witness, not a global permission
  // for unrelated scenery, unrendered inventory or an object picked up this same tick.
  let admitted=admitted_actor(actors,self.approved_dropped_actor);
  let ready=self.lightning_ready&&admitted.is_some();
  if let Some(s)=self.storm.as_mut(){
   let rows=admitted.as_slice();
   let mut events=s.tick(source,dt,global,&world,&[],rows,p,ready)?;
   // No stock scenic bolts and no roof-intercept impact ever admitted as actor damage.
   let matched=admitted.is_some_and(|a|events.iter().any(|e|matches!(e,w::Event::Bolt{target:Some(id),dest,..} if *id==a.id&&length(sub(*dest,a.position))<=0.85)));
   if !matched{events.retain(|e|!matches!(e,w::Event::Bolt{..}|w::Event::Impact(w::Impact{hazard:w::Hazard::Lightning,..}))); }
   out.extend(events);
  }
  if let (Some(m),Some(e))=(self.meteor.as_mut(),self.entrance){out.extend(m.tick(source,normalized,dt,&world,&self.nodes,ship,e,self.meteor_ready)?);}
  self.charge=self.storm.as_ref().and_then(|s|s.target()).and_then(|(id,remaining,warned)|warned.then(||admitted.filter(|a|a.id==id).map(|a|(id,a.position,remaining))).flatten());
  let mut impacts=vec![];
  for e in out{
   if let w::Event::Impact(i)=e{if match i.hazard{w::Hazard::Lightning=>ready,w::Hazard::Meteor=>self.meteor_ready}{let effect=w::blast_contact(&world,i,p)?;if effect!=w::BlastContact::None{impacts.push((i,effect));}}}
   // Do not discard transition events due to multiple simulation ticks per present; pose samples
   // may be coalesced by a future presenter. Bounded queue cannot silently grant extra damage.
   if self.events.len()==2048{self.events.pop_front();}
   self.events.push_back(e);
  }
  for (i,e) in impacts{
   let Some(h)=walk.local_hp.as_mut()else{continue};let before=h.hits;let killed=h.weather_blast(i,e,walk.jump.meter)?;
   if h.state.is_dead||killed{walk.jump.jumping=false;walk.gait.walking=false;walk.gait.sprinting=false;walk.old_fall=0.;walk.force=[0.;3];}
   walk.jump.meter=h.state.sprint_meter;if h.hits!=before{self.local_hits=self.local_hits.saturating_add(1);}
  }
  Ok(())
 }
}
impl LiveShip{
 /// Set only after the actual weather meshes/effects counterpart is bound for the currently
 /// landed scene. No default on startup, never infer from a flag in a save.
 pub fn ack_weather_lightning_actor(&mut self,scene:&str,actor:Option<(u64,Vec3)>)->bool{
  let valid=self.weather.source.is_some()&&self.weather.visit.as_ref().is_some_and(|(s,_)|s==scene)&&self.landed_scene();
  self.weather.approved_dropped_actor=actor.filter(|(id,pose)|valid&&*id>0&&pose.iter().all(|v|v.is_finite()));
  self.weather.lightning_ready=self.weather.approved_dropped_actor.is_some();self.weather.meteor_ready=false;
  self.weather.lightning_ready
 }
 /// A held prop's strike origin must come from the current real item holder transform, not the
 /// camera or player's approximate center. A missing/stale pose is explicitly excluded.
 pub fn observe_weather_held_pose(&mut self,instance:u64,position:Vec3)->bool{
  if self.apparatus.selected().is_some_and(|s|s.0==instance)&&position.iter().all(|x|x.is_finite())&&length(sub(self.walking.center,position))<4.{
   self.weather.held_pose=Some((instance,position,0.));true
  }else{self.weather.held_pose=None;false}
 }
 pub fn weather_visit(&self)->Option<(&str,i32)>{self.weather.visit.as_ref().map(|(s,i)|(s.as_str(),*i))}
 pub fn weather_charge(&self)->Option<(u64,Vec3,f32)>{self.weather.charge}
 pub fn weather_events(&mut self)->Vec<w::Event>{self.weather.events.drain(..).collect()}
 pub fn weather_receipt(&self)->Value{
  json!({"availability":if self.weather.data_error.is_some(){"missing-or-invalid-local-data"}else if self.weather.source.is_some(){"verified-local-data"}else{"inactive"},"data_error":self.weather.data_error,"visit":self.weather.visit,"weatherKind":self.weather.selected.as_ref().map(|m|m.kind),
   "sourceLevel":self.weather.selected.as_ref().map(|m|&m.source),"storm":self.weather.storm.as_ref().map(|s|s.target()),
   "scheduledMeteorTime":self.weather.meteor.as_ref().and_then(|m|m.start_time()),"meteorActive":self.weather.meteor.as_ref().is_some_and(|m|m.active()),
   "lightningPresentationReady":self.weather.lightning_ready,"approvedDroppedActor":self.weather.approved_dropped_actor,"meteorPresentationReady":self.weather.meteor_ready,"authoritativeLocalContacts":self.weather.local_hits,"stockMeteorite":false,"meteoriteExtensionEnabled":false})
 }
 pub(super) fn tick_weather(&mut self,dt:f32)->F<()>{
  let Some(seed)=self.main_entrance.as_ref().and_then(|e|e.override_seed)else{return Ok(())};
  let Some(dest)=self.present_destination().cloned()else{return Ok(())};
  let landed=self.landed_scene();
  let TerminalMode::Mission(m)=&self.session else{return Ok(())};
  let crew=m.session.crew();if !landed||crew.leaving||crew.in_ship_phase||dest.serialized_scene=="level7"{self.weather.reset_visit();return Ok(())}
  let clock=m.session.clock();let days=m.session.quota().days_left;
  self.weather.select(m.prepared_root(),&dest.serialized_scene,&dest.level_asset_ref,seed,days,clock.global)?;
  let inside=self.walking.indoor.is_some();let pzone=if inside{w::Zone::Factory}else if self.ship_presence.1{w::Zone::Ship}else{w::Zone::Outdoor};
  let root=self.walking.origin();let d=self.walking.dims();let p=w::Player{root,center:self.walking.center,radius:d.radius,height:d.height,alive:!self.local_player_dead(),zone:pzone};
  let bounds=self.walking.s.world.world_bounds("level3:4288");
  let zone=|inside:bool,p:Vec3|if inside{w::Zone::Factory}else if bounds.is_some_and(|[lo,hi]|(0..3).all(|i|lo[i]<=p[i]&&p[i]<=hi[i])){w::Zone::Ship}else{w::Zone::Outdoor};
  let mut actors=vec![];
  for item in m.supply.placements(){let p=item.world_position.map(|x|x as f32);actors.push(w::ConductiveActor{id:item.instance_id,item:item.item_asset_ref,position:p,held:false,zone:zone(item.inside_factory,p)});}
  if let Some((id,pos,age))=self.weather.held_pose.take(){if age+dt<=0.1{self.weather.held_pose=Some((id,pos,age+dt));}}
  let pose=self.weather.held_pose;
  for item in self.apparatus.frames(a::Side::Moon){
   let (position,z,held)=match item.pose{a::ApparatusPose::World{position,..}=>(position,zone(false,position),false),
    a::ApparatusPose::LocalItemHolder=>{let Some((_,pos,_))=pose.filter(|(id,_,_)|*id==item.instance_id)else{continue};(pos,pzone,true)}};
   actors.push(w::ConductiveActor{id:item.instance_id,item:"sharedassets1.assets:17515",position,zone:z,held});
  }
  self.weather.tick(&mut self.walking,&actors,p,clock.global,clock.normalized,m.hull_landed_position,dt)
 }
}
#[cfg(test)]mod actual_actor{
 use super::*;
 #[test]#[ignore="requires explicit LRE_QA_FIXTURE_ROOT with local data"]fn loose_stock_apparatus_is_a_real_struck_actor_not_a_string_label()->F<()>{
  let root=Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
  let mut s=LiveShip::load_mission(&root)?;
  s.walking.attach_outdoor(ShipCollision::load_experimentation(root.join("assets/experimentation-world-fixture/collision-manifest.json"))?)?;
  // Physical test setup outside the ship. A true outdoor surface from the native world fixes
  // both the placed actor and the player's supporting position. This is not a played round.
  let mut at=None;for z in [-42.,-35.,-15.,0.,15.,-55.,-65.] {for x in [-80.,-67.,-50.,-30.,-10.,10.,25.] {
   let f=CollisionFilter{layer_mask:1107298561,triggers:TriggerPolicy::Exclude,..Default::default()};
   if let Some(h)=s.walking.outdoor.as_ref().unwrap().0.raycast([x,56.,z],DOWN,100.,f)?{if h.world_normal[1]>0.97{at=Some(h.world_point);break}}
  }if at.is_some(){break}}
  let at=at.ok_or("no accepted actual outdoor ground")?;let origin=add(at,[0.,0.4,0.]);let dim=s.walking.dims();
  let TerminalMode::Mission(m)=&mut s.session else{panic!("no actual session")};
  let id=m.supply.allocate_synced_prop()?;let floor=crate::factory_floor::CertifiedFloor::from_source_override(&root,139)?;let spec=a::Spec::load(&root,&floor.geometry)?.ok_or("no certified stock Apparatus")?;
  s.apparatus.spawn(id,spec)?;assert!(s.apparatus.grab(id,0));
  let p=a::Pose{p:origin,q:[0.,0.,0.,1.]};
  assert!(s.apparatus.drop_held(id,a::Side::Moon,p,origin,0.));
  for _ in 0..180{s.apparatus.tick(1./60.);}
  let pose=s.apparatus.frames(a::Side::Moon);assert_eq!(pose.len(),1);let a::ApparatusPose::World{position,..}=pose[0].pose else{panic!("not actual world actor")};
  let a=[w::ConductiveActor{id:pose[0].instance_id,item:"sharedassets1.assets:17515",position,zone:w::Zone::Outdoor,held:false}];
  let h=s.walking.local_hp.as_mut().unwrap();h.observe_round(true,true,2.1);
  let p=w::Player{root:at,center:add(at,[0.,dim.height*0.5,0.]),radius:dim.radius,height:dim.height,zone:w::Zone::Outdoor,alive:true};
  let mut r=Runtime{source:Some(w::Source::load(&root)?),storm:Some(w::Storm::begin(139,100.,1.)?),lightning_ready:true,approved_dropped_actor:Some((id,position)),..Default::default()};
  let mut struck=None;
  for i in 0..3000{r.tick(&mut s.walking,&a,p,100.,0.2,[0.;3],1./60.)?;if s.local_player_dead(){struck=Some(i);break}}
  assert!(struck.is_some(),"{:?}",s.local_health_receipt());assert_eq!(s.local_health_percent(),Some(0));
  assert!(r.events.iter().any(|e|matches!(e,w::Event::Bolt{target:Some(x),..} if *x==id)));
  assert!(r.events.iter().any(|e|matches!(e,w::Event::Charge{actor,..} if *actor==id)));
  println!("WEATHER_ACTUAL_ACTOR id={id} source=item:17515 position={position:?} fixed_steps={:?} HP={:?}",struck,s.local_health_receipt());Ok(())
 }
}

#[cfg(test)]
#[test]
fn weather_admission_rejects_pickup_changed_actor_ship_or_stale_pose(){
 let pose=[4.,1.,2.];let mut a=w::ConductiveActor{id:7,item:"sharedassets1.assets:17515",position:pose,zone:w::Zone::Outdoor,held:false};
 assert!(admitted_actor(&[a],Some((7,pose))).is_some());
 a.held=true;assert!(admitted_actor(&[a],Some((7,pose))).is_none());
 a.held=false;a.item="sharedassets1.assets:other";assert!(admitted_actor(&[a],Some((7,pose))).is_none());
 a.item="sharedassets1.assets:17515";a.position=[5.,1.,2.];assert!(admitted_actor(&[a],Some((7,pose))).is_none());
 a.position=pose;a.zone=w::Zone::Ship;assert!(admitted_actor(&[a],Some((7,pose))).is_none());
 a.zone=w::Zone::Outdoor;assert!(admitted_actor(&[a],Some((6,pose))).is_none());assert!(admitted_actor(&[a],None).is_none());
}
