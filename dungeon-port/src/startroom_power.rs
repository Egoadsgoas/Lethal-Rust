//! Factory StartRoom's sole tagged lamp. Not lighting for all Factory props.
//! Gameplay supplies an observed completion/entrance boundary, a coherent scaled frame clock and
//! actual animator update callbacks. Seconds since room creation deliberately cannot turn it on.
use super::{entrance::EntranceScene,FactoryEcs};use crate::{check,read,ExplicitLevelRandom,F};
use crate::entry::second::continuation::branches::final_proxy::MatchedFinalProxies;
use std::path::Path;
#[derive(Clone,Copy,Debug)]pub struct PowerFrame {pub frame:u64,pub scaled_begin:f64,pub scaled_end:f64}
#[derive(Clone,Copy,Debug,PartialEq,Eq)]pub enum LampInvalidation{PowerSwitched,Flicker,GenerationLost,AuthorityLost,ClockDiscontinuity}
#[derive(Clone,Copy,Debug)]enum Stage{WaitOneFrame,Pass{divisor:u8,resume_at:f64},Stopped}
pub struct StartRoomLightingSource{off:bool,on:bool}
impl StartRoomLightingSource{
 pub fn load(sidecar:&Path)->F<Self>{
 let j=read(sidecar)?;let l=&j["startRoomLight"];let st=l["states"].as_array().ok_or("missing original lamp clips")?;
 check(j["schema"]==1 && l["light"]=="sharedassets3.assets:32646" && l["animator"]=="sharedassets3.assets:32447" && l["controller"]=="sharedassets1.assets:2551" && l["defaultOn"]==false && l["defaultStateIndex"]==0 && l["tags"][1]["name"]=="PoweredLight" && l["tags"][2]["id"]==0,"authored start-room lamp source mismatch")?;
 check(st.len()==2 && st.iter().zip([("sharedassets1.assets:1575",false),("sharedassets1.assets:1576",true)]).all(|(s,(clip,v))|s["clip"]==clip && s["bindingChannel"]==0 && s["path"]=="Light" && s["field"]=="GameObject.m_IsActive" && s["keys"]==serde_json::json!([[0.0,v]])),"wrong source lamp animation bindings")?;
 Ok(Self{off:st[0]["keys"][0][1].as_bool().unwrap(),on:st[1]["keys"][0][1].as_bool().unwrap()})
 }
}
fn valid(f:PowerFrame)->bool{f.scaled_begin.is_finite() && f.scaled_end.is_finite() && f.scaled_begin>=0. && f.scaled_end>=f.scaled_begin}
/// Matches the installed RoundManager + seeded System.Random decision, not a random cosmetic choice.
pub fn initial_power_request(map_seed:i32)->bool {ExplicitLevelRandom::new(map_seed.wrapping_add(3)).next_double()>=0.07999999821186066}
pub struct StartRoomPower {map_seed:i32,last:PowerFrame,startup_due:Option<f64>,stage:Stage,wave_on:bool,command:Option<bool>,sample:Option<bool>,invalid:bool,off:bool,on:bool}
impl StartRoomPower{
 /// Call ONLY from the real initial client/host level-finish lifecycle AFTER RefreshLightsList and
 /// waitForMainEntranceTeleportToSpawn resolves main entry. Never call just because a mesh was loaded.
 pub fn on_original_start_boundary(src:&StartRoomLightingSource,layout:&MatchedFinalProxies,world:&FactoryEcs,entry:&EntranceScene,f:PowerFrame)->F<Self>{
 check(valid(f),"invalid starting scaled clock")?;let lamp_host=world.tiles.iter().any(|(&e,t)|world.source_slot(e)==Some(1) && t.prefab=="sharedassets3.assets:2840");
 check(world.certified_map_seed()==Some(layout.map_seed()) && lamp_host && layout.room(1).is_some_and(|r|r.placement().prefab=="sharedassets3.assets:2840") && world.tiles.len()==layout.iter().count() && entry.target("level4:5053").is_some_and(|ep|ep.component=="sharedassets1.assets:18289"),"cannot start lamp without room/lifecycle linkage")?;
 Ok(Self{map_seed:layout.map_seed(),last:f,startup_due:Some(f.scaled_end+6.),stage:Stage::WaitOneFrame,wave_on:false,command:Some(false),sample:None,invalid:false,off:src.off,on:src.on})
 }
 /// One engine-frame call BEFORE sampling this animator. skipped frames are not fast-forwarded.
 /// A wait starts at the end of the yielding frame and resumes on the first *later* eligible frame.
 pub fn advance_frame(&mut self,f:PowerFrame)->F<()>{
 if self.invalid{return Err("source lamp invalidated".into())}
 if !valid(f) || self.last.frame.checked_add(1)!=Some(f.frame) || (self.last.scaled_end-f.scaled_begin).abs()>1e-8{self.invalidate(LampInvalidation::ClockDiscontinuity);return Err("dropped/discontinuous light coroutine frame".into())}
 self.last=f;
 // Never assume a BreakerBox exists when the uncommon branch is selected. Startup initially
 // commanded OFF, but a peer/server might change it; only classify the deterministic positive branch.
 if self.startup_due.is_some_and(|d|f.scaled_begin>=d){
  self.startup_due=None;
  if !initial_power_request(self.map_seed){self.invalidate(LampInvalidation::PowerSwitched);return Ok(())}
  self.wave_on=true;self.stage=Stage::WaitOneFrame;return Ok(());
 }
 let divisor=match self.stage{Stage::WaitOneFrame=>4,Stage::Pass{divisor,resume_at} if f.scaled_begin>=resume_at=>divisor,_=>return Ok(())};
 if divisor==1{self.command=Some(self.wave_on);self.stage=Stage::Stopped;}
 else{
  // Registration order/length are not observed. Early progressive partial samples are unknown.
  if self.wave_on{self.command=None;self.sample=None;}
  self.stage=Stage::Pass{divisor:divisor-1,resume_at:f.scaled_end+f64::from(0.03f32)};
 }
 Ok(())
 }
 /// Call *after* this lamp's native animator reached its update boundary. Both source clips set
 /// the Light child active bit at zero; source transitions On↔Off have zero duration and no exit time.
 pub fn on_animator_sample(&mut self,frame:u64)->F<Option<bool>>{
 if self.invalid{return Ok(None)} if frame!=self.last.frame{self.invalidate(LampInvalidation::ClockDiscontinuity);return Err("wrong lamp animator frame".into())}
 self.sample=self.command.map(|b|if b{self.on}else{self.off});Ok(self.sample)
 }
 pub fn sample(&self)->Option<bool>{if self.invalid{None}else{self.sample}}
 /// Unknown state is sticky; a fresh actual generation is needed to establish the startup contract again.
 pub fn invalidate(&mut self,_reason:LampInvalidation){self.invalid=true;self.sample=None;self.command=None;}
}

