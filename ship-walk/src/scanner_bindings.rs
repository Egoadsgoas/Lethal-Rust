//! Read-only scanner queries on the actual native player and collision worlds.
use super::*;
impl LiveShip {
 pub fn scanner_allowed(&self)->bool{
  !self.interact_open && !self.ladder_active() && !self.session.locks_movement()
 }
 /// Read-only ray for the locally rendered player's nearby audio sources. Geometry layer 8; triggers excluded.
 pub fn movement_audio_blocked(&self,target:Vec3)->F<bool>{if !target.iter().all(|v|v.is_finite()){return Ok(true)}self.walking.line_blocked(self.view.eye,target,1<<8)}
 pub fn scan_line_clear(&self,target:Vec3)->F<bool>{
  if !target.iter().all(|v|v.is_finite()) {return Ok(false)}
  Ok(!self.walking.line_blocked(self.view.eye,target,134217984)?)
 }
 /// Static node source matrices are relative to the same landed hull basis.
 pub fn scan_ship_node_world(&self,p:Vec3)->Vec3{
  #[cfg(feature="live-return")]
  if let Some(f)=self.return_hull_frame(){if let Ok(t)=f.boarded_transport(){return t.point(p)}}
  p
 }
 /// Use the real outer ship and inner room trigger volumes, including when airborne;
 /// an exterior catwalk or a landed moon is not the cabin.
 pub fn scan_inside_ship_room(&self)->bool {
  if self.is_inside_factory(){return false}
  let p=add(self.walking.origin(),[0.,0.25,0.]);
  ["level3:4288","level3:4211"].iter().all(|id|
      self.walking.s.world.world_bounds(id).is_some_and(|[lo,hi]|(0..3).all(|a|lo[a]<=p[a]&&p[a]<=hi[a])))
 }
 pub fn scan_quota(&self)->Option<(i32,i32,i32)>{
  #[cfg(feature="live-return")]
  if let Some(c)=self.stable_orbit_checkpoint(){let q=c.quota();return Some((q.sold,q.target,q.days_left))}
  match &self.session{
   TerminalMode::Mission(m)=>{let q=m.session.quota();Some((q.sold,q.target,q.days_left))},
   TerminalMode::ShipOnly(_)=>None
  }
 }
}
#[cfg(test)]
mod visor_occupancy_tests{
 use super::*;
 #[test]fn visor_occupancy_uses_actual_authored_room_not_round_or_ground_state()->F<()>{
  let root=Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
  let mut ship=LiveShip::load_mission(&root)?;
  let [lo,hi]=ship.walking.s.world.world_bounds("level3:4211").ok_or("no authored inner room")?;
  let [outer_lo,outer_hi]=ship.walking.s.world.world_bounds("level3:4288").ok_or("no authored ship bounds")?;
  let interior=std::array::from_fn(|i|(lo[i].max(outer_lo[i])+hi[i].min(outer_hi[i]))*0.5);
  let pose_delta=sub(ship.walking.center,add(ship.walking.origin(),[0.,0.25,0.]));
  // Isolated presentation gate only. The session, day and cached ship flags are left unchanged.
  ship.walking.center=add(interior,pose_delta);
  assert!(ship.scan_inside_ship_room(),"cabin {interior:?}");
  ship.walking.grounded=false;assert!(ship.scan_inside_ship_room());
  ship.walking.center[0]+=outer_hi[0]-outer_lo[0]+1.;
  assert!(!ship.scan_inside_ship_room(),"stale grounded flag or global ship phase leaked");
  ship.walking.center=add(interior,pose_delta);assert!(ship.scan_inside_ship_room());
  Ok(())
 }
}
