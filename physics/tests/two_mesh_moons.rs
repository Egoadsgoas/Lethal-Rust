use std::path::Path;
use lre_original_physics::{OriginalMeshMoon as Moon,ShipCollision,CollisionFilter};
#[test]fn load_two_different_authored_mesh_moons_and_find_actual_soil(){
 let d=Path::new(env!("CARGO_MANIFEST_DIR")).join("../assets/private-staging-moons");
 for (sid,moon,count) in [("level5",Moon::Assurance,235),("level12",Moon::Offense,246)]{
  let m=d.join(sid).join("collision-manifest.json");let w=ShipCollision::load_original_mesh_moon(&m,moon).unwrap();
  assert_eq!(w.source_scene,sid);assert_eq!(w.stats().source_count,count);
  let mut contacts=std::collections::BTreeSet::new();let mut count=0;
  for x in (-55..60).step_by(5){for z in (-55..60).step_by(5){if let Some(hit)=w.raycast([x as f32,120.,z as f32],[0.,-1.,0.],210.,CollisionFilter::default()).unwrap(){contacts.insert(&hit.source.collider_id);count+=1}}}
  assert!(count>150 && contacts.len()>2,"{sid}: {count} floor rays; {} physical shapes",contacts.len());
  eprintln!("{sid}: {count}/529 hits on {} distinct source colliders",contacts.len());
  let other=if moon==Moon::Assurance{Moon::Offense}else{Moon::Assurance};
  assert!(ShipCollision::load_original_mesh_moon(&m,other).is_err());
 }
}