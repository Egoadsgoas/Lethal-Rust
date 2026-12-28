//! Source-authored local step sounds. Input originates at the base Animator clock and grounded capsule.
use super::{Bank, Profile, Pcm, R, read_limited, local_metadata};
use lre_original_audio::{Manifest,FootState,FootInput,Gate,Ground,footstep,mixer::QueueResult};
use serde::Deserialize;
use serde_json::{json,Value};
use std::collections::{BTreeMap,BTreeSet};
use std::path::Path;
#[derive(Deserialize)] #[serde(deny_unknown_fields)] struct Opt { schema:u32, enabled:bool, gain:f32 }
#[derive(Deserialize)] struct Sources { schema:u32, actor:String, movement_source:String, source_gain:f32, exterior_tags:BTreeMap<String,String> }
#[path="jump_lamp_audio.rs"] mod jump_fx;
#[path="supply_source_audio.rs"] mod supply_fx;
#[path="crew_ship_audio.rs"] mod crew_fx;
#[path="ladder_contact_audio.rs"] pub(super) mod ladder_fx;
#[path="arrival_music.rs"] mod arrival_fx;
#[path="gordion_bell_audio.rs"] mod bell_fx;
#[derive(Deserialize)]
struct PlayableFloors{schema:u32,terrain_excluded:bool,tags:BTreeMap<String,String>}
impl PlayableFloors{
 fn load(root:&Path)->R<Option<Self>>{
  let p=root.join("assets/original-playable-floor-tags.json");
  if !p.try_exists().map_err(|e|e.to_string())? {return Ok(None)}
  let f:Self=serde_json::from_slice(&read_limited(&p,512*1024)?).map_err(|e|e.to_string())?;
  if f.schema!=1 || !f.terrain_excluded || f.tags.is_empty() || f.tags.len()>16384 ||
    f.tags.iter().any(|(id,t)|(!(id.starts_with("level7:")||id.starts_with("sharedassets3.assets:")))||
       !id.split_once(':').is_some_and(|(_,n)| n.parse::<u64>().is_ok_and(|v|v>0))||t.is_empty()||t.len()>128) {
   return Err("invalid local playable floor tags".into())
  }
  Ok(Some(f))
 }
 fn tag(&self,id:&str)->Option<&str>{
  let key=if let Some(i)=id.strip_prefix("factory:"){
   let (slot,source)=i.split_once(':')?;
   if slot.parse::<usize>().is_err() || !source.starts_with("sharedassets3.assets:"){return None} source
  }else if id.starts_with("level7:"){id}else{return None};
  self.tags.get(key).map(String::as_str)
 }
}
pub struct Contact {
 pub ladder:Option<ladder_fx::Fx>,pub extra:Option<jump_fx::Fx>,pub supply:Option<supply_fx::Supply>,pub crew:Option<crew_fx::Crew>,pub arrival:Option<arrival_fx::Arrival>,pub bell:Option<bell_fx::Bell>,
 db:Manifest, source:Sources, playable_floors:Option<PlayableFloors>, gain:f32, last:FootState, rng:u64, airborne_jump:bool,
 markers:u64, unmapped:u64, landed:u64, last_landing:Option<String>, walk:u64, run:u64,
 clips:BTreeMap<String,u64>, floors:BTreeMap<String,u64>, states:BTreeMap<String,u64>
}
pub type Bundle=(Contact,Vec<(String,Pcm)>);
pub(super) fn load(root:&Path, p:&Profile)->R<Option<Bundle>> {
 let opt_path=root.join("user-media/source-footsteps.json");
 if !opt_path.try_exists().map_err(|e|e.to_string())? {return Ok(None)}
 let o:Opt=serde_json::from_slice(&read_limited(&opt_path,4096)?).map_err(|e|e.to_string())?;
 if o.schema!=1 || !(0. ..=1.).contains(&o.gain) {return Err("invalid source footsteps options".into())}
 if !o.enabled {return Ok(None)}
 let media=root.join("audio-port/private");
 for dir in [root.join("assets"),root.join("audio-port"),media.clone(),media.join("wav")] {
   if !local_metadata(&dir)?.is_dir(){return Err("invalid source audio directory".into())}
 }
 let db_path=media.join("audio-manifest.json"); local_metadata(&db_path)?;
 let db=Manifest::from_file(&db_path)?;
 let source:Sources=serde_json::from_slice(&read_limited(&root.join("assets/original-foot-contact.json"),256*1024)?).map_err(|e|e.to_string())?;
 if source.schema!=1 || source.actor!="level3:6903" || source.movement_source!="level3:4474" || !(0. ..=1.).contains(&source.source_gain) || source.exterior_tags.len()>4096 || db.start_of_round!="level3:6899" {return Err("unsupported source foot bindings".into())}
 let mut pcm=vec![]; let distinct:BTreeSet<_>=db.surfaces.iter().flat_map(|s|&s.clips).collect();
 let mut budget=16usize*1024*1024;
 for id in distinct { let w=&db.waves[id]; local_metadata(&media.join("wav").join(&w.path))?;
   budget=budget.checked_sub(w.bytes as usize).ok_or("source WAV budget exceeded")?;
   pcm.push((id.clone(),Pcm::load(&db,&media,id)?));
 }
 let supply=match supply_fx::load(&media,&db,&mut pcm){Ok(v)=>v,Err(e)=>{eprintln!("source supply FX disabled: {e}");None}};
 let extra=match jump_fx::load(&media,&db,&mut pcm){Ok(v)=>v,Err(e)=>{eprintln!("source jump/lamp disabled: {e}");None}};
 let crew=match crew_fx::load(&media,&db,&mut pcm){Ok(v)=>v,Err(e)=>{eprintln!("source crew motor disabled: {e}");None}};
 // Public build never loads stock music or narration from extracted assets.
 let arrival=None;
 let bell=match bell_fx::load(&media,&db,&mut pcm){Ok(v)=>v,Err(e)=>{eprintln!("source Gordion bell disabled: {e}");None}};
 let ladder=match ladder_fx::load(&media,&mut pcm){Ok(v)=>v,Err(e)=>{eprintln!("source ladder audio disabled: {e}");None}};
 let seed=std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(1,|t|t.as_nanos() as u64)|1;
 let playable_floors=match PlayableFloors::load(root){Ok(f)=>f,Err(e)=>{eprintln!("source indoor and Gordion floor tags disabled: {e}");None}};
 Ok(Some((Contact{supply,crew,arrival,bell,ladder,extra,db,playable_floors,gain:o.gain*p.categories.get("footsteps").copied().unwrap_or(1.),source,last:FootState::default(),rng:seed,airborne_jump:false,
 markers:0,unmapped:0,landed:0,last_landing:None,walk:0,run:0,clips:BTreeMap::new(),floors:BTreeMap::new(),states:BTreeMap::new()},pcm)))
}
impl Contact{
 pub fn ladder(&mut self,b:&mut Bank,layers:&[lre_original_player_animator::playback::LayerSample],s:&lre_original_ship_walk::LiveShip,trace:bool)->R<(u64,u64)>{match self.ladder.as_mut(){Some(f)=>f.observe(b,layers,s.source_ladder_stage()==lre_original_ship_walk::LadderStage::Climbing,self.source.source_gain*self.gain,s.player_body_pose().0[1],trace,||{let mut p=s.player_body_pose().0;p[1]+=0.278;let v=s.view();let offset=std::array::from_fn(|i|p[i]-v.eye[i]);let right=[v.look[2]-v.eye[2],0.,v.eye[0]-v.look[0]];let blocked=s.movement_audio_blocked(p).map_err(|e|e.to_string())?;Ok((offset,right,if blocked{1.}else{0.}))}),None=>Ok((0,0))}}
 pub fn air(&mut self,bank:&mut Bank,ground:bool,jumping:bool,floor:Option<&str>,v:f32,tick:u64,trace:bool)->R<(u64,u64)>{
  if !ground&&jumping{self.airborne_jump=true}
  else if ground&&self.airborne_jump {self.airborne_jump=false;self.landed+=1;self.last_landing=floor.map(str::to_string);}
  let tag=floor.and_then(|id|self.source.exterior_tags.get(id).map(String::as_str).or_else(||self.db.collider_tag(id)).or_else(||self.playable_floors.as_ref()?.tag(id)));
  match &mut self.extra{Some(fx)=>fx.observe(bank,ground,jumping,v,tag,self.source.source_gain*self.gain,tick,trace),None=>Ok((0,0))}
 }
 // Local presentation draws only; not a claim about the order of UnityEngine.Random across systems.
 fn draw(&mut self)->u32 {let mut x=self.rng;x^=x<<13;x^=x>>7;x^=x<<17;self.rng=x;(x>>32) as u32}
 pub fn marker(&mut self, bank:&mut Bank, floor:Option<&str>, pos:[f32;3], sprint:bool, clip:&str)->R<Option<QueueResult>> {
  self.markers+=1;
  let Some(floor)=floor else {self.unmapped+=1;return Ok(None)};
  let tag=self.source.exterior_tags.get(floor).map(String::as_str).or_else(||self.db.collider_tag(floor)).or_else(||self.playable_floors.as_ref()?.tag(floor));
  let Some(surface)=tag.and_then(|t|self.db.surfaces.iter().find(|s|s.tag==t)) else {self.unmapped+=1;return Ok(None)};
  let n=surface.clips.len();let tag=surface.tag.clone();
  let ix=((self.draw() as u64*n as u64)>>32) as usize;
  let pitch=0.93+(self.draw() as f64/u32::MAX as f64*0.14) as f32;
  let input=FootInput{gate:Gate::Local,owner:true,testing:false,controlled:true,climbing:false,special_animation:false,
  sprint_flag:sprint,animator_sprinting:sprint,owner_slip:0.,remote_slip:0.,holding:false,in_ship_room:floor.starts_with("level3:"),doors_closed:false,
  ground:Ground{hit:true,tag:Some(tag),..Ground::default()},position:pos,clip_draw:ix,pitch_draw:pitch.clamp(0.93,1.07)};
  let Some(shot)=footstep(&self.db,&mut self.last,&input)? else {return Ok(None)};
  if let Some(fx)=&mut self.extra{fx.last_pitch=shot.pitch;}
  let cmd=bank.clips.prepare(&shot.clip,shot.pitch,shot.volume*self.source.source_gain*self.gain)?;
  let result=bank.mixer.push(cmd,None)?;
  if matches!(result,QueueResult::Queued{..}){
   if sprint{self.run+=1}else{self.walk+=1};
   *self.floors.entry(floor.into()).or_default()+=1;*self.clips.entry(shot.clip).or_default()+=1;
   *self.states.entry(clip.into()).or_default()+=1;
  }
  Ok(Some(result))
 }
 pub fn report(&self)->Value{json!({"ladder_audio":self.ladder.as_ref().map(|x|x.report()),"local_source_markers":self.markers,"unmapped_floor":self.unmapped,"walk":self.walk,"run":self.run,
 "ground_contacts":self.floors,"selected_pcm":self.clips,"animation_clips":self.states,"source_gain":self.source.source_gain,
 "source":self.source.movement_source,"real_jump_landings":self.landed,"last_landing_collider":self.last_landing,
 "supply_audio":self.supply.as_ref().map(|s|s.report()),"crew_ship_audio":self.crew.as_ref().map(|s|s.report()),"arrivals":self.arrival.as_ref().map(|s|s.report()),"company_desk_audio":self.bell.as_ref().map(|s|s.report()), "jump_and_item_audio":self.extra.as_ref().map(|fx|fx.report()),"terrain":"only collider tags; no splatmap guess"})}
}

