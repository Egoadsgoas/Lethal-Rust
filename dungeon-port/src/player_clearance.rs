//! Source-scale collision queries against authenticated physical room components only.
//! The caller owns controller stepping; the ordered response does not imply Unity CharacterController parity.
use super::*;
use rapier3d::parry::query::{intersection_test,ShapeCastOptions};
#[derive(Clone,Debug,Serialize)]
#[serde(rename_all="camelCase")]
pub struct PlayerCapsuleHit {
 pub entity:Entity, pub owner_slot:usize, pub original_collider:String, pub layer:u8,
 pub distance_m:f32, pub collider_witness_world:[f32;3], pub collider_normal_world:[f32;3], pub initial_intersection:bool,
}
fn validate(center:[f32;3],r:f32,h:f32)->F<(Isometry<f32>,SharedShape)>{
 check(center.iter().all(|n|n.is_finite()) && r.is_finite() && h.is_finite() && r>0. && h>=2.*r && h<=5.,"invalid finite capsule query")?;
 Ok((Isometry::translation(center[0],center[1],center[2]),SharedShape::capsule_y(h*0.5-r,r)))
}
impl FactoryEcs{
 fn allowed_player_shape(&self,h:ColliderHandle,c:&Collider,mask:u32)->bool{
  c.is_enabled() && !c.is_sensor() && self.by_handle.get(&h.into_raw_parts().0).and_then(|e|self.collider_components.get(e)).is_some_and(|s|!s.is_trigger && mask&(1u32<<s.layer)!=0)
 }
 /// All overlapped static nontrigger colliders on the player's original layer matrix, optional subset mask.
 /// Result is clone-specific (two instances of the same original mesh return different entities).
 pub fn overlaps_player_capsule(&self,center:[f32;3],radius:f32,height:f32,layer_subset:u32)->F<Vec<Entity>>{
  let mask=self.player_layers().ok_or("source player layer mask unavailable")? & layer_subset;
  let (pose,shape)=validate(center,radius,height)?;
  let allow=|h,c:&Collider|self.allowed_player_shape(h,c,mask);let mut out=Vec::new();
  self.queries.intersections_with_shape(&self.bodies,&self.physics,&pose,shape.as_ref(),QueryFilter{predicate:Some(&allow),..Default::default()},|handle|{out.push(self.by_handle[&handle.into_raw_parts().0]);true});
  out.sort();out.dedup();Ok(out)
 }
 /// Read-only exact oriented scrap Box query. All admitted enabled, non-trigger
 /// source colliders in the explicit mask are considered, independent of the
 /// player layer matrix. Contact/overlap is reported conservatively.
 pub fn overlaps_scrap_cuboid(&self,center:[f32;3],rotation_xyzw:[f32;4],half:[f32;3],layer_subset:u32)->F<Vec<Entity>>{
  check(center.into_iter().chain(rotation_xyzw).chain(half).all(f32::is_finite)&&half.into_iter().all(|n|n>0.&&n<=5.)&&
    (rotation_xyzw.into_iter().map(|n|n*n).sum::<f32>()-1.).abs()<0.0001,"invalid finite oriented scrap Box")?;
  let [x,y,z,w]=rotation_xyzw;
  let q=rapier3d::na::UnitQuaternion::new_normalize(rapier3d::na::Quaternion::new(w,x,y,z));
  let pose=Isometry::from_parts(rapier3d::na::Translation3::from(Vector::from(center)),q);
  let shape=SharedShape::cuboid(half[0],half[1],half[2]);
  let allow=|h,c:&Collider|self.allowed_player_shape(h,c,layer_subset);
  let mut result=Vec::new();
  self.queries.intersections_with_shape(&self.bodies,&self.physics,&pose,shape.as_ref(),QueryFilter{predicate:Some(&allow),..Default::default()},|handle|{
   result.push(self.by_handle[&handle.into_raw_parts().0]);true
  });result.sort();result.dedup();Ok(result)
 }
 /// Nearest physical obstruction in world space. distance_m is travelled metres even for nonunit direction.
 /// The normal points OUT of the fixed collider; an already touching/intersecting capsule is
 /// distinguished from a separated start by a narrow-phase overlap on that exact source shape.
 pub fn cast_player_capsule(&self,center:[f32;3],direction:[f32;3],distance_m:f32,radius:f32,height:f32,layer_subset:u32)->F<Option<PlayerCapsuleHit>>{
  let (pose,shape)=validate(center,radius,height)?;let vector=Vector::from(direction);
  let mag=vector.norm();check(mag.is_finite()&&mag>1.0e-8 && distance_m.is_finite() && distance_m>0. && distance_m<=1000.,"invalid player cast direction/range")?;
  let mask=self.player_layers().ok_or("source player layer mask unavailable")? & layer_subset;
  let allow=|h,c:&Collider|self.allowed_player_shape(h,c,mask);
  let opt=ShapeCastOptions{max_time_of_impact:distance_m,target_distance:0.,stop_at_penetration:true,compute_impact_geometry_on_penetration:true};
  let Some((h,hit))=self.queries.cast_shape(&self.bodies,&self.physics,&pose,&(vector/mag),shape.as_ref(),opt,QueryFilter{predicate:Some(&allow),..Default::default()}) else{return Ok(None)};
  let source=&self.physics[h];let id=self.by_handle[&h.into_raw_parts().0];let rc=&self.collider_components[&id];
  let initial=intersection_test(source.position(),source.shape(),&pose,shape.as_ref()).map_err(|_|"unsupported player-vs-source overlap pair")?;
  Ok(Some(PlayerCapsuleHit{entity:id,owner_slot:self.source_slot(rc.owner).ok_or("unmounted collider")?,original_collider:rc.source.clone(),layer:rc.layer,distance_m:hit.time_of_impact,
   collider_witness_world:hit.witness1.coords.into(),collider_normal_world:(*hit.normal1).into(),initial_intersection:initial}))
 }
 pub fn first_player_capsule_contact(&self,from:[f32;3],to:[f32;3],radius:f32,height:f32)->F<Option<(Entity,f32)>> {
  let d=Vector::from(to)-Vector::from(from);let len=d.norm();check((0.00001..=10.).contains(&len),"invalid bounded sweep length")?;
  Ok(self.cast_player_capsule(from,d.into(),len,radius,height,u32::MAX)?.map(|h|(h.entity,h.distance_m)))
 }
}
