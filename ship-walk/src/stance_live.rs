//! Stock Crouch_performed. Shape acceptance uses our native collision queries; not PhysX equivalence.
use super::*;
#[cfg(test)] #[path="stance_tests.rs"] mod tests;
const ROOM_MASK:u32=1107298560; // NonSerialized StartOfRound.collidersAndRoomMask v81 initializer.
impl Walk{
 pub(crate) fn dims(&self)->lre_original_physics::Capsule{lre_original_physics::Capsule{radius:self.s.player.dimensions.radius,height:self.capsule_height}}
 pub(crate) fn stand_ceiling(&self)->F<bool>{let o=self.eye();if let Some(f)=&self.indoor{return Ok(f.raycast_with_triggers(o,UP,1.1,ROOM_MASK,None,false)?.is_some())}self.line_blocked(o,add(o,mul(UP,1.1)),ROOM_MASK)}
 pub(crate) fn stance_dimensions(&mut self)->F<()>{
 if !self.stance_used{return Ok(())}let crouch=self.gait.crouching;
 if !crouch{self.crouch_meter=(self.crouch_meter-2.*DT).max(0.);}
 let (y,h)=if crouch{(0.72,1.5)}else{(1.28,2.5)};let k=8.*DT;
 let nh=self.capsule_height+(h-self.capsule_height)*k;let ny=self.capsule_y+(y-self.capsule_y)*k;let dy=ny-self.capsule_y;let dh=nh-self.capsule_height;
 if dh.abs()+dy.abs()<1e-6{return Ok(())}let anchored=add(self.center,mul(UP,dh*0.5));let mut shape=self.dims();shape.height=nh;
 let occupied=if let Some(f)=&self.indoor{!f.overlaps_player_capsule(anchored,shape.radius,shape.height,u32::MAX)?.is_empty()}else{!self.s.world.overlaps_capsule(anchored,shape,self.collision)?.is_empty()||self.outdoor.as_ref().map(|(w,filter)|w.overlaps_capsule(anchored,shape,*filter).map(|a|!a.is_empty())).transpose()?.unwrap_or(false)};
 if occupied{return Ok(())}self.center=anchored;self.capsule_height=nh;self.capsule_y=ny;
 let delta=dy-dh*0.5;if delta.abs()>1e-7{self.hit(mul(UP,delta),false)?;}Ok(())}
}
impl LiveShip{
 pub fn press_crouch(&mut self)->F<bool>{let special=self.ladder_active()||self.session.locks_movement();let w=&mut self.walking;
 if self.interact_open||special||!w.grounded||w.jump.jumping||w.gait.sprinting{return Ok(false)}
 w.crouch_meter=(w.crouch_meter+0.3).min(1.3);
 let blocked=w.gait.crouching&&w.stand_ceiling()?;let changed=w.gait.crouch_performed(lre_original_player_animator::movement_edges::CrouchInput{performed:true,locally_authorized:true,grounded:true,ceiling_blocks:blocked,..Default::default()},|v|w.pending_stance_writes.push(v));if changed{w.stance_used=true;}Ok(changed)}
 pub fn source_stance(&self)->(bool,f32,f32,f32){(self.walking.gait.crouching,self.walking.capsule_y,self.walking.capsule_height,self.walking.crouch_meter)}
 /// Local CameraContainer curve pose, evaluated at this same fixed tick. Never a replacement camera bob.
 pub fn set_stance_camera(&mut self,local:Option<Vec3>)->F<()>{if local.is_some_and(|v|v.iter().any(|a|!a.is_finite()||a.abs()>12.)){return Err("Invalid authored crouch camera".into());}if self.walking.stance_camera!=local{self.walking.stance_camera=local;self.refresh_view()?;}Ok(())}
}
