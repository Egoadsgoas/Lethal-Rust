//! Arrival music/speech are separate source coroutines, not ambient loops or sounds guessed by filenames.
use super::{Bank,Pcm,R,read_limited,local_metadata};
use lre_original_audio::{mixer::QueueResult,Wave};use lre_original_ship_walk::LiveShip;
use serde::Deserialize;use serde_json::{json,Value};use std::{path::Path,collections::BTreeMap};
const MUSIC:&str="sharedassets3.assets:1766";const SPEECH:&str="sharedassets3.assets:1769";const SPEAKER:u64=0x34439;
#[derive(Deserialize)]struct E{source:String,transform:String,volume:f32,pitch:f32,pan:f32,world:[f32;3],near:f32,far:f32,rolloff:u8,hull:bool}
#[derive(Deserialize)]struct Data{schema:u32,ship:String,clock:String,hours:i32,music:E,speaker:E,waves:BTreeMap<String,Wave>}
#[derive(Default)]struct First{day:Option<(i32,bool)>,begun:Option<u64>,release:Option<u64>,done:bool}
impl First{
 fn loaded(&mut self,stats:Option<(i32,bool)>,tick:u64){
  if self.day.is_some()||self.done{return}self.day=stats;
  if let Some((days,challenge))=stats{if days==0&&!challenge{self.begun=Some(tick)}else{self.done=true}}
 }
 fn due(&mut self,tick:u64,quick_open:bool)->bool{if self.done{return false}
  if self.begun.is_some_and(|t|tick.saturating_sub(t)>=330)&&!quick_open&&self.release.is_none(){self.release=Some(tick.saturating_add(12))}
  if self.release.is_some_and(|t|tick>=t){self.done=true;true}else{false}
 }
}
#[derive(Default)]struct Company{alarm:bool,pending:Option<u64>,scheduled:Option<u64>}
impl Company{
 fn due(&mut self,tick:u64,alarm:bool,level:Option<i32>,hours:&mut i32)->bool{
  let rising=alarm&&!self.alarm; self.alarm=alarm;
  if rising&&level==Some(3)&&*hours>=0{*hours=0;if self.pending.is_none(){self.pending=Some(tick.saturating_add(60));self.scheduled=Some(tick)}}
  if self.pending.is_some_and(|t|t<=tick){self.pending=None;true}else{false}
 }
}
pub struct Arrival{intro_enabled:bool,suppressed:u64,cuts:u64,data:Data,first:First,company:Company,hours:i32,counts:[u64;2],nz:[u64;2],drop:u64,events:Vec<Value>}
pub fn load(folder:&Path,pcm:&mut Vec<(String,Pcm)>)->R<Option<Arrival>>{
 let dir=folder.join("arrival-fx");if !dir.try_exists().map_err(|e|e.to_string())?{return Ok(None)}
 if !local_metadata(&dir)?.is_dir()||!local_metadata(&dir.join("wav"))?.is_dir(){return Err("invalid arrival directory".into())}
 let d:Data=serde_json::from_slice(&read_limited(&dir.join("bindings.json"),32768)?).map_err(|e|e.to_string())?;
 if d.schema!=1||d.ship!="level3:6899"||d.clock!="level3:7069"||d.hours!=0||d.music.source!="level3:4430"||d.music.transform!="level3:2436"||d.music.pan!=0.||d.music.pitch!=1.||d.music.hull||d.speaker.source!="level3:4439"||d.speaker.transform!="level3:2491"||d.speaker.pan!=1.||d.speaker.volume!=0.58||d.speaker.pitch!=1.||d.speaker.near!=4.||d.speaker.far!=33.||d.speaker.rolloff!=1||!d.speaker.hull||!d.speaker.world.iter().all(|v|v.is_finite()&&v.abs()<50.)||d.waves.len()!=2{return Err("arrival source mismatch".into())}
 let mut stage=vec![];for (id,rate,frames,bytes,sha) in [(MUSIC,44100u32,1092170,4368724u64,"ebe8763748f4f7fb0610971cc628581daeed473bab0f5a6845dd74ef4228affb"),(SPEECH,48000,1782178,7128756,"60b9d8dcfd2282f36e6245dd11ef1633153647f1e0a911c120bb5e746e8f15f6")]{
 let w=d.waves.get(id).ok_or("missing arrival clip")?;
 if w.path!=format!("{}.wav",id.replace(':',"_"))||w.bytes!=bytes||w.sample_rate!=rate||w.channels!=2||w.bits!=16||w.sample_frames!=frames||w.sha256!=sha||pcm.iter().any(|(i,_)|i==id){return Err("unexpected original arrival PCM".into())}
 let raw=read_limited(&dir.join("wav").join(&w.path),bytes)?;let clip=Pcm::decode_pinned_source_pcm16(&raw,sha)?;if clip.rate!=rate||clip.channels!=2||clip.interleaved.len()!=2*frames{return Err("arrival WAV geometry differs".into())}stage.push((id.into(),clip));}
 pcm.extend(stage);let hours=d.hours;Ok(Some(Arrival{intro_enabled:true,suppressed:0,cuts:0,data:d,first:First::default(),company:Company::default(),hours,counts:[0;2],nz:[0;2],drop:0,events:vec![]}))
}
impl Arrival{
 pub fn playing(&self,b:&Bank)->bool{b.mixer.has_emitter(SPEAKER)}
 pub fn set_enabled(&mut self,b:&mut Bank,enabled:bool){self.intro_enabled=enabled;if !enabled { b.mixer.stop_emitter(SPEAKER); }}
 pub fn cut(&mut self,b:&mut Bank,eye:[f32;3],right:[f32;3],s:&LiveShip,has_cut:bool)->R<bool>{if b.mixer.stop_emitter(SPEAKER)==0{return Ok(false)}self.cuts+=1;if has_cut{let p=self.data.speaker.world;let pos=s.return_hull_frame().map(|f|f.boarded_transport()).transpose().map_err(|e|e.to_string())?.as_ref().map_or(p,|m|m.point(p));let click=b.clips.prepare(super::ladder_fx::CUT,1.,self.data.speaker.volume)?.moving_linear(SPEAKER+1,None,std::array::from_fn(|i|pos[i]-eye[i]),right,self.data.speaker.near,self.data.speaker.far)?;let _=b.mixer.push(click,None)?;}Ok(true)}
 pub fn session_loaded(&mut self,stats:Option<(i32,bool)>,tick:u64){self.first.loaded(stats,tick)}
 pub fn samples(&mut self,ns:[u32;2]){for(i,n)in ns.into_iter().enumerate(){self.nz[i]+=u64::from(n)}}
 pub fn update(&mut self,b:&mut Bank,s:&LiveShip,tick:u64,quick_open:bool,eye:[f32;3],right:[f32;3],trace:bool)->R<()>{
 let level=s.present_destination().filter(|d|d.serialized_scene=="level7"&&d.level_asset_ref=="sharedassets3.assets:34522").map(|d|d.serialized_level_id);
 let alarm=s.crew_sound_hatch().is_some_and(|(_,a)|a);let music=self.company.due(tick,alarm,level,&mut self.hours);let due=self.first.due(tick,quick_open);if due&&!self.intro_enabled{self.suppressed+=1}let intro=due&&self.intro_enabled;
 if music{let cmd=b.clips.prepare(MUSIC,1.,0.6)?.trace_voice(trace.then_some(8))?;match b.mixer.push(cmd,None)?{QueueResult::Queued{..}=>{self.counts[0]+=1;if trace&&self.events.len()<32{self.events.push(json!({"clip":MUSIC,"tick":tick,"source":self.data.music.source,"level_id":level,"scheduled":self.company.scheduled}));}},QueueResult::DroppedCapacity=>self.drop+=1}}
 if intro||b.mixer.has_emitter(SPEAKER){let p=self.data.speaker.world;let pos=s.return_hull_frame().map(|f|f.boarded_transport()).transpose().map_err(|e|e.to_string())?.as_ref().map_or(p,|m|m.point(p));
 let cmd=b.clips.prepare(SPEECH,1.,self.data.speaker.volume)?.moving_linear(SPEAKER,None,std::array::from_fn(|i|pos[i]-eye[i]),right,self.data.speaker.near,self.data.speaker.far)?.trace_voice(trace.then_some(9))?;
 if intro{match b.mixer.push(cmd,None)?{QueueResult::Queued{..}=>{self.counts[1]+=1;if trace&&self.events.len()<32{self.events.push(json!({"clip":SPEECH,"tick":tick,"source":self.data.speaker.source,"session":self.first.day,"start_tick":self.first.begun,"wait_until":self.first.release}));}},QueueResult::DroppedCapacity=>self.drop+=1}}else{b.mixer.move_emitter(cmd)?;}}
 Ok(())
 }
 pub fn report(&self)->Value{json!({"intro_enabled":self.intro_enabled,"suppressed":self.suppressed,"manual_cuts":self.cuts,"source_first_day":self.first.day,"gordion_music":self.counts[0],"first_day_speech":self.counts[1],"music_nonzero":self.nz[0],"speech_nonzero":self.nz[1],"dropped":self.drop,"events":self.events})}
}
#[cfg(test)]mod tests{use super::*;
 #[test]fn first_menu_gate_dedup_and_saved_slot(){for st in [None,Some((1,false)),Some((0,true))]{let mut f=First::default();f.loaded(st,0);assert!(!f.due(400,false))}
 let mut f=First::default();f.loaded(Some((0,false)),20);assert!(!f.due(349,false));assert!(!f.due(350,true));assert!(!f.due(550,true));assert!(!f.due(551,false));assert!(!f.due(562,false));assert!(f.due(563,false));assert!(!f.due(564,false))}
 #[test]fn only_true_company_alarm_edge_and_no_second_pending(){let mut s=Company::default();let mut h=0;assert!(!s.due(0,true,Some(0),&mut h));assert!(!s.due(1,false,Some(3),&mut h));h=-1;assert!(!s.due(2,true,Some(3),&mut h));h=4;assert!(!s.due(10,false,Some(3),&mut h));assert!(!s.due(11,true,Some(3),&mut h));assert_eq!(h,0);assert!(!s.due(12,false,Some(3),&mut h));assert!(!s.due(13,true,Some(3),&mut h));assert_eq!(s.scheduled,Some(11));assert!(!s.due(70,true,Some(3),&mut h));assert!(s.due(71,true,Some(3),&mut h));assert!(!s.due(72,true,Some(3),&mut h))}
}