#[cfg(test)]
mod playable_tests{
 use super::*;
 #[test] fn intro_and_cut_and_ladder_render_only_authorized_pcm_without_a_device(){
 use lre_original_player_animator::playback::{LayerSample,Pose,Playing,ClipSample};
 let qa=std::env::var_os("LRE_QA_FIXTURE_ROOT").map(std::path::PathBuf::from);
 let root=qa.as_deref().unwrap_or_else(||Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap());
 let pack=super::super::load(root,true).unwrap().unwrap();assert!(!pack.enable_device);
 let mut c=pack.contact.unwrap();let mut b=pack.bank.unwrap();let mut live=lre_original_ship_walk::LiveShip::load_mission(root).unwrap();
 let a=c.arrival.as_mut().unwrap();let eye=live.view().eye;let right=[1.,0.,0.];
 a.session_loaded(Some((0,false)),0);a.update(&mut b,&live,330,false,eye,right,true).unwrap();assert!(!a.playing(&b));a.update(&mut b,&live,342,false,eye,right,true).unwrap();assert!(a.playing(&b));
 let mut audible=0;for _ in 0..30{let mut pcm=[0.;1600];audible+=b.mixer.render_f32(&mut pcm).unwrap().traced_arrivals[1];}
 assert!(audible>0);
 // Aim/walk using the actual collision world. Do not assign player position or inject target IDs.
 let target=[2.3537233,3.858146,-11.78622];
 let mut hit=None;for _ in 0..180 {
   let v=live.view();let angles=|dst:[f32;3]|{let dx=dst[0]-v.eye[0];let dy=dst[1]-v.eye[1];let dz=dst[2]-v.eye[2];(dx.atan2(dz).to_degrees(),dy.atan2(dx.hypot(dz)).to_degrees())};
   let now=angles(v.look);let aim=angles(target);
   live.tick(lre_original_ship_walk::Input{forward:1.,right:0.,yaw_delta_deg:(aim.0-now.0+180.).rem_euclid(360.)-180.,pitch_delta_deg:aim.1-now.1}).unwrap();
   hit=live.current_interact_source().unwrap();if hit.as_ref().is_some_and(|(id,_)|id=="level3:4267"){break}
 }
 assert_eq!(hit.as_ref().map(|(id,_)|id.as_str()),Some("level3:4267"),"can't reach actual ship speaker from spawn: {:?}, last hit {:?}",live.view().eye,hit);
 println!("actual ship speaker interact hit {hit:?} from {:?}",live.view().eye);assert!(a.cut(&mut b,eye,right,&live,true).unwrap());assert!(!a.cut(&mut b,eye,right,&live,true).unwrap());let mut click=0;
 for _ in 0..60{let mut pcm=[0.;1600];assert_eq!(b.mixer.render_f32(&mut pcm).unwrap().traced_arrivals[1],0);click+=pcm.iter().filter(|x|**x!=0.).count();}
 assert!(click>0);
 let pack2=super::super::load(root,true).unwrap().unwrap();let mut b2=pack2.bank.unwrap();let mut c2=pack2.contact.unwrap();let muted=c2.arrival.as_mut().unwrap();muted.set_enabled(&mut b2,false);muted.session_loaded(Some((0,false)),0);for t in [330,342]{muted.update(&mut b2,&live,t,false,eye,right,true).unwrap();}
 assert_eq!(muted.report()["suppressed"],1);muted.set_enabled(&mut b2,true);muted.update(&mut b2,&live,343,false,eye,right,true).unwrap();assert!(!muted.playing(&b2));
 let ladder=c.ladder.as_mut().unwrap();let mut nz=[0u32;2];for (t,y) in [(0.0,0.0),(0.5,0.5),(0.5,0.5),(0.2,0.2),(1.2,1.2)] {
 let frames=[LayerSample{source_layer:1,source_layer_name:"SpecialAnimations".into(),weight:1.,transition_full_path_hash:None,pose:Pose::State(Playing{full_path_hash:0,full_path:"SpecialAnimations.ClimbLadder".into(),normalized_time:t,clips:vec![ClipSample{source_id:"sharedassets3.assets:1305".into(),time_seconds:t.rem_euclid(1.) as f32,loop_duration_s:Some(1.),tree_weight:1.}]})}];
 ladder.observe(&mut b,&frames,true,0.447,y,true,||Ok(([0.,-1.,0.],right,0.))).unwrap();let mut pcm=[0.;1600];let st=b.mixer.render_f32(&mut pcm).unwrap();for i in 0..2{nz[i]+=st.traced_ladder[i];}
 }
 assert_eq!(ladder.report()["grips"],3);assert_eq!(ladder.report()["rungs"],4);assert!(nz.iter().all(|n|*n>0));println!("first_day={audible} nonzero, after-cut speech=0; cut_sound={click} nonzero, muted start suppressed=1; ladder={nz:?} nonzero samples; device=false");
 }
 #[test] fn factory_and_company_authored_surface_markers_render_existing_pcm(){
  let qa_path=std::env::var_os("LRE_QA_FIXTURE_ROOT").map(std::path::PathBuf::from);
  let root=qa_path.as_deref().unwrap_or_else(||Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap());
  let pack=super::super::load(root,true).unwrap().expect("local QA media profile");
  assert!(!pack.enable_device,"only memory output is allowed");
  let mut contact=pack.contact.unwrap();
  let map=contact.playable_floors.as_ref().unwrap();
  // Copied ID, not a random fixture: Native Factory seed 139 entrance contact in F.
  let entrance="factory:1:sharedassets3.assets:29662";
  let entrance_tag=map.tag(entrance).expect("missing actual entrance collider").to_owned();
  let company=map.tags.iter().find(|(id,tag)|id.starts_with("level7:")&&tag.as_str()=="Catwalk").unwrap().0.clone();
  assert!(map.tag("factory:bogus:sharedassets3.assets:29662").is_none());
  assert!(map.tag("factory:1:level7:1").is_none());
  assert!(map.tag("factory:1:sharedassets3.assets:0").is_none());
  let mut bank=pack.bank.unwrap();
  for (floor,tag) in [(entrance,entrance_tag.as_str()),(company.as_str(),"Catwalk")]{
   let before=contact.clips.clone();
   assert!(matches!(contact.marker(&mut bank,Some(floor),[0.;3],false,"sharedassets3.assets:1365").unwrap(),Some(QueueResult::Queued{..})));
   let selected=contact.clips.iter().find(|(clip,n)|**n>before.get(*clip).copied().unwrap_or(0)).unwrap().0;
   assert!(contact.db.surfaces.iter().any(|s|s.tag==tag && s.clips.contains(selected)),"wrong surface");
   let mut peak=0.0_f32; let mut nonzero=0;
   for _ in 0..4 {let mut pcm=[0.0;1600];bank.mixer.render_f32(&mut pcm).unwrap();
    for sample in pcm{peak=peak.max(sample.abs());nonzero+=usize::from(sample!=0.)}
   }
   assert!(peak>0. && nonzero>0);
   println!("source step {floor} tag={tag} clip={selected}, nonzero={nonzero}, peak={peak}");
   // Drain voice tails so a previous surface cannot satisfy the following assertion.
   for _ in 0..240{let mut pcm=[0.0;1600];bank.mixer.render_f32(&mut pcm).unwrap();}
   let mut tail=[0.;1600];bank.mixer.render_f32(&mut tail).unwrap();assert!(tail.iter().all(|v|*v==0.));
  }
 }
}