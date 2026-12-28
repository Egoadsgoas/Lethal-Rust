//! Native ItemShip :4808, transform :1466. Source time is owned by physical/animation simulation.
use super::{Bank,Pcm,R,read_limited,local_metadata};
use lre_original_audio::{Manifest,Wave,mixer::{MixCommand,LoopResult,QueueResult}};
use lre_original_ship_walk::SupplyRenderFrame;
use serde::Deserialize;
use serde_json::{json,Value};
use std::collections::BTreeMap;
use std::path::Path;
const EMITTER:u64=0x4_4808;
#[derive(Deserialize)]struct Cue { seconds:f64,name:String }
#[derive(Deserialize)]struct Data {schema:u32,scene:String,source:String,emitter:String,root_transform:String,collider:String,
 clip:BTreeMap<String,String>,gain:f32,pitch:f32,near:f32,far:f32,events:BTreeMap<String,Vec<Cue>>,waves:BTreeMap<String,Wave>}
pub struct Supply {
 data:Data,born:Option<u64>, cursor:Option<(&'static str,f64)>,pos:Option<[f32;3]>,engine:bool,moved:u64,
 counts:BTreeMap<String,u64>, trace:Vec<Value>, nz:[u64;4], suppressed:u64, resets:u64, max_distance:f32
}
pub fn load(folder:&Path,db:&Manifest,pcm:&mut Vec<(String,Pcm)>)->R<Option<Supply>>{
 let dir=folder.join("supply-fx"); if !dir.try_exists().map_err(|e|e.to_string())? {return Ok(None)}
 if !local_metadata(&dir)?.is_dir() || !local_metadata(&dir.join("wav"))?.is_dir(){return Err("invalid source supply folder".into())}
 let d:Data=serde_json::from_slice(&read_limited(&dir.join("bindings.json"),64*1024)?).map_err(|e|e.to_string())?;
 if d.schema!=1||d.scene!="level4"||d.emitter!="level4:4984"||d.source!="level4:4808"||d.root_transform!="level4:1466"||d.collider!="level4:4380"||d.gain!=1.||d.pitch!=1.||d.near!=20.||d.far!=50.||d.waves.len()!=3{return Err("unmatched supply audio metadata".into())}
 let expected=[("default","sharedassets1.assets:1849"),("one","sharedassets4.assets:172"),("two","sharedassets4.assets:168")];
 let mut m=db.clone();let mut staged=vec![]; let mut budget=8u64*1024*1024;
 for (key,id) in expected{
  if d.clip.get(key).map(|s|s.as_str())!=Some(id){return Err("unverified ItemShip sample".into())}
  let w=d.waves.get(id).ok_or("missing stock ItemShip sample")?;
  if w.path!=format!("{}.wav",id.replace(':',"_")) || m.waves.contains_key(id){return Err("invalid or duplicate ItemShip wave".into())}
  budget=budget.checked_sub(w.bytes).ok_or("oversized ItemShip pack")?;local_metadata(&dir.join("wav").join(&w.path))?;
  m.waves.insert(id.into(),w.clone());staged.push((id.into(),Pcm::load(&m,&dir,id)?));
 }
 if d.events.len()!=4||d.events.values().map(Vec::len).sum::<usize>()!=5{return Err("incomplete v81 ItemShip animation tracks".into())}
 pcm.extend(staged);
 Ok(Some(Supply{data:d,born:None,cursor:None,pos:None,engine:false,moved:0,counts:BTreeMap::new(),trace:vec![],nz:[0;4],suppressed:0,resets:0,max_distance:0.}))
}
impl Supply{
 pub fn samples(&mut self,n:[u32;4]){for(i,v)in n.into_iter().enumerate(){self.nz[i]+=u64::from(v);}}
 fn cmd(&self,bank:&Bank,key:&str,lane:Option<usize>,p:[f32;3],eye:[f32;3],right:[f32;3])->R<MixCommand>{
  let d=std::array::from_fn(|i|p[i]-eye[i]);
  bank.clips.prepare(&self.data.clip[key],self.data.pitch,self.data.gain)?.moving_linear(EMITTER,lane,d,right,self.data.near,self.data.far)
 }
 pub fn step(&mut self,bank:&mut Bank,f:Option<&SupplyRenderFrame>,eye:[f32;3],right:[f32;3],tick:u64,trace:bool)->R<(u64,u64)>{
  let Some(f)=f else{
   if self.born.take().is_some(){self.resets+=1;bank.mixer.stop_emitter(EMITTER);}
   self.cursor=None;self.pos=None;self.engine=false;return Ok((0,0))
  };
  let age=tick.saturating_sub(*self.born.get_or_insert(tick));
  let p=f.audio_source_world;let t=f64::from(f.seconds);if !t.is_finite()||t<0.||p.iter().any(|a|!a.is_finite()){return Err("nonfinite ItemShip motion".into())}
  let previous=self.cursor.replace((f.clip_source_id,t));
  let start=match previous{Some((id,last)) if id==f.clip_source_id=>last,_=>-1.};
  let moved=self.pos.is_some_and(|last|last!=p);self.pos=Some(p);
  if bank.mixer.has_emitter(EMITTER){
     let cmd=self.cmd(bank,"default",None,p,eye,right)?;
     let count=bank.mixer.move_emitter(cmd)?;
     if count>0&&moved{self.moved+=1}
  }
  self.max_distance=self.max_distance.max((0..3).map(|i|(p[i]-eye[i]).powi(2)).sum::<f32>().sqrt());
  if start>=t{return Ok((0,0))}
  let mut pending=[("",0.0);5];let mut len=0usize;
  if let Some(markers)=self.data.events.get(f.clip_source_id){for e in markers{if e.seconds>start&&e.seconds<=t {
      let key=match e.name.as_str(){"PlayAudio1DefaultClip"=>"engine.play","StopAudio"=>"engine.stop","PlayAudio1Oneshot"=>"landing","PlayAudio2Oneshot"=>"door",_=>return Err("unknown ItemShip cue".into())};
      if len==pending.len(){return Err("too many ItemShip markers".into())}pending[len]=(key,e.seconds);len+=1;
  }}}
  let mut q=0;let mut drop=0;
  for &(kind,marker) in &pending[..len]{
   if (kind=="landing"||kind=="door")&&age<120{self.suppressed+=1;continue}
   let mut wave=None;let mut stopped=0;
   match kind{
    "engine.play"=>{let cmd=self.cmd(bank,"default",trace.then_some(0),p,eye,right)?;
      if self.engine{bank.mixer.stop_loop(EMITTER);}
      match bank.mixer.start_loop(EMITTER,cmd,None)?{LoopResult::Started{..}=>{q+=1;self.engine=true;wave=Some(self.data.clip["default"].as_str());},LoopResult::DroppedCapacity=>{drop+=1;self.engine=false;},LoopResult::AlreadyActive=>return Err("ItemShip loop not reset".into())}}
    "engine.stop"=>{stopped=bank.mixer.stop_emitter(EMITTER);self.engine=false}
    "landing"|"door"=>{let(k,lane)=if kind=="landing"{("one",1)}else{("two",2)};
      let cmd=self.cmd(bank,k,trace.then_some(lane),p,eye,right)?;
      match bank.mixer.push(cmd,None)?{QueueResult::Queued{..}=>{q+=1;wave=Some(self.data.clip[k].as_str());},QueueResult::DroppedCapacity=>drop+=1}}
    _=>unreachable!()
   };
   *self.counts.entry(kind.into()).or_default()+=1;
   if trace&&self.trace.len()<128{self.trace.push(json!({"event":kind,"stock_clip":wave,"tick":tick,"source_time":t,"marker":marker,
    "source_age_ticks":age,"root_position":p,"listener":eye,"stopped_voices":stopped}));}
  }
  Ok((q,drop))
 }
 pub fn report(&self)->Value{json!({"source":"level4:4808","root":"level4:1466","counts":self.counts,"events":self.trace,"moving_audio_ticks":self.moved,
 "source_voice_nonzero":{"engine":self.nz[0],"landing":self.nz[1],"door":self.nz[2]},"engine_active":self.engine,"max_distance":self.max_distance,"early_blocked":self.suppressed,"scene_detaches":self.resets,
 "scope":"original animator markers, 20–50m linear attenuation and current root every physics tick; Unity reverb/Doppler, walkie relay, and vehicle delivery not reconstructed"})}
}

