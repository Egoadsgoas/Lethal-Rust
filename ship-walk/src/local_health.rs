//! Local mission owner only. No health is manufactured for the network client, editor or ship viewer.
use lre_original_movement::vitals::{ordinary_landing_damage,Damage,DeathGate,PlayerVitals};
#[derive(Clone,Debug)]
pub(super) struct LocalHealth {
 pub state:PlayerVitals,
 round_seconds:f32,
 pub doors_live:bool,
 regen:f32,
 pub hits:u32,
 pub cause:Option<(&'static str,String,f32,i32)>,
}
impl LocalHealth {
 pub fn new(sprint:f32)->Result<Self,&'static str>{
  Ok(Self{state:PlayerVitals::fresh(sprint)?,round_seconds:0.,doors_live:false,regen:0.,hits:0,cause:None})
 }
 pub fn observe_round(&mut self,active:bool,doors:bool,dt:f32){
  if active{self.round_seconds+=dt;}else{self.round_seconds=0.;}
  self.doors_live=active&&doors;
 }
 pub(super) fn can_die(&self)->bool{!self.state.is_dead&&self.doors_live&&self.round_seconds>=2.}
 pub(super) fn confirm_company_grab(&mut self,collider:u32)->bool{
  if !self.can_die()||!self.state.confirm_death(){return false}
  let was=self.state.health;self.state.health=0;self.cause=Some(("CompanyMonster",format!("level7:{collider}"),0.,was));self.hits=self.hits.saturating_add(1);true
 }
 /// The caller must have a query-observed contact for this unique native event.
 pub(super) fn weather_blast(&mut self,event:super::weather_live::Impact,effect:super::weather_live::BlastContact,meter:f32)->Result<bool,&'static str>{
  use super::weather_live::{BlastContact,Hazard};
  if !self.can_die()||effect==BlastContact::None{return Ok(false)}
  let source=match event.hazard{Hazard::Lightning=>"StormyWeather",Hazard::Meteor=>"MeteorShower"};
  let h0=self.state.health;self.state.sprint_meter=meter;
  let gate=DeathGate{owner:true,allow_local_player_death:true,test_room:false,time_since_round_started:self.round_seconds,ship_doors_enabled:self.doors_live};
  let killed=match effect{
    BlastContact::Death=>{self.state.health=0;self.state.confirm_death()},
    BlastContact::Damage(amount)=>{let hit=self.state.damage(gate,Damage{amount,has_damage_sfx:true,call_rpc:false,fall_damage:false,death_animation:0,in_special_interact_animation:false,two_handed_animation:false})?;hit.is_some_and(|x|x.request_kill)&&self.state.confirm_death()},
    BlastContact::None=>false,
  };
  if self.state.health!=h0||killed{self.hits=self.hits.saturating_add(1);self.cause=Some(("Blast",format!("{source}:{}",event.id),0.,h0-self.state.health));}Ok(killed)
 }
 pub fn recover(&mut self,dt:f32){
  if self.state.is_dead||self.state.health==0||self.state.health>=20{return}
  if self.regen<=0.{self.regen=1.;self.state.health+=1;
   if self.state.health>=20{self.state.critically_injured=false;self.state.bleeding_heavily=false;}
  }else{self.regen-=dt}
 }
 pub fn impact(&mut self,speed:f32,ground:&str,meter:f32,two_handed:bool)->Result<bool,&'static str>{
  // Normal capsule movement has neither a running jetpack nor external Y forces:
  // capped/uncapped speeds coincide at all four damage thresholds. Only called for
  // a transition from airborne to an actual walkable supporting collider, once.
  let Some(amount)=ordinary_landing_damage(speed,speed,speed< -35.,false)? else{return Ok(false)};
  self.state.sprint_meter=meter;
  let gate=DeathGate{owner:true,allow_local_player_death:true,test_room:false,
   time_since_round_started:self.round_seconds,ship_doors_enabled:self.doors_live};
  let Some(hit)=self.state.damage(gate,Damage{amount,has_damage_sfx:true,call_rpc:false,
   fall_damage:false,death_animation:0,in_special_interact_animation:false,two_handed_animation:two_handed})? else{return Ok(false)};
  self.hits=self.hits.saturating_add(1);self.cause=Some(("Gravity",ground.to_owned(),speed,amount));
  // Local control loss is committed by the owner after the checked damage transition, below.
  Ok(hit.request_kill)
 }
}
