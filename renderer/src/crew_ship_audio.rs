//! Source-owned StartOfRound shipMotorAudio :4453 and hatch AudioSource :4464.
//! Playback is private to the local game. No score, speech or periodic substitute is invented.
use super::{Bank,Pcm,R,read_limited,local_metadata};
use lre_original_audio::{Manifest,Wave,mixer::{MixCommand,LoopResult,QueueResult}};
use lre_original_ship_walk::LiveShip;
use serde::Deserialize;use serde_json::{json,Value};use std::{path::Path,collections::BTreeMap};
type P=[f32;3];const MOTOR:&str="sharedassets3.assets:1548";const ALERT:&str="sharedassets3.assets:1594";const HATCH:&str="sharedassets3.assets:1779";const ID:u64=0x34453;const GATE:u64=0x34464;
#[derive(Deserialize)]struct E{source:String,transform:String,world:P,near:f32,far:f32,gain:f32,pitch:f32,pan_curve:Vec<[f32;4]>,gain_curve:Vec<[f32;4]>}
#[derive(Deserialize)]struct Data{schema:u32,motor:E,hatch:E,waves:BTreeMap<String,Wave>}
pub struct Crew{d:Data,gain:f32,pitch:f32,in_room:bool,elevator:bool,alarm:bool,cursor:Option<(String,f64)>,counts:[u64;3],dropped:u64,nz:[u64;2],phase:&'static str,log:Vec<Value>,min:f32,max:f32,states:BTreeMap<&'static str,u64>}
fn curve(c:&[[f32;4]],t:f32)->f32{if t<=c[0][0]{return c[0][1].clamp(0.,1.)}for pair in c.windows(2){let(a,b)=(pair[0],pair[1]);if t<=b[0]{let h=b[0]-a[0];let u=(t-a[0])/h;let u2=u*u;let u3=u2*u;return ((2.*u3-3.*u2+1.)*a[1]+(u3-2.*u2+u)*h*a[3]+(-2.*u3+3.*u2)*b[1]+(u3-u2)*h*b[2]).clamp(0.,1.)}}c.last().unwrap()[1].clamp(0.,1.)}
pub fn load(folder:&Path,db:&Manifest,pcm:&mut Vec<(String,Pcm)>)->R<Option<Crew>>{
 let dir=folder.join("crew-fx");if !dir.try_exists().map_err(|e|e.to_string())?{return Ok(None)}
 if !local_metadata(&dir)?.is_dir()||!local_metadata(&dir.join("wav"))?.is_dir(){return Err("invalid crew source directory".into())}
 let d:Data=serde_json::from_slice(&read_limited(&dir.join("bindings.json"),32*1024)?).map_err(|e|e.to_string())?;
 if d.schema!=1||d.motor.source!="level3:4453"||d.motor.transform!="level3:2572"||d.motor.near!=15.||d.motor.far!=50.||d.motor.pitch!=1.||d.motor.gain!=0.277||d.hatch.source!="level3:4464"||d.hatch.transform!="level3:2617"||d.hatch.gain!=0.602||d.hatch.far!=25.||d.hatch.pitch!=1.{return Err("invalid v81 crew audio bindings".into())}
 for e in [&d.motor,&d.hatch]{if !e.world.iter().all(|v|v.is_finite()&&v.abs()<500.){return Err("source pose".into())}for c in [&e.pan_curve,&e.gain_curve]{if c.is_empty()||c.len()>12||!c.iter().flatten().all(|v|v.is_finite())||!c.windows(2).all(|p|p[0][0]<p[1][0]){return Err("invalid source audio curve".into())}}}
 let c:serde_json::Value=serde_json::from_slice(&read_limited(&folder.join("cues-manifest.json"),128*1024)?).map_err(|e|e.to_string())?;
 if c["alert"]["clip"]!=ALERT||c["actuator"]["clip"]!=HATCH||c["actuator"]["receiver"]!="level3:6998"||c["actuator"]["animation_clip"]!="sharedassets3.assets:1272"||c["actuator"]["randomize_pitch"]!=false{return Err("invalid v81 hatch refs".into())}
 let w=d.waves.get(MOTOR).ok_or("missing ship motor")?;let mut staged=vec![];
 for (id,w,where_) in [(MOTOR,w.clone(),dir.as_path()),(ALERT,serde_json::from_value(c["waves"][ALERT].clone()).map_err(|e|e.to_string())?,folder),(HATCH,serde_json::from_value(c["waves"][HATCH].clone()).map_err(|e|e.to_string())?,folder)] {
  if w.bytes>4*1024*1024||w.path!=format!("{}.wav",id.replace(':',"_"))||pcm.iter().any(|(i,_)|i==id){return Err("invalid crew WAV".into())}
  local_metadata(&where_.join("wav").join(&w.path))?;let mut m=db.clone();m.waves.insert(id.into(),w);staged.push((id.into(),Pcm::load(&m,where_,id)?));
 }
 pcm.extend(staged);let gain=d.motor.gain;let pitch=d.motor.pitch;
 Ok(Some(Crew{d,gain,pitch,in_room:true,elevator:true,alarm:false,cursor:None,counts:[0;3],dropped:0,nz:[0;2],phase:"",log:vec![],min:f32::MAX,max:0.,states:BTreeMap::new()}))
}
impl E{
 fn command(&self,bank:&Bank,id:&str,pitch:f32,gain:f32,position:P,eye:P,right:P,linear:bool,lane:Option<usize>)->R<(MixCommand,f32)>{
 let off=std::array::from_fn(|i|position[i]-eye[i]);let distance=off.iter().map(|x|x*x).sum::<f32>().sqrt();let t=distance/self.far;
 let att=if linear{(1.-(distance-self.near)/(self.far-self.near)).clamp(0.,1.)}else{curve(&self.gain_curve,t)};
 let cmd=bank.clips.prepare(id,pitch,gain)?.moving_linear(if linear{ID}else{GATE},None,off,right,self.near,self.far)?.stereo_blend(curve(&self.pan_curve,t),att)?.trace_voice(lane)?;
 Ok((cmd,distance))
 }
}
impl Crew{
 pub fn samples(&mut self,stats:[u32;8]){for(i,l)in [3,4].into_iter().enumerate(){self.nz[i]+=u64::from(stats[l]);}}
 pub fn update(&mut self,b:&mut Bank,s:&LiveShip,tick:u64,eye:P,right:P,trace:bool)->R<()>{
 let returned=s.return_phase();let stable=s.stable_orbit_checkpoint().is_some();
 let orbit=stable||(s.crew_landing_clip_time().is_none()&&!s.landed_scene()&&returned.is_none());
 let (open,alarm)=s.crew_sound_hatch().unwrap_or((false,false));
 if s.on_ground(){if let Some([o,i,base,inner])=s.ship_sound_membership(){if o!=self.elevator{self.elevator=o;if !o{self.in_room=false}}else if o{self.in_room=i}
 if !self.elevator&&base{self.elevator=true;if inner{self.in_room=true}}}}
 let state=if orbit{"orbit"}else if s.is_inside_factory(){"factory"}else if returned.is_some(){"return"}else if !s.landed_scene(){"landing"}else if self.in_room{"landed.ship"}else{"exterior"};
 let target=if orbit{0.05}else if !self.in_room{0.6}else if !open{0.15}else{0.35};
 self.gain+=(target-self.gain)*if orbit{2./60.}else{4./60.};self.pitch+=((if orbit{0.87}else{1.})-self.pitch)*if orbit{0.35/60.}else{0.45/60.};
 let transport=s.return_hull_frame().map(|f|f.boarded_transport()).transpose().map_err(|e|e.to_string())?;
 let point=|e:&E|transport.as_ref().map_or(e.world,|m|m.point(e.world));
 let (cmd,distance)=self.d.motor.command(b,MOTOR,self.pitch,self.gain,point(&self.d.motor),eye,right,true,trace.then_some(3))?;
 self.min=self.min.min(distance);self.max=self.max.max(distance);
 if !b.mixer.has_emitter(ID){match b.mixer.start_loop(ID,cmd,None)?{LoopResult::Started{..}=>self.counts[0]+=1,LoopResult::DroppedCapacity=>self.dropped+=1,LoopResult::AlreadyActive=>{}}}else{b.mixer.retune_loop(cmd)?;}
 if trace{*self.states.entry(state).or_default()+=1;if state!=self.phase&&self.log.len()<60{self.log.push(json!({"phase":state,"tick":tick,"source_distance":distance,"target_gain":target,"pitch":self.pitch,"in_hangar":self.in_room,"door_open":open}));}}self.phase=state;
 // First alert: the coroutine enters WaitForSeconds(.8). The actuator is a separate :1272 event.
 let alert=alarm&&!self.alarm;self.alarm=alarm;
 let mut actuator=false;
 if let Some(fr)=s.door_collision_frame(){
  let t=fr.sampled_seconds;let same=self.cursor.as_ref().is_some_and(|(k,old)|k==&fr.source_clip&&t>=*old);
  let prev=if same{self.cursor.as_ref().unwrap().1}else{0.};
  actuator=fr.source_clip=="sharedassets3.assets:1272"&&prev<0.01666666753590107&&t>=0.01666666753590107&&tick>=120;
  self.cursor=Some((fr.source_clip.clone(),t));
 }else{self.cursor=None}
 for(id,fire,index)in [(ALERT,alert,1usize),(HATCH,actuator,2)]{if fire{
 let (cmd,_)=self.d.hatch.command(b,id,1.,self.d.hatch.gain,point(&self.d.hatch),eye,right,false,trace.then_some(4))?;
 match b.mixer.push(cmd,None)?{QueueResult::Queued{..}=>{self.counts[index]+=1;if trace&&self.log.len()<60{self.log.push(json!({"hatch_clip":id,"tick":tick,"source":self.d.hatch.source}));}},QueueResult::DroppedCapacity=>self.dropped+=1}
 }}
 Ok(())}
 pub fn report(&self)->Value{json!({"motor_source":self.d.motor.source,"motor_clip":MOTOR,"hatch_source":self.d.hatch.source,"starts":self.counts[0],"opening_alert":self.counts[1],"hatch_actuator":self.counts[2],"isolated_motor_nz":self.nz[0],"isolated_hatch_nz":self.nz[1],"dropped":self.dropped,"phases":self.states,"events":self.log,"distance_range":[self.min,self.max],"end_gain":self.gain,"end_pitch":self.pitch})}
}

