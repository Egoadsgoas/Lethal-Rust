//! One real bell keypress -> exact original bell and optional, independently confirmed Company hatch opening.
//! Does not synthesize threshold decisions, poll a nominal timer to ring the bell, or spawn any monster.
use super::{Bank,Pcm,R,read_limited,local_metadata};use serde::Deserialize;use serde_json::{json,Value};use std::{path::Path,collections::BTreeMap};use lre_original_audio::{Manifest,Wave,mixer::QueueResult};
const IDS:[&str;2]=["sharedassets7.assets:94","sharedassets7.assets:104"];
const HASH:[&str;2]=["80e1aaa2c244437884b2753b0ad3fa8b2defad87ecc284fa8a7c78b8b764802a","943449359d7662a1a71657290dec54e4217715ea28dd290b1e9e0ead876e9255"];
#[derive(Deserialize)]struct E{source:String,transform:String,world:[f32;3],volume:f32,pitch:f32,pan:f32,near:f32,far:f32,rolloff:u8,curve:Vec<[f32;4]>}
#[derive(Deserialize)]struct Data{schema:u32,actuator:String,desk:String,bell:E,gate:E,waves:BTreeMap<String,Wave>}
pub struct Bell{data:Data,last:Option<u64>,lost:u64,counts:[u64;2],nz:[u64;2],dropped:u64,events:Vec<Value>}
pub fn load(folder:&Path,db:&Manifest,pcm:&mut Vec<(String,Pcm)>)->R<Option<Bell>>{
 let dir=folder.join("gordion-bell-fx");if !dir.try_exists().map_err(|e|e.to_string())?{return Ok(None)}
 if !local_metadata(&dir)?.is_dir()||!local_metadata(&dir.join("wav"))?.is_dir(){return Err("unexpected bell data".into())}
 let d:Data=serde_json::from_slice(&read_limited(&dir.join("bindings.json"),32768)?).map_err(|e|e.to_string())?;
 if d.schema!=1||d.desk!="level7:3320"||d.actuator!="level7:3338"||d.bell.source!="level7:3124"||d.bell.transform!="level7:1122"||d.gate.source!="level7:3146"||d.gate.transform!="level7:1456"||d.bell.rolloff!=2||d.gate.rolloff!=1||d.bell.near!=1.||d.bell.far!=40.||d.gate.near!=4.||d.gate.far!=25.||d.waves.len()!=2{return Err("unbound original bell/desk source".into())}
 for e in [&d.bell,&d.gate]{if !e.world.iter().all(|n|n.is_finite()&&n.abs()<100.)||e.world.iter().all(|v|*v==0.)||e.volume!=1.||e.pitch!=1.||e.pan!=1.||e.curve.len()!=2||!e.curve.iter().flatten().all(|n|n.is_finite())||e.curve[0][0]>=e.curve[1][0]{return Err("bad source pose/rolloff".into())}}
 let mut stage=vec![];for(i,id)in IDS.into_iter().enumerate(){let w=d.waves.get(id).ok_or("missing source bell WAV")?;
 if w.sha256!=HASH[i]||w.path!=format!("{}.wav",id.replace(':',"_"))||w.bits!=16||w.channels!=2||w.sample_rate!=48000||w.sample_frames!=[94180,53777][i]||pcm.iter().any(|(s,_)|s==id){return Err("incorrect source bell cue".into())}
 local_metadata(&dir.join("wav").join(&w.path))?;let mut m=db.clone();m.waves.insert(id.into(),w.clone());stage.push((id.into(),Pcm::load(&m,&dir,id)?));}pcm.extend(stage);Ok(Some(Bell{data:d,last:None,lost:0,counts:[0;2],nz:[0;2],dropped:0,events:vec![]}))
}
fn curve(k:&[[f32;4]],t:f32)->f32{let [a,b]=[k[0],k[1]];if t<=a[0]{return a[1]}if t>=b[0]{return b[1]}let h=b[0]-a[0];let u=(t-a[0])/h;let u2=u*u;let u3=u2*u;((2.*u3-3.*u2+1.)*a[1]+(u3-2.*u2+u)*h*a[3]+(-2.*u3+3.*u2)*b[1]+(u3-u2)*h*b[2]).clamp(0.,1.)}
impl Bell{
 pub fn samples(&mut self,stats:[u32;2]){for(i,n)in stats.into_iter().enumerate(){self.nz[i]+=u64::from(n)}}
 /// The gameplay sequence is monotone over this LiveShip lifetime, including subsequent Company visits.
 pub fn update(&mut self,b:&mut Bank,receipt:Option<lre_original_ship_walk::CompanyDeskFrame>,eye:[f32;3],right:[f32;3],tick:u64,trace:bool)->R<()>{
 let Some(f)=receipt else{b.mixer.stop_emitter(0x70_3124);b.mixer.stop_emitter(0x70_3125);return Ok(())};let seq=f.seq;let opened=f.last_press_opened;
 if seq==0{return Ok(())}
 let fresh=!self.last.is_some_and(|p|seq<=p);if fresh{self.lost+=seq.saturating_sub(self.last.unwrap_or(0)).saturating_sub(1);}
 for(i,e)in [&self.data.bell,&self.data.gate].into_iter().enumerate(){let emitter=0x70_3124u64+i as u64;let fire=fresh&&(i==0||opened);if !fire&&!b.mixer.has_emitter(emitter){continue}
 let world=if i==0{if f.audio_position.iter().zip(e.world.iter()).any(|(x,y)|!x.is_finite()||(*x-*y).abs()>1e-4){return Err("native bell/source transform mismatch".into())} f.audio_position}else{e.world};let offset=std::array::from_fn(|j|world[j]-eye[j]);let distance=offset.iter().map(|x|x*x).sum::<f32>().sqrt();let att=if i==0{curve(&e.curve,distance/e.far)}else{(1.-(distance-e.near)/(e.far-e.near)).clamp(0.,1.)};
 let mk=||->R<_>{b.clips.prepare(IDS[i],e.pitch,e.volume)?.moving_linear(emitter,None,offset,right,e.near,e.far)?.stereo_blend(1.,att)?.trace_voice(trace.then_some(10+i))};
 if b.mixer.has_emitter(emitter){b.mixer.move_emitter(mk()?)?;}if fire{match b.mixer.push(mk()?,None)?{QueueResult::Queued{..}=>{self.counts[i]+=1;if trace&&self.events.len()<40{self.events.push(json!({"seq":seq,"tick":tick,"clip":IDS[i],"emitter":e.source,"distance":distance,"atten":att,"world":world,"opened":opened,"visit":f.visit}))}},QueueResult::DroppedCapacity=>self.dropped+=1}}
 }if fresh{self.last=Some(seq)}Ok(())}
 pub fn report(&self)->Value{json!({"desk":self.data.desk,"bell":self.counts[0],"open":self.counts[1],"bell_nonzero":self.nz[0],"open_nonzero":self.nz[1],"unobserved_seq":self.lost,"dropped":self.dropped,"events":self.events})}
}
