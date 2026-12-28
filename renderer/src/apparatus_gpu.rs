//! Instanced stock apparatus, using its actual mesh sections, texture and real item holder.
use super::*;
use lre_original_ship_walk::{ApparatusPose,ApparatusPresentation};
impl Gpu{
 pub fn sync_apparatus(&mut self,root:&Path,entries:&[ApparatusPresentation])->R<()>{
  if entries.is_empty(){if let Some(r)=self.apparatus.as_mut(){r.slots.clear()}return Ok(())}
  if self.apparatus.is_none(){let w=World::load(root,SceneKey::Apparatus,&self.d,&self.q,&self.layout,&self.sampler,&self.cam)?;
   if w.triangles!=4382||w.draws.len()!=4{return Err(format!("wrong source apparatus mesh: {}/{}",w.triangles,w.draws.len()))}
   self.apparatus=Some(CargoRig{world:w,slots:vec![],upload_events:0});}
  let hand=self.actual_held_pose();let rig=self.apparatus.as_mut().unwrap();let src=rig.world.prefab_source.as_ref().ok_or("missing renderable LungProp")?;
  rig.slots.retain(|s|entries.iter().any(|e|e.instance_id==s.instance_id));
  for e in entries{let held=matches!(e.pose,ApparatusPose::LocalItemHolder);let (pos,rot)=match e.pose{ApparatusPose::World{position,rotation_xyzw}=>(position,rotation_xyzw),ApparatusPose::LocalItemHolder=>{
   let Some(p)=hand else{rig.slots.retain(|s|s.instance_id!=e.instance_id);continue};p}};
   if e.instance_id==0||!pos.into_iter().chain(rot).all(f32::is_finite)||(rot.iter().map(|r|r*r).sum::<f32>()-1.).abs()>0.002{return Err("invalid existing LungProp pose".into())}
   let p=Vec3::from_array(pos)*Vec3::new(-1.,1.,1.);let q64=rot.map(f64::from);
   if let Some(s)=rig.slots.iter_mut().find(|s|s.instance_id==e.instance_id&&s.pos==p&&s.rot==q64){s.local_held=held;s.outside_ship=e.outside_ship;s.inside_factory=self.factory_active;continue}
   let world=mirrored()*Mat4::from_rotation_translation(Quat::from_array(rot),Vec3::from_array(pos))*mirrored();let mut v=src.clone();let b=set_matrix(&mut v,src,world)?;
   if let Some(s)=rig.slots.iter_mut().find(|s|s.instance_id==e.instance_id){self.q.write_buffer(&s.vb,0,bytemuck::cast_slice(&v));s.rot=q64;s.pos=p;s.bounds=b;s.local_held=held;s.outside_ship=e.outside_ship;s.inside_factory=self.factory_active;}else{
    let vb=buf(&self.d,"stock 3391 apparatus actor",g::BufferUsages::VERTEX|g::BufferUsages::COPY_DST,bytemuck::cast_slice(&v));rig.slots.push(Slot{instance_id:e.instance_id,inside_factory:self.factory_active,local_held:held,outside_ship:e.outside_ship,rot:q64,bounds:b,index:0,source_slot:"sharedassets3.assets:35096".into(),pos:p,vb});rig.upload_events+=1;
   }
  }Ok(())
 }
 pub fn apparatus_gpu_receipt(&self)->Value{let Some(r)=self.apparatus.as_ref()else{return Value::Null};json!({"mesh":"sharedassets1.assets:1024","renderer":"sharedassets1.assets:13125","triangles":r.world.triangles,"sections":r.world.draws.len(),"spawned_vbos":r.upload_events,"visible_actor_ids":r.slots.iter().map(|s|s.instance_id).collect::<Vec<_>>(),"held_actor_ids":r.slots.iter().filter(|s|s.local_held).map(|s|s.instance_id).collect::<Vec<_>>(),"outdoor_lit_ids":r.slots.iter().filter(|s|s.outside_ship).map(|s|s.instance_id).collect::<Vec<_>>()})}
}