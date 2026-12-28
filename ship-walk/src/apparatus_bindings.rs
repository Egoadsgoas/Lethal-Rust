//! Hooks in the actual interactive solo player, not a separate item simulator.
use super::*;
use crate::apparatus_live::{self as a,Side};
use lre_original_player_animator::{ItemAnimation,Write};
const HOLD:ItemAnimation<'static>=ItemAnimation{grab:"HoldLung",pocket:"",two_handed_animation:true};
impl LiveShip{
 fn apparatus_side(&self)->Side{if self.is_inside_factory(){Side::Factory}else if self.ship_presence.0{Side::Ship}else{Side::Moon}}
 pub fn apparatus_slot(&self)->Option<u8>{self.apparatus.selected().map(|t|t.1)}
 pub fn apparatus_held(&self)->bool{self.apparatus.selected().is_some()}
 pub fn apparatus_presentations(&self)->Vec<a::ApparatusPresentation>{let frames=self.apparatus.frames(self.apparatus_side());
  #[cfg(feature="live-return")] if let Some((_,t))=self.return_actor_basis(){return frames.into_iter().map(|mut f|{if let a::ApparatusPose::World{position,rotation_xyzw}=f.pose{
    // BoardedTransport is the moving hull's validated rigid displacement. Source landing frame is stationary.
    let [x,y,z,w]=rotation_xyzw;let mut basis=[[0.;3];3];for i in 0..3{let mut dir=[0.;3];dir[i]=1.;basis[i]=t.direction(dir);}
    let p=t.point(position);let rot=q_from_axes(basis);f.pose=a::ApparatusPose::World{position:p,rotation_xyzw:qmul(rot,[x,y,z,w])};}f}).collect();}
  frames}
 pub fn apparatus_scrap_inventory(&self)->Vec<a::ApparatusScrapInventory>{
  let bounds=self.walking.s.world.world_bounds("level3:4288");
  self.apparatus.inventory(self.ship_presence.0&&!self.is_inside_factory(),|p|bounds.is_some_and(|[lo,hi]|(0..3).all(|i|lo[i]<=p[i]&&p[i]<=hi[i])))}
 pub fn mark_apparatus_scanned(&mut self,id:u64)->bool{self.apparatus.mark_scanned(id)}
 pub fn apparatus_receipt(&self)->serde_json::Value{self.apparatus.receipt()}
 pub fn aimed_apparatus(&self)->Option<(u64,f32)>{self.targeted_apparatus().map(|(id,_,d)|(id,d))}
 fn targeted_apparatus(&self)->Option<(u64,Vec3,f32)>{
  if self.interact_open||self.ladder_active()||self.session.locks_movement()||self.apparatus_held(){return None}
  let TerminalMode::Mission(m)=&self.session else{return None};if !m.landed()||!m.supply.can_reserve_two_hand(){return None}
  let blocker=self.current_interact_source().ok()?.map(|(_,d)|d);
  let (id,p,d)=self.apparatus.aimed(self.apparatus_side(),self.view.eye,sub(self.view.look,self.view.eye),self.walking.s.grab_distance,blocker)?;
  if self.walking.line_blocked(self.view.eye,add(p,[0.,0.16,0.]),1<<30).ok()?{return None}Some((id,p,d))
 }
 pub fn interact_apparatus(&mut self)->F<Option<u8>>{
  let Some((id,_,_))=self.targeted_apparatus()else{return Ok(None)};
  let inside=self.is_inside_factory();let TerminalMode::Mission(m)=&mut self.session else{return Ok(None)};let previous=m.supply.selected_instance();
  let Some(slot)=m.supply.held_items_mut().reserve_two_hand(id,inside)else{return Ok(None)};
  if !self.apparatus.grab(id,slot){m.supply.held_items_mut().release_two_hand(id);return Err("source inventory/actor ownership conflict".into())}
  self.walking.carried_extra=(self.apparatus.selected().unwrap().2-1.+m.supply.pro_weight()).clamp(0.,9.);
  lre_original_player_animator::item_begin(HOLD,|w|self.walking.pending_stance_writes.push(w));
  lre_original_player_animator::item_equip_slot(previous.map(|_|ItemAnimation::default()),Some(HOLD),|w|self.walking.pending_stance_writes.push(w));
  Ok(Some(slot))
 }
 pub fn discard_apparatus(&mut self,world_pos:Vec3,rotation:[f32;4])->F<Option<u64>>{
  let Some((id,_,_,offset))=self.apparatus.selected()else{return Ok(None)};
  if self.interact_open||self.ladder_active()||self.session.locks_movement()||!self.landed_scene(){return Ok(None)}
  let Some(target)=self.source_item_drop_target(world_pos,offset)?else{return Ok(None)};
  let side=if self.is_inside_factory(){Side::Factory}else if self.walking.s.world.world_bounds("level3:4288").is_some_and(|[lo,hi]|(0..3).all(|i|lo[i]<=target[i]&&target[i]<=hi[i])){Side::Ship}else{Side::Moon};
  let TerminalMode::Mission(m)=&mut self.session else{return Ok(None)};
  if m.supply.held_items_mut().two_hand_id()!=Some(id){return Err("held LungProp missing from selected normal slot".into())}
  if !self.apparatus.drop_held(id,side,a::Pose{p:world_pos,q:rotation},target,self.yaw.to_degrees()){return Ok(None)}
  m.supply.held_items_mut().release_two_hand(id);self.walking.carried_extra=m.supply.pro_weight();
  self.walking.pending_stance_writes.extend([Write::Bool("Grab",false),Write::Bool("HoldLung",false),Write::Bool("cancelHolding",true),Write::Trigger("Throw")]);Ok(Some(id))
 }
 pub(super) fn source_item_drop_target(&self,world_pos:Vec3,offset:f32)->F<Option<Vec3>>{
  if !world_pos.iter().all(|n|n.is_finite())||length(sub(world_pos,self.view.eye))>3.{return Ok(None)}
  let forward=unit(sub(self.view.look,self.view.eye))?;let root=self.walking.origin();let camera_up=-self.pitch.to_degrees();let fallback=add(world_pos,[0.,0.15,0.]);let outside_ship=!self.ship_presence.0;
  let start=if outside_ship && camera_up<56.{let from=add(root,[0.,0.4,0.]);let ahead=self.walking.drop_ray(from,forward,1.7,268438273)?.map_or(1.7,|(_,d,_)|(d-0.3).clamp(0.01,2.));add(from,mul(forward,ahead))}else if camera_up>56.{self.view.eye}else{fallback};
  let mut hit=self.walking.drop_ray(start,DOWN,80.,268437761)?;if hit.is_none()&&outside_ship&&camera_up<56.{hit=self.walking.drop_ray(fallback,DOWN,80.,268437761)?}
  Ok(hit.map(|(p,_,_)|add(p,[0.,0.04+offset,0.])))
 }
}
#[cfg(feature="live-return")]
fn qmul(a:[f32;4],b:[f32;4])->[f32;4]{let [x,y,z,w]=a;let [u,v,s,t]=b;[w*u+x*t+y*s-z*v,w*v-x*s+y*t+z*u,w*s+x*v-y*u+z*t,w*t-x*u-y*v-z*s]}
#[cfg(feature="live-return")]
fn q_from_axes(c:[[f32;3];3])->[f32;4]{
 let m=|i:usize,j:usize|c[j][i];let trace=m(0,0)+m(1,1)+m(2,2);
 let q=if trace>0.{let s=(trace+1.).sqrt()*2.;[(m(2,1)-m(1,2))/s,(m(0,2)-m(2,0))/s,(m(1,0)-m(0,1))/s,s*0.25]}
 else {let i=if m(0,0)>m(1,1)&&m(0,0)>m(2,2){0}else if m(1,1)>m(2,2){1}else{2};let j=(i+1)%3;let k=(i+2)%3;let s=(1.+m(i,i)-m(j,j)-m(k,k)).sqrt()*2.;let mut q=[0.;4];q[i]=0.25*s;q[j]=(m(j,i)+m(i,j))/s;q[k]=(m(k,i)+m(i,k))/s;q[3]=(m(k,j)-m(j,k))/s;q};
 let n=q.iter().map(|v|v*v).sum::<f32>().sqrt();q.map(|x|x/n)
}