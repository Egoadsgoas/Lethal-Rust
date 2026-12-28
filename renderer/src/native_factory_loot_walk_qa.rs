//! Hidden QA only: accepted input handlers, real collision, normal pickup/drop; no pose setters.
use super::*;
impl App{
 pub(super) fn qa_factory_loot_walk(&mut self)->R<()>{
  let path=self.opt.root.join("dungeon-port/private/seed139-authenticated-player-walk.json");
  let mut path:Vec<[f32;3]>=serde_json::from_slice(&fs::read(path).map_err(msg)?).map_err(msg)?;
  if path.len()!=680||self.opt.source_map_seed!=Some(139)||!self.ship.as_ref().unwrap().is_inside_factory(){return Err("unexpected physical route or not inside Factory".into())}
  let walk=|app:&mut App,p:&[[f32;3]]|->R<usize>{
   let mut ticks=0;let mut skip=0;
   let drive=|a:&mut App,dir:[f32;3],jump:bool|->R<()>{let e=a.ship.as_ref().unwrap().view().eye;a.qa_aim([e[0]+dir[0]*10.,e[1],e[2]+dir[2]*10.]);a.press(KeyCode::KeyW,true,false,None)?;if jump{a.press(KeyCode::Space,true,false,None)?;}a.step()?;if jump{a.press(KeyCode::Space,false,false,None)?}Ok(())};
   for (i,&dst) in p.iter().enumerate(){if i<skip{continue}let(mut best,mut quiet,mut jumped,mut reached)=(f32::MAX,0,false,false);
     for _ in 0..570{let s=app.ship.as_ref().unwrap();let at=s.player_body_pose().0;
      if !s.is_inside_factory()||s.local_player_dead(){return Err(format!("actor lost during physical walk at {i}"))}
      let (dx,dz)=(dst[0]-at[0],dst[2]-at[2]);let d=dx.hypot(dz);
      if d<0.115&&(at[1]-dst[1]).abs()<0.43{reached=true;break} if d<best-0.007{best=d;quiet=0}else{quiet+=1}
      if quiet>=65{if let Some((n,seq))=s.qa_factory_obstacle_inputs(&p[i..(i+7).min(p.len())]){for(dir,k,j) in seq{for k0 in 0..k{drive(app,dir,j&&k0==0)?;ticks+=1;}}skip=i+n+1;reached=true;break;}return Err(format!("walking blocked at {i}: {at:?} -> {dst:?}, floor {:?}",s.current_floor_source()))}
      let j=quiet>=20&&!jumped;if j{jumped=true;quiet=0}let dir=if d>1e-5{[dx/d,0.,dz/d]}else{[0.,0.,1.]};drive(app,dir,j)?;ticks+=1;
     }if !reached{return Err(format!("timed out walking to {i}"))}if i%96==0{app.render(false)?;}
   }app.press(KeyCode::KeyW,false,false,None)?;Ok(ticks)
  };
  let start=self.ship.as_ref().unwrap().player_body_pose().0;
  let outbound=walk(self,&path)?;
  let target=|app:&mut App|->R<u64>{for _ in 0..20{let fr=app.ship.as_ref().unwrap().apparatus_presentations();let f=fr.first().ok_or("no genuine apparatus")?;let id=f.instance_id;
   if let lre_original_ship_walk::ApparatusPose::World{position,..}=f.pose{app.qa_aim(position);app.step()?;}if app.ship.as_ref().unwrap().aimed_apparatus().map(|(i,_)|i)==Some(id){return Ok(id)}
  }Err(format!("no actual unoccluded pickup ray at {:?}",app.ship.as_ref().unwrap().player_body_pose().0))};
  let id=target(self)?;let press=|a:&mut App,k|->R<()>{a.press(k,true,false,None)?;a.press(k,false,false,None)?;Ok(())};press(self,KeyCode::KeyE)?;for _ in 0..45{self.step()?}
  if !self.ship.as_ref().unwrap().apparatus_held()||self.loot.view().amount!=80{return Err("pickup not reflected in real inventory".into())}
  press(self,KeyCode::KeyG)?;for _ in 0..75{self.step()?}if self.ship.as_ref().unwrap().apparatus_held()||self.loot.view().amount!=0{return Err("G did not drop real actor".into())}
  if target(self)?!=id{return Err("dropped actor identity changed".into())}press(self,KeyCode::KeyE)?;for _ in 0..35{self.step()?}
  if !self.ship.as_ref().unwrap().apparatus_held(){return Err("second E did not reacquire".into())}
  let pickup=self.ship.as_ref().unwrap().player_body_pose().0;if std::env::var("LRE_SMART_FRAME").as_deref()==Ok("1"){self.gpu.as_mut().unwrap().save_next_png=Some(self.opt.root.join("renderer/private-output/LR-Carried-Walk.png"));}self.qa("physical walk to generated Apparatus, real E/G/E")?;
  path.reverse();let inbound=walk(self,&path)?;let end=self.ship.as_ref().unwrap().player_body_pose().0;
  if (end[0]-start[0]).hypot(end[2]-start[2])>0.42||!self.ship.as_ref().unwrap().apparatus_held(){return Err("did not return to door with real actor".into())}
  let v=json!({"passed":true,"seed":139,"checkpoint":false,"pose_writes":0,"start":start,"pickup":pickup,"end":end,"id":id,"item":"Apparatus","input":["W","mouse look","Space","E","G","E"],"value":self.loot.view().amount,"outbound":outbound,"inbound":inbound,"scope":"Factory interior only; exterior return, travel, sale and persistence not asserted here"});
  fs::write(self.opt.root.join("renderer/private-output/physical-factory-apparatus-walk.json"),serde_json::to_vec_pretty(&v).map_err(msg)?).map_err(msg)
 }
}

