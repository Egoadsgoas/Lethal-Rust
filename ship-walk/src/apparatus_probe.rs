//! Explicit QA-only test checkpoint. Never used by ordinary input or to claim a continuous walk.
use super::*;
impl LiveShip {
 pub fn qa_apparatus_checkpoint(&mut self)->F<serde_json::Value>{
  if std::env::var("LRE_QA_APPARATUS_PROBE").as_deref()!=Ok("1")||!self.landed_scene()||self.apparatus_held(){return Err("no opted-in Factory item checkpoint".into())}
  let w=self.main_entrance.as_ref().filter(|d|d.identity.is_some()&&d.link.spawned.is_some()).ok_or("no authentic host-generated floor")?.layout.clone();let Some((id,center))=self.apparatus.frames(crate::apparatus_live::Side::Factory).into_iter().find_map(|f|match f.pose{crate::ApparatusPose::World{position,..}=>Some((f.instance_id,position)),_=>None})else{return Err("source item actor not visible".into())};
  let prior_inside=self.walking.indoor.is_some();let basis=self.walking.origin();let old_yaw=self.yaw;let old_pitch=self.pitch;
  for r in [1.2f32,1.65,2.0,0.95,2.4,2.7]{for n in 0..32{let theta=n as f32*std::f32::consts::TAU/32.;let x=center[0]+r*theta.cos();let z=center[2]+r*theta.sin();
   let Some(h)=w.raycast([x,center[1]+0.6,z],DOWN,5.,self.walking.collision.layer_mask,None)?else{continue};
   if h.normal[1]<0.7{continue}let foot=[x,h.point[1]+0.004,z];
   if self.walking.apply_door_endpoint(foot,Some(w.clone())).is_err(){continue}
   self.refresh_view()?;let v=unit(sub(center,self.view.eye))?;self.yaw=v[0].atan2(v[2]);self.pitch=v[1].asin();self.walking.camera_horizontal=[self.yaw.sin(),0.,self.yaw.cos()];self.refresh_view()?;
   if self.aimed_apparatus().is_some_and(|(i,_)|i==id){return Ok(json!({"checkpoint_not_continuous_walk":true,"expected_id":id,"eye":self.view.eye,"foot":self.walking.origin(),"realFloor":h.original_collider,"returnInsideFactory":prior_inside,"returnFoot":basis,"returnYaw":old_yaw,"returnPitch":old_pitch,"picked_with_real_interaction_ray":false}))}
  }}
  Err("no grounded unoccluded standing position within actual original grab distance".into())
 }
 pub fn qa_return_apparatus_checkpoint(&mut self,v:&Value)->F<()>{
  if std::env::var("LRE_QA_APPARATUS_PROBE").as_deref()!=Ok("1")||v["checkpoint_not_continuous_walk"]!=true{return Err("invalid explicit QA checkpoint".into())}
  let p=serde_json::from_value(v["returnFoot"].clone())?;let w=if v["returnInsideFactory"]==true{Some(self.walking.indoor.clone().ok_or("not in Factory")?)}else{None};
  self.walking.apply_door_endpoint(add(p,[0.,0.001,0.]),w)?;self.yaw=v["returnYaw"].as_f64().ok_or("bad checkpoint yaw")? as f32;self.pitch=v["returnPitch"].as_f64().ok_or("bad checkpoint pitch")? as f32;self.walking.camera_horizontal=[self.yaw.sin(),0.,self.yaw.cos()];self.refresh_view()
 }
}