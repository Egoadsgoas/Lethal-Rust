//! Only the original :3155 → :82 → InteractCube :1390 position track can request this change.
use super::*;
impl ShipCollision{
 pub fn company_counter_at(&mut self,position:Vec3)->Result<(),CollisionError>{
  if self.source_scene!="level7"||self.scene_name!="Assets/Scenes/CompanyBuilding.unity"||position.iter().any(|n|!n.is_finite()||n.abs()>1e4){return Err(CollisionError::new("not a valid Company counter pose"))}
  let h=*self.by_id.get("level7:3052").ok_or_else(||CollisionError::new("Company selling collider not installed"))?;
  let index=*self.by_handle.get(&h).ok_or_else(||CollisionError::new("no source collider handle"))?;let r=&self.imported[index];let original=&r.data;
  if original.kind!="BoxCollider"||original.game_object_id!="level7:517"||original.transform_id!="level7:1390"||original.layer!=9||original.fields.trigger||!original.is_active(){
   return Err(CollisionError::new("unbound original Company counter shape"))}
  let mut row=original.clone();for k in 0..3{row.unity_world[k][3]=position[k] as f64;}
  let(b,repr)=box_builder(&row)?;if repr!=r.shape{return Err(CollisionError::new("counter representation changed"))}
  let p=b.build();let a=p.compute_aabb();let current=self.colliders.get_mut(h).ok_or_else(||CollisionError::new("counter shape was removed"))?;
  current.set_position(*p.position());current.set_shape(p.shared_shape().clone());self.imported[index].bounds=[xyz(a.mins.coords),xyz(a.maxs.coords)];self.query.update(&self.colliders);Ok(())
 }
}
#[cfg(test)]mod tests{
use super::*;
#[test]fn only_original_stock_counter_is_animated(){
 let file=Path::new(env!("CARGO_MANIFEST_DIR")).join("../assets/gordion-world-fixture/collision-manifest.json");
 let mut w=ShipCollision::load_gordion(file).unwrap();let old=w.world_bounds("level7:3052").unwrap();
 let original=w.source("level7:3052").unwrap().0.unity_world;
 let p:[f32;3]=std::array::from_fn(|a|original[a][3]as f32); let f=CollisionFilter{only_source:Some("level7:3052"),..Default::default()};
 let foot=[p[0],p[1]+4.,p[2]];let down=[0.,-1.,0.];assert!(w.raycast(foot,down,8.,f).unwrap().is_some());
 let next=[p[0]+4.,p[1],p[2]];w.company_counter_at(next).unwrap();assert!(w.raycast(foot,down,8.,f).unwrap().is_none());assert!(w.raycast([next[0],foot[1],foot[2]],down,8.,f).unwrap().is_some());
 assert_eq!(w.source("level7:3052").unwrap().0.unity_world,original);w.company_counter_at(p).unwrap();let restored=w.world_bounds("level7:3052").unwrap();
 assert!(old.iter().flatten().zip(restored.iter().flatten()).all(|(x,y)|(x-y).abs()<1e-5));
}}