impl App {
 pub(super) fn qa_experimentation_board_with_apparatus(&mut self)->R<()>{
  let f=self.opt.root.join("dungeon-port/private/seed139-outdoor-ship-return.json");let way:Vec<[f32;3]>=serde_json::from_slice(&fs::read(&f).map_err(|e|format!("return route {}: {e}",f.display()))?).map_err(msg)?;
  if !self.ship.as_ref().is_some_and(|s|!s.is_inside_factory()&&s.apparatus_held()&&s.present_destination().is_some_and(|d|d.serialized_scene=="level4"))||way.len()<2{return Err("not genuinely outside with Apparatus on Experimentation".into())}
  let weather_world=if std::env::var("LRE_QA_WEATHER_PRESENT").as_deref()==Ok("1"){Some(super::native_weather_qa::World::load(&self.opt.root)?)}else{None};let mut weather_done=false;
  let mut ticks=0;let start=self.ship.as_ref().unwrap().player_body_pose().0;let init_id=self.ship.as_ref().unwrap().apparatus_presentations().first().ok_or("lost apparatus on ordinary Factory exit")?.instance_id;
  let travel=|a:&mut App,p:[f32;3],tol:f32,align_y:bool,ticks:&mut usize|->R<()>{
   let(mut last,mut quiet,mut jumps)=(f32::MAX,0,0);
   for _ in 0..440 {
    let sh=a.ship.as_ref().unwrap();let at=sh.player_body_pose().0;let dx=p[0]-at[0];let dz=p[2]-at[2];let d=dx.hypot(dz);
    if sh.local_player_dead()||!sh.apparatus_held(){return Err(format!("lost body/loot at {at:?} {:?}",sh.local_health_receipt()))}
    if d<tol&&(!align_y||(at[1]-p[1]).abs()<0.5){return Ok(())}
    if d<last-0.007{last=d;quiet=0}else{quiet+=1} let jump=quiet>=15&&jumps<3&&sh.on_ground();let eye=sh.view().eye;
    if d>0.065{a.qa_aim([eye[0]+dx,eye[1],eye[2]+dz]);}a.press(KeyCode::KeyW,d>0.065,false,None)?;
    if jump{a.press(KeyCode::Space,true,false,None)?;a.press(KeyCode::Space,false,false,None)?;jumps+=1;quiet=0}
    a.step()?;*ticks+=1;
   }Err(format!("ground return is blocked at {:?} -> {p:?}, floor {:?}, hp {:?}",a.ship.as_ref().unwrap().player_body_pose().0,a.ship.as_ref().unwrap().current_floor_source(),a.ship.as_ref().unwrap().local_health_percent()))
  };
  for(i,&p)in way.iter().enumerate(){if way.get(i+1).is_some_and(|n|n[1]<p[1]-4.){continue}travel(self,p,0.14,true,&mut ticks).map_err(|e|format!("outdoors {i}: {e}"))?;
   if !weather_done&&i>=20&&i%4==0{if let Some(w)=&weather_world{self.press(KeyCode::KeyW,false,false,None)?;for _ in 0..10{self.step()?}
    let at=self.ship.as_ref().unwrap().player_body_pose().0;if w.open_drop_patch(at)?{self.qa_weather_present(w)?;weather_done=true;}
   }}
  }
  if weather_world.is_some()&&!weather_done{return Err("no genuinely open supporting patch on verified ordinary route for weather QA".into())}
  self.press(KeyCode::KeyW,false,false,None)?;for _ in 0..20{self.step()?}
  travel(self,[-8.23,0.,-18.0],0.1,false,&mut ticks)?;self.press(KeyCode::KeyW,false,false,None)?;for _ in 0..12{self.step()?}
  for _ in 0..3{self.qa_aim([-5.32248,-0.366017,-18.582975]);self.step()?;}
  let s=self.ship.as_ref().unwrap();if !s.can_use_ladder(){return Err(format!("not hovering the Experimentation reboarding ladder: {:?} {:?} {:?}",s.view().eye,s.current_interact_source(),s.current_floor_source()))}
  self.press(KeyCode::KeyE,true,false,None)?;self.step()?;self.press(KeyCode::KeyE,false,false,None)?;
  self.press(KeyCode::KeyW,true,false,None)?;let mut climbed=false;for _ in 0..210{self.step()?;let s=self.ship.as_ref().unwrap();climbed|=s.ladder_active();if climbed&&!s.ladder_active(){break}}
  self.press(KeyCode::KeyW,false,false,None)?;for _ in 0..20{self.step()?}
  if !climbed||!self.ship.as_ref().unwrap().current_floor_source().is_some_and(|s|s.starts_with("level3:")){return Err(format!("did not climb real source ladder into the ship: {:?}",self.ship.as_ref().unwrap().view().eye))}
  for(x,z)in [(-5.62,-17.61),(-7.42,-17.61),(-7.42,-14.50),(-5.11,-14.50),(-4.3,-15.09),(6.14,-15.09),(7.26,-14.81)]{travel(self,[x,0.,z],0.15,false,&mut ticks)?;self.press(KeyCode::KeyW,false,false,None)?;for _ in 0..8{self.step()?}}
  for _ in 0..14{self.step()?}self.qa_aim([9.835266,1.7574385,-14.57672]);self.step()?;
  let s=self.ship.as_ref().unwrap();if !s.can_use_lever()||!s.apparatus_held(){return Err(format!("did not stand by the genuine return lever with Apparatus {:?}",s.view().eye))}
  let r=json!({"passed":true,"checkpoint":false,"pose_writes":0,"floor_start":start,"aboard":s.player_body_pose().0,"apparatus":init_id,"hp":s.local_health_receipt(),"ticks":ticks,"real_ladder":climbed,"real_lever":s.can_use_lever()});fs::write(self.opt.root.join("renderer/private-output/physical-outdoor-apparatus-return.json"),serde_json::to_vec_pretty(&r).map_err(msg)?).map_err(msg)
 }
}
