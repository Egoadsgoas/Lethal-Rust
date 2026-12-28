use lre_original_audio::cues::{CueBank, DoorFrameAudio, LandingAudio, NodeAudio, ShopAudio};
use serde::Deserialize;
use std::{fs, path::Path};
#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum C {
    Door {
        now: f32,
        started: f32,
        pitch: f32,
    },
    Alert {
        pitch: f32,
    },
    Shop {
        node: String,
        local: bool,
        pitch: f32,
    },
}
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let bank = CueBank::load(Path::new(&args[0]))?;
    let cases: Vec<C> = serde_json::from_slice(&fs::read(&args[1])?)?;
    let result=cases.into_iter().map(|c|->Result<serde_json::Value,String>{
 let out=match c{
 C::Door{now,started,pitch}=>{let mut a=LandingAudio::default();a.begin(1);
  serde_json::json!({"state":null,"cue":a.from_door_frame(&bank,DoorFrameAudio{visit:1,clip:&bank.source.actuator.animation_clip,clip_seconds:bank.source.actuator.animation_event_s,actor_started_s:started,actor_now_s:now,source_pitch:Some(pitch),random_pitch:Some(1.0)})?})},
 C::Alert{pitch}=>{let mut a=LandingAudio::default();a.begin(1);serde_json::json!({"state":null,"cue":a.original_pre_open(&bank,1,Some(pitch))?})},
 C::Shop{node,local,pitch}=>{let mut a=ShopAudio::default();match a.node_loaded(&bank,1,&node,Some(pitch))?{
  NodeAudio::WaitForDelivery{transition,index}=>serde_json::json!({"state":index,"cue":a.deliver(&bank,transition,index,local,Some(pitch))?}),
  NodeAudio::Immediate{cue}=>serde_json::json!({"state":null,"cue":cue}),
  _=>serde_json::json!({"state":null,"cue":null}),
 }}
 };
 Ok(out)
 }).collect::<Result<Vec<_>,_>>()?;
    println!("{}", serde_json::to_string(&result)?);
    Ok(())
}
