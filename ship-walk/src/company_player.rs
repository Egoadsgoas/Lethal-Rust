use super::*;
use crate::apparatus_live as a;
use lre_original_company_sale as sale;
use lre_original_gordion_return::desk_producer as desk;
use std::num::NonZeroU64;
impl LiveShip{
 pub fn can_place_company_apparatus(&self)->bool{
  self.apparatus_held()&&!self.interact_open&&!self.ladder_active()&&!self.session.locks_movement()&&self.landed_scene()
  &&self.present_destination().is_some_and(|d|d.serialized_scene=="level7")
  &&self.current_interact_source().ok().flatten().is_some_and(|(id,_)|id==sale::DESK_COLLIDER)
 }
 pub fn place_company_apparatus(&mut self)->F<bool>{
  if !self.can_place_company_apparatus(){return Ok(false)}
  let (id,slot,_weight,offset)=self.apparatus.selected().ok_or("item no longer held")?;
  let m=match &mut self.session{TerminalMode::Mission(m)=>m,_=>return Ok(false)};
  if m.supply.slot_ids()[slot as usize]!=Some(id){return Err("desk source item not in selected slot".into())}
  let Some((visit,cursor,base))=self.company.counter_ready() else{return Ok(false)};let vid=visit.get();
  let gate=sale::LocalActorGate{verified_local_actor:true,validated_current_pickup_and_hover:true,holding_object:true,
   grabbing_object_animation:self.apparatus.grab_timer>0.,desk_grabbing_objects_animation:matches!(cursor.phase,desk::Phase::Hook|desk::Phase::Paid),active_child_grabbables:self.apparatus.counter_ids(vid).len()};
  if sale::validate_normal_local_place(gate).is_err(){return Ok(false)}
  let world=self.walking.outdoor.as_ref().map(|w|&w.0).filter(|w|w.source_scene=="level7").ok_or("no actual Company scene")?;
  let [min,max]=world.world_bounds(sale::DESK_COLLIDER).ok_or("no original counter bounds")?;
  let sample=self.company.ranges.bounds_sample(min,max)?;
  let ray=sale::source_placement_ray(gate,[sample[0],sample[2]],min,max)?;
  let f=CollisionFilter{layer_mask:ray.physics_layer_mask,triggers:TriggerPolicy::Include,..Default::default()};
  let a=world.raycast(ray.origin_world,ray.direction,ray.max_distance_m,f)?.map(|h|h.distance_m);
  let b=self.walking.s.world.raycast(ray.origin_world,ray.direction,ray.max_distance_m,f)?.map(|h|h.distance_m);
  let c=m.supply.flashlight_hit_distance(false,ray.origin_world,ray.direction,ray.max_distance_m,None).map(|i|i.1);
  let other=self.apparatus.counter_world_ray(a::Side::Moon,ray.origin_world,ray.direction,ray.max_distance_m);
  let hit=[a,b,c,other].into_iter().flatten().min_by(|a,b|a.total_cmp(b)).map(|dist|add(ray.origin_world,mul(ray.direction,dist)));
  let p=sale::finish_source_placement_world(ray,hit.map_or(sale::ObservedGround::RealMiss,sale::ObservedGround::RealHit),offset)?;
  let origin=base.counter_origin(cursor.source_counter_local_position);let local=base.local(origin,p);let instance=NonZeroU64::new(id).ok_or("invalid live authority instance")?;
  let inv=m.supply.held_items_mut();let value=self.apparatus.bind_counter(id,vid,local,p,self.yaw.to_degrees()).ok_or("physical object did not change parent")?;
  if !inv.release_two_hand(id){self.apparatus.grab(id,slot);return Err("physical inventory transfer denied".into())}
  let commit=sale::PlacementCommit{gate_before_transfer:gate,original_pick_collider_pptr:sale::DESK_COLLIDER,original_interact_trigger_pptr:sale::DESK_TRIGGER,
   original_selected_held_instance:instance,actual_placed_instance:instance,actual_parent_container_pptr:sale::DESK_CONTAINER,
   transfer_confirmed:inv.two_hand_id().is_none()&&self.apparatus.counter_ids(vid).contains(&id),actual_item_pptr:"sharedassets1.assets:17515",actual_scrap_value:value};
  if let Err(e)=self.company.finish_transfer(commit){check(inv.reserve_two_hand(id,false)==Some(slot)&&self.apparatus.grab(id,slot),"failed to restore rejected physical transfer")?;return Err(e)}
  self.walking.carried_extra=m.supply.pro_weight();use lre_original_player_animator::Write;
  self.walking.pending_stance_writes.extend([Write::Bool("Grab",false),Write::Bool("HoldLung",false),Write::Bool("cancelHolding",true)]);
  Ok(true)
 }
}
