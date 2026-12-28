//! Stock v81 player jump, grounded impact and item audio. Uses owner-local verified assets, not replacements.
use super::{Bank,Pcm,R,read_limited,local_metadata};
use lre_original_audio::{Manifest, Wave, mixer::QueueResult};
use serde::Deserialize;
use serde_json::{Value,json};
use std::collections::{BTreeMap,BTreeSet};
use std::path::Path;
#[derive(Deserialize)]
struct Lamp {prefab:String,component:String,source:String,gain:f32,pitch:f32,switch:Vec<String>,battery_empty:String}
#[derive(Deserialize)]
struct Cues {schema:u32,actor:String,round:String,suit_table:String,suit_index:i32,suit_jump:Option<String>,
 jump:String,soft_landing:String,hard_landing:String,surface_land:BTreeMap<String,Vec<String>>,flashlights:BTreeMap<String,Lamp>,waves:BTreeMap<String,Wave>}
pub struct Fx {
 cue:Cues, pub last_pitch:f32, was_jumping:bool, airborne:bool, rng:u64,
 counts:BTreeMap<String,u64>, pub logs:Vec<Value>, last_label:Option<&'static str>, nz:BTreeMap<String,u64>
}
type Rounds=(u64,u64);
pub fn load(folder:&Path,db:&Manifest,pcm:&mut Vec<(String,Pcm)>)->R<Option<Fx>>{
 let dir=folder.join("jump-fx");
 if !dir.try_exists().map_err(|e|e.to_string())?{return Ok(None)}
 if !local_metadata(&dir)?.is_dir() || !local_metadata(&dir.join("wav"))?.is_dir(){return Err("invalid FX directory".into())}
 let cue:Cues=serde_json::from_slice(&read_limited(&dir.join("bindings.json"),256*1024)?).map_err(|e|e.to_string())?;
 if cue.schema!=1||cue.actor!="level3:6903"||cue.round!=db.start_of_round||cue.suit_table!="sharedassets3.assets:34861"||cue.suit_index!=0||cue.suit_jump.is_some()||cue.jump!="sharedassets1.assets:2250"||cue.soft_landing!="sharedassets3.assets:1592"||cue.hard_landing!="sharedassets3.assets:1643"{return Err("non-stock FX schema".into())}
 let mut want=BTreeSet::from([cue.jump.clone(),cue.soft_landing.clone(),cue.hard_landing.clone()]);
 for surface in &db.surfaces {if surface.jump_land.is_empty(){continue}
  if cue.surface_land.get(&surface.tag)!=Some(&surface.jump_land){return Err("landing source mismatch".into())}want.extend(surface.jump_land.iter().cloned());}
 for (kind,expected,p,c,src) in [("standard","sharedassets1.assets:6302","sharedassets1.assets:18240",2,"sharedassets1.assets:16265"),("pro","sharedassets1.assets:4221","sharedassets1.assets:18416",2,"sharedassets1.assets:16379")]{
  let l=cue.flashlights.get(kind).ok_or("missing lamp binding")?;
  if l.prefab!=expected||l.component!=p||l.source!=src||l.switch.len()!=c||l.pitch!=1.||l.gain!=1.{return Err("unknown lamp source".into())}want.extend(l.switch.iter().cloned());want.insert(l.battery_empty.clone());
 }
 if want.len()!=19 || want.len()!=cue.waves.len(){return Err("unsupported local FX set".into())}
 let mut combined=db.clone();let mut staged=vec![]; let mut budget=8u64*1024*1024;
 for id in want{
  let w=cue.waves.get(&id).ok_or("missing verified local FX")?;
  if w.path!=format!("{}.wav",id.replace(':',"_")) || db.waves.contains_key(&id) {return Err("unexpected FX filename".into())}
  budget=budget.checked_sub(w.bytes).ok_or("FX memory limit")?;local_metadata(&dir.join("wav").join(&w.path))?;
  combined.waves.insert(id.clone(),w.clone());staged.push((id.clone(),Pcm::load(&combined,&dir,&id)?));
 }
 pcm.extend(staged);
 let seed=std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(1,|t|t.as_nanos() as u64)|1;
 Ok(Some(Fx{cue,last_pitch:1.,was_jumping:false,airborne:false,rng:seed,counts:BTreeMap::new(),logs:vec![],last_label:None,nz:BTreeMap::new()}))
}
impl Fx{
 fn draw(&mut self)->u32{let mut x=self.rng;x^=x<<13;x^=x>>7;x^=x<<17;self.rng=x;(x>>32) as u32}
 fn uniform(&mut self,a:f32,b:f32)->f32{a+(b-a)*(self.draw() as f64/u32::MAX as f64) as f32}
 fn queue(&mut self,bank:&mut Bank,kind:&'static str,id:&str,gain:f32,pitch:f32,tick:u64,speed:f32,trace:bool)->R<QueueResult>{
  let lane=if kind=="jump"{5}else if kind.starts_with("land."){6}else{7};
  let cmd=bank.clips.prepare(id,pitch,gain)?.trace_voice(trace.then_some(lane))?;
  let r=bank.mixer.push(cmd,None)?;
  if matches!(r,QueueResult::Queued{..}){*self.counts.entry(kind.into()).or_default()+=1;
    if trace && self.logs.len()<512{self.logs.push(json!({"event":kind,"clip":id,"tick":tick,"gain":gain,"pitch":pitch,"vertical_speed":speed}));}
  }Ok(r)
 }
 pub fn observe(&mut self,bank:&mut Bank,ground:bool,jumping:bool,speed:f32,tag:Option<&str>,gain:f32,tick:u64,trace:bool)->R<Rounds>{
  let mut result=(0,0);
  let edge=jumping&&!self.was_jumping;self.was_jumping=jumping;
  let land=ground&&self.airborne;if ground {self.airborne=false}else{self.airborne=true}
  let mut record=|r|if matches!(r,QueueResult::Queued{..}){result.0+=1}else{result.1+=1};
  if edge {let id=self.cue.jump.clone();record(self.queue(bank,"jump",&id,gain,self.last_pitch,tick,speed,trace)?);self.last_label=Some("jump");}
  if land && speed < -9. {
   let hard=speed < -16.;let id=if hard{&self.cue.hard_landing}else{&self.cue.soft_landing}.clone();
   record(self.queue(bank,if hard{"land.hard"}else{"land.soft"},&id,gain,self.last_pitch,tick,speed,trace)?);
   if let Some(list)=tag.and_then(|t|self.cue.surface_land.get(t)) {
    let n=list.len(); if n>0 {let ix=((self.draw() as u64*n as u64)>>32) as usize;
    let id=self.cue.surface_land[tag.unwrap()][ix].clone(); self.last_pitch=self.uniform(0.94,1.06);
    let hi=if hard{1.}else{0.5};let vol=self.uniform(hi-0.18,hi);
    record(self.queue(bank,"land.surface",&id,gain*vol,self.last_pitch,tick,speed,trace)?);}
   }
   self.last_label=Some("landing");
  }
  Ok(result)
 }
 pub fn lamp(&mut self,bank:&mut Bank,prefab:&str,event:&str,tick:u64,trace:bool)->R<Option<QueueResult>>{
  let key=match prefab{"sharedassets1.assets:6302"=>"standard","sharedassets1.assets:4221"=>"pro",_=>return Ok(None)};
  let l=&self.cue.flashlights[key];let (gain,pitch)=(l.gain,l.pitch);
  let (kind,id)=match event{
   "flashlight.empty"=>("flashlight.empty",l.battery_empty.clone()),
   "flashlight.on"|"flashlight.off"=>{let n=l.switch.len();let ix=((self.draw() as u64*n as u64)>>32) as usize;(if event=="flashlight.on"{"flashlight.on"}else{"flashlight.off"},self.cue.flashlights[key].switch[ix].clone())},_=>return Ok(None)};
  self.last_label=Some(kind);Ok(Some(self.queue(bank,kind,&id,gain,pitch,tick,0.,trace)?))
 }
 /// Counts the real final mixer output in the interval after the event (all voices included).
 pub fn samples(&mut self,n:[u32;8]){for(i,tag)in [(5,"jump"),(6,"landing"),(7,"lamp")]{if n[i]>0{*self.nz.entry(tag.into()).or_default()+=u64::from(n[i]);}}}
 pub fn report(&self)->Value{json!({"queued":self.counts,"events":self.logs,"isolated_nonzero_pcm":self.nz,"surface_bindings":self.cue.surface_land.keys().collect::<Vec<_>>(),"scope":"v81 stock suit 0; native movementAudio and lamp source gains, local sample selection not global Unity RNG; no transmission to a walkie or AI"})}
}

