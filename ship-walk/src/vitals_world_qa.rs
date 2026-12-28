use super::*;

#[test]
fn actual_rapier_exterior_drop_drives_local_damage_and_death() -> F<()> {
 let root=Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
 let mut s=LiveShip::load_mission(&root)?;
 let world=ShipCollision::load_experimentation(root.join("assets/experimentation-world-fixture/collision-manifest.json"))?;
 s.walking.attach_outdoor(world)?;
 // Deliberately isolated: seed only the initial height above an actual external collider.
 // Every subsequent frame uses the same Walk tick/ground query as the playable client.
 let mut support=None;
 'grid:for z in [-42.,-35.,-15.,0.,15.,-55.,-65.] {for x in [-80.,-67.,-50.,-30.,-10.,10.,25.] {
  let top=[x,56.,z];
  if let Some(q)=s.walking.sweep_at(top,DOWN,100.)?{
   if !q.initial_penetration && q.distance_m>39. && q.collider_normal_world[1]>0.97 && q.id.starts_with("level4:"){
    support=Some((top,q));break 'grid;
   }
  }
 }}
 let (top,found)=support.ok_or("no source exterior flat supporting sweep with 39m of free air")?;
 let base=top[1]-found.distance_m;
 let collider=found.id;
 for (height,enabled,expected,hits) in [(2.,true,100,0),(22.,false,100,0),(22.,true,50,1),(36.,true,0,2)]{
  s.walking.center=[top[0],base+height,top[2]];
  let hp=s.walking.local_hp.as_mut().unwrap();hp.observe_round(true,enabled,2.1);
  s.walking.old_fall=0.;s.walking.ground_check()?;
  assert!(!s.walking.grounded);
  let mut frames=0u32;
  for _ in 0..180 {
   s.tick_with_sprint(Input::default(),false)?;frames+=1;
   if s.on_ground(){break}
  }
  assert!(s.on_ground());assert_eq!(s.current_floor_source(),Some(collider.as_str()));
  assert_eq!(s.local_health_percent(),Some(expected),"{:?}",s.local_health_receipt());
  assert_eq!(s.local_player_dead(),expected==0);
  assert_eq!(s.local_health_receipt().unwrap()["physicalHits"],hits);
  let p=s.walking.center;
  for _ in 0..6{s.tick_with_sprint(Input::default(),false)?;}
  assert_eq!(s.local_health_percent(),Some(expected));
  if expected==0 {assert!(!s.press_jump());assert!(!s.interact()?);assert_eq!(s.walking.center,p);}
  println!("LOCAL_VITALS_PHYSICAL {{\"test_setup_height_m\":{height},\"door_gate\":{enabled},\"fixed_frames\":{frames},\"floor\":{collider:?},\"state\":{}}}",s.local_health_receipt().unwrap());
 }
 assert_eq!(LiveShip::load(&root)?.local_health_percent(),None);
 Ok(())
}
