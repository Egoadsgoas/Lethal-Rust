//! Local first-quota SilentCalm encounter. A valid physical native bell callback and validated visual bank are required.
use super::{Walk,F,Path};
use crate::jeb_rig::{Rig,Attack,Event,CapsulePose};
use lre_original_gordion_return::{desk_producer as d,desk_patience::{DeskState,Effect,Mood}};
use lre_original_company_sale::placement_random::PlacementRandom;
pub type Pal=[[[f32;12];4];2];
pub(super) struct Runtime{pub(super) ready:bool,rig:Option<Rig>,state:DeskState,attack:Attack,serial:u64,clock:f32,pub(super) frame:Option<(u64,u64,u16)>,last_tick:Option<u16>,closing:Option<f32>,last_collider:Option<u32>,pub(super) hits:u32}
impl Default for Runtime{fn default()->Self{Self{ready:false,rig:None,state:DeskState{patience:3.,door_open:false,attacking:false,grabbing:false,selling:false,items_on_counter:0,since_lowering_patience:0.,since_warning_noise:0.},attack:Default::default(),serial:0,clock:0.,frame:None,last_tick:None,closing:None,last_collider:None,hits:0}}}
impl Runtime{
 pub(super) fn pose(&self)->Option<(u64,u16,Pal)>{let (_,serial,i)=self.frame?;let r=self.rig.as_ref()?;Some((serial,i,[r.pose(0,i)?.bones,r.pose(1,i)?.bones]))}
 pub(super) fn enable(&mut self,root:&Path,ready:bool)->F<()>{
  if ready&&self.rig.is_none(){let data=crate::prepared_input::read_prepared(root,Path::new("ship-walk/jeb-data/silent-calm-explore.bin"),16777216)?;self.rig=Some(Rig::parse(&data)?);}
  self.ready=ready;Ok(())
 }
 fn apply(&mut self,delta:f32,p:&mut d::DeskProducer,rng:&mut PlacementRandom)->F<Effect>{
  let e=self.state.apply_authoritative_change(delta,||{ // Fresh local game stream, never consumed until threshold; unbiased bounded draw.
   loop{rng.range(0.,1.);let x=rng.state()[3];if x<u32::MAX-95{return Some(x%100)}}
  })?;
  match e{Effect::RequestAttackPlayers=>{
   if self.ready&&self.attack.begin(e){self.serial+=1;self.clock=0.;self.last_tick=None;self.closing=None;self.state.patience+=6.;self.last_collider=None;p.native_start_attack_clock();}}
   Effect::RequestCloseDoor=>{p.native_close_silent_calm();self.state.door_open=false;}
   Effect::RequestWarningNoise=>{self.state.since_warning_noise=0.;}
   _=>{}}
  Ok(e)
 }
 pub(super) fn bell(&mut self,p:&mut d::DeskProducer,b:&d::BellEffect,rng:&mut PlacementRandom)->F<()>{
  if b.opened_source_door{self.state.since_lowering_patience=2.6;self.state.door_open=true;return Ok(())}
  if !self.ready||!b.listener_received||!matches!(p.cursor().phase,d::Phase::Opening|d::Phase::Open){return Ok(())}
  self.state.items_on_counter=p.native_counter_count();self.state.door_open=true;
  let m=Mood{desires_silence:true,must_wake:true,irritability:0.4};
  if let Some(delta)=self.state.post_wake_noise_change(m,b.noise.noise_id,p.native_listener_distance(),b.noise.loudness)?{self.apply(delta,p,rng)?;}Ok(())
 }
 pub(super) fn idle(&mut self,p:&mut d::DeskProducer,rng:&mut PlacementRandom)->F<()>{self.state.items_on_counter=p.native_counter_count();self.state.door_open=true;let old=self.state.patience;p.native_restart_idle();self.apply(-0.4,p,rng)?;if old-0.4>0.{p.native_close_silent_calm();self.state.door_open=false;} Ok(())}
 pub(super) fn advance(&mut self,walk:&mut Walk,p:&mut d::DeskProducer,visit:u64,dt:f32)->F<bool>{
  self.state.since_lowering_patience+=dt;self.state.since_warning_noise+=dt;
  if let Some(t)=self.closing{if t<=dt{p.native_close_silent_calm();self.closing=None;self.state.door_open=false;}else{self.closing=Some(t-dt);}}
  if !self.ready{return Ok(false)} if !self.attack.busy(){self.frame=None;return Ok(false)}
  let active=self.attack.edge_time().is_some();if !active{self.frame=None;}
  let dim=walk.dims();let player=CapsulePose{center:walk.center,height:dim.height,radius:dim.radius};
  self.clock+=dt;
  if self.clock>0.3{self.clock=0.;return Err("invalid company simulation timestep".into())}
  while self.clock+1e-6>=1./60.{
   self.clock=(self.clock-1./60.).max(0.);let current=self.attack.edge_time();let owner_alive=walk.local_hp.as_ref().is_some_and(|h|h.can_die());
   let event=self.attack.tick(self.rig.as_ref().ok_or("unvalidated company rig")?,player,owner_alive)?;
   if let Some(i)=current{self.frame=Some((visit,self.serial,i));self.last_tick=Some(i);}
   match event{Event::Contact{collider,..}=>self.last_collider=Some(collider),Event::LocalGrabKill=>{
    if let Some(h)=walk.local_hp.as_mut(){if h.confirm_company_grab(self.last_collider.ok_or("unbound source killer")?){walk.gait.walking=false;walk.gait.sprinting=false;walk.jump.jumping=false;walk.old_fall=0.;walk.force=[0.;3];self.hits+=1;}}
   },_=>{}}
   if current.is_some() && self.attack.edge_time().is_none(){self.state.attacking=false;self.closing=Some(1.);}
  }
  if active{p.native_advance_attack(dt);}Ok(active)
 }
}