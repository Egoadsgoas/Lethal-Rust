//! Optional user-provided licensed music. The public client never loads stock music.
use super::super::{
    media_device::{Block,HZ},
    user_media::{read_limited,local_metadata,valid_file},
};
use lre_original_audio::{pcm::Pcm,mixer::{Channels,LoopResult,Mixer,OutputSpec,PreparedClips}};
use serde::Deserialize;
use serde_json::{json,Value};
use std::{path::Path,sync::Arc};
type R<T>=Result<T,String>;
const ID:&str="user-menu-music";
const VOICE:u64=0x14840465;
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Binding {
 schema:u32,licensed_by_user:bool,file:String,sha256:String,volume:f32
}
pub(super) struct MenuTrack {
 clips:Arc<PreparedClips>,mixer:Mixer,volume:f32,active:bool,age:u32,started:bool,starts:u64,stops:u64,
 frames:u64,nonzero:u64,clipped:u64,loop_frames:u64,peak:f32,total_frames:u64,sha256:String,
}
impl MenuTrack {
 pub fn load(root:&Path,master:f32)->R<Option<Self>>{
  let dir=root.join("user-media");
  let manifest=dir.join("menu-music.json");
  if !manifest.try_exists().map_err(|e|e.to_string())? {return Ok(None)}
  if !local_metadata(&dir)?.is_dir(){return Err("invalid user-media directory".into())}
  let d:Binding=serde_json::from_slice(&read_limited(&manifest,16384)?).map_err(|e|e.to_string())?;
  if d.schema!=1||!d.licensed_by_user||!valid_file(&d.file)||!(0.0..=1.0).contains(&d.volume)
     ||d.sha256.len()!=64||!d.sha256.bytes().all(|c|c.is_ascii_digit()||matches!(c,b'a'..=b'f')){
   return Err("invalid explicit licensed menu music profile".into())
  }
  let bytes=read_limited(&dir.join(&d.file),8*1024*1024)?;
  let clip=Pcm::decode_pinned_source_pcm16(&bytes,&d.sha256)?;
  if clip.rate!=HZ||clip.channels!=2||clip.interleaved.len()<2 {return Err("licensed menu music must be stereo 48 kHz PCM16".into())}
  let total_frames=clip.interleaved.len() as u64/2;
  let clips=PreparedClips::from_pcm(vec![(ID.into(),clip)])?;
  let mut mixer=Mixer::new(clips.clone(),OutputSpec{rate:HZ,channels:Channels::Stereo,voice_limit:2})?;
  mixer.set_master(master)?;
  Ok(Some(Self{clips,mixer,volume:d.volume,active:false,age:0,started:false,starts:0,stops:0,frames:0,nonzero:0,clipped:0,loop_frames:0,peak:0.,total_frames,sha256:d.sha256}))
 }
 pub fn active(&self)->bool{self.active}
 pub fn enter(&mut self){
  if self.active{return}
  self.active=true;self.age=0;
 }
 pub fn exit(&mut self){
  if self.started&&self.mixer.stop_loop(VOICE){self.stops+=1;}
  self.active=false;self.started=false;self.age=0;
 }
 /// A 60Hz independent main-menu media block, never advances the game clock.
 /// Returns None during pause menus or after Play.
 pub fn frame(&mut self,gain:f32,trace:bool)->R<Option<Block>>{
  if !self.active{return Ok(None)}
  let played=self.started;
  if self.age>=6&&!self.started {
   let cmd=self.clips.prepare(ID,1.,self.volume)?;
   match self.mixer.start_loop(VOICE,cmd,None)?{
    LoopResult::Started{..}=>{self.started=true;self.starts+=1;}
    LoopResult::AlreadyActive=>return Err("duplicate menu voice".into()),
    LoopResult::DroppedCapacity=>return Err("menu audio voice not started".into()),
   }
  }
  self.age=self.age.saturating_add(1);
  let mut block:Block=[0.;1600];
  let stats=self.mixer.render_f32(&mut block)?;
  self.frames+=stats.frames as u64;self.clipped+=stats.clipped_samples as u64;
  if self.started{self.loop_frames+=stats.frames as u64;}
  if !gain.is_finite()||!(0.0..=1.0).contains(&gain){return Err("invalid menu volume".into())}
  for sample in &mut block{
   *sample*=gain;
   if trace{self.nonzero+=u64::from(*sample!=0.);self.peak=self.peak.max(sample.abs());}
  }
  if !played && self.age<=6 && block.iter().any(|x|*x!=0.) {
      return Err("main menu audio started before scheduled delay".into())
  }
  Ok(Some(block))
 }
 pub fn report(&self)->Value{
  json!({"source_clip":ID,"source_sha256":self.sha256,"licensed_by_user":true,"volume":self.volume,"active":self.active,"playing":self.started,
   "starts":self.starts,"stops":self.stops,"mixed_frames":self.frames,"source_loop_frames":self.loop_frames,
   "loop_wraps":self.loop_frames/self.total_frames,"nonzero_samples":self.nonzero,"clipped_samples":self.clipped,"peak":self.peak})
 }
}
#[cfg(test)]mod tests{
 use super::*;
 #[test]
 #[ignore="requires explicit user-provided licensed test media"]
 fn licensed_menu_audio_delay_loop_gain_and_exit(){
  let q=std::env::var_os("LRE_QA_FIXTURE_ROOT").map(std::path::PathBuf::from);
  let root=q.as_deref().expect("explicit licensed QA fixture root");
  let Some(mut t)=MenuTrack::load(root,1.).unwrap()else{panic!("licensed menu music missing")};
  assert!(t.frame(1.,true).unwrap().is_none());
  t.enter();
  for _ in 0..6{assert!(t.frame(1.,true).unwrap().unwrap().iter().all(|s|*s==0.))}
  for _ in 0..1000{t.frame(1.,true).unwrap();}
  assert_eq!(t.starts,1);assert!(t.nonzero>0&&t.loop_frames>0&&t.clipped==0);
  assert!(t.frame(0.,true).unwrap().unwrap().iter().all(|s|*s==0.));
  t.exit();assert_eq!(t.stops,1);assert!(t.frame(1.,true).unwrap().is_none());
  println!("{}",t.report());
 }
}