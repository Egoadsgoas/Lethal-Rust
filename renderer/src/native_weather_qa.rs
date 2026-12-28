//! Explicit hidden QA only: acquire the real conductive apparatus through the ordinary route,
//! drop by normal G, generate stock storm events against real geometry, compare native pixels.
use super::*;
use lre_original_ship_walk::weather_live as w;
use lre_original_ship_walk::ApparatusPose;
use lre_original_physics::{ShipCollision,CollisionFilter,TriggerPolicy};
pub(super) struct World {ground:ShipCollision}
impl World{
 pub(super) fn load(root:&Path)->R<Self>{Ok(Self{ground:ShipCollision::load_experimentation(root.join("assets/experimentation-world-fixture/collision-manifest.json")).map_err(msg)?})}
 pub(super) fn open_drop_patch(&self,at:[f32;3])->R<bool>{
  // Check supporting floor and unobstructed sky around the real player and expected drop area.
  for (x,z) in [(0.,0.),(1.5,0.),(-1.5,0.),(0.,1.5),(0.,-1.5)]{
   let p=[at[0]+x,at[1],at[2]+z];let f=CollisionFilter{layer_mask:1107298561,triggers:TriggerPolicy::Exclude,..Default::default()};
   let Some(hit)=self.ground.raycast([p[0],p[1]+1.5,p[2]],[0.,-1.,0.],3.,f).map_err(msg)? else{return Ok(false)};
   if hit.world_normal[1]<0.82|| (hit.world_point[1]-at[1]).abs()>0.8{return Ok(false)}
   if w::World::cast(self,[p[0],hit.world_point[1]+80.,p[2]],[p[0],hit.world_point[1]+0.45,p[2]],1107298561)?.is_some(){return Ok(false)}
  }Ok(true)
 }
}
impl w::World for World{
 fn cast(&self,from:[f32;3],to:[f32;3],mask:u32)->R<Option<w::GroundHit>>{
  let dir=Vec3::from_array(to)-Vec3::from_array(from);let len=dir.length();
  if len<=1e-6{return Ok(None)}
  let f=CollisionFilter{layer_mask:mask,triggers:TriggerPolicy::Exclude,..Default::default()};
  Ok(self.ground.raycast(from,dir.to_array(),len,f).map_err(msg)?.map(|h|w::GroundHit{world:h.world_point}))
 }
}
impl App{
 pub(super) fn qa_weather_present(&mut self,world:&World)->R<()>{
  if !self.opt.smoke{return Err("weather pixel probe is hidden QA only".into())}
  let s=self.ship.as_ref().unwrap();
  if !s.apparatus_held()||s.is_inside_factory()||s.scan_inside_ship_room()||!s.landed_scene(){return Err("probe requires physically carried source apparatus outdoors".into())}
  let id=s.apparatus_presentations().iter().find(|f|matches!(f.pose,ApparatusPose::LocalItemHolder)).ok_or("no genuine held actor")?.instance_id;
  self.press(KeyCode::KeyG,true,false,None)?;self.press(KeyCode::KeyG,false,false,None)?;for _ in 0..95{self.step()?}
  let s=self.ship.as_ref().unwrap();
  let item=s.apparatus_presentations().into_iter().find(|f|f.instance_id==id).ok_or("missing actual dropped apparatus")?;
  let ApparatusPose::World{position,..}=item.pose else{return Err("actor not physically dropped".into())};if !item.outside_ship{return Err("actual dropped actor not outdoors".into())}
  if !world.open_drop_patch(position)?{return Err("actual dropped item was not in a verified open terrain patch".into())}
  let source=w::Source::load(&self.opt.root)?;let a=w::ConductiveActor{id,item:"sharedassets1.assets:17515",position,zone:w::Zone::Outdoor,held:false};
  let p=s.player_body_pose().0;
  let player=w::Player{root:p,center:p,radius:0.35,height:2.5,alive:!s.local_player_dead(),zone:w::Zone::Outdoor};
  let mut storm=w::Storm::begin(139,100.,1.)?;
  let(mut warning,mut strike)=(vec![],vec![]);let mut seconds=None;let mut dest=None;
  for _ in 0..3000{
   let ev=storm.tick(&source,1./60.,100.,world,&[],&[a],player,true)?;
   for e in &ev{match e{
    w::Event::Charge{actor,seconds_left,..} if *actor==id=>{warning=ev.clone();seconds=Some(*seconds_left)}
    w::Event::Bolt{target:Some(target),dest:point,..} if *target==id=>{strike=ev.clone();dest=Some(*point)}
    _=>()
   }}
   if dest.is_some()&&seconds.is_some(){break}
  }
  let t=seconds.ok_or("source storm failed actual warning")?;let dest=dest.ok_or("source storm failed actual target bolt")?;
  if Vec3::from_array(dest).distance(Vec3::from_array(position))>0.85{return Err(format!("source roof obstruction intercepted strike {:?} vs {:?}",dest,position))}
  self.qa_aim([position[0],position[1]+0.7,position[2]]);self.step()?;
  let v=self.ship.as_ref().unwrap().view();let ui=self.ui();let fov=self.front.as_ref().map_or(v.fov,|m|m.profile.fov(v.fov));
  let g=self.gpu.as_mut().unwrap();let orig=g.qa_take_weather_visual();
  let mut proof=vec![];
  for (label,events,charge) in [("charge",warning,Some((id,position,t))),("bolt",strike,None)]{
   let mut pixels=vec![];let mut geometry=Value::Null;
   for enabled in [false,true,false]{
    g.qa_set_weather_visual("level4",139,if enabled{events.clone()}else{vec![]},if enabled{charge}else{None});
    if !g.draw(v.eye,v.look,fov,self.near,self.far,&ui,true)?{return Err("weather no actual frame".into())}
    if enabled {geometry=g.qa_weather_visual_info();}pixels.push(g.readback_samples.clone());
   }
   let changed=pixels[0].iter().zip(&pixels[1]).filter(|(a,b)|a!=b).count();
   if pixels[0]!=pixels[2]||changed<12{return Err(format!("weather {label} depth-tested native A/B/A failed: {changed}; geometry: {geometry}"))}
   proof.push(json!({"effect":label,"changed":changed,"samples":pixels[0].len(),"restored":true,"geometry":geometry}));
  }
  g.qa_restore_weather_visual(orig);
  let result=json!({"status":"pass","actual_instance":id,"actual_outdoor_pose":position,"source_bolt_dest":dest,"warning_seconds":t,"native_pixels":proof,"day_override":false,"live_damage_enabled_in_probe":false,"source_model_isolated_storm_seed":139,"note":"Real dropped actor on ordinary physical route, source storm events generated in isolated model against real terrain (not a naturally stormy day); GPU only proof. No forced damage."});
  fs::write(self.opt.root.join("renderer/private-output/native-weather-fx.json"),serde_json::to_vec_pretty(&result).map_err(msg)?).map_err(msg)?;
  self.qa_aim(position);self.step()?;self.press(KeyCode::KeyE,true,false,None)?;self.press(KeyCode::KeyE,false,false,None)?;for _ in 0..15{self.step()?}
  if !self.ship.as_ref().unwrap().apparatus_held(){return Err("weather QA could not physically regrab same actor".into())}
  Ok(())
 }
}
#[test]
fn weather_qa_route_has_genuinely_open_physical_patch(){
 let root=Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
 let w=World::load(&root).expect("native outdoor physics");
 let points:Vec<[f32;3]>=serde_json::from_slice(&fs::read(root.join("dungeon-port/private/seed139-outdoor-ship-return.json")).unwrap()).unwrap();
 let found=points.iter().enumerate().filter(|(i,_)|*i>=20&&i%4==0).filter_map(|(i,p)|w.open_drop_patch(*p).unwrap().then_some((i,*p))).collect::<Vec<_>>();
 println!("WEATHER_CLEAR_PATCH_REAL_TERRAIN={found:?}");
 assert!(!found.is_empty());
}
