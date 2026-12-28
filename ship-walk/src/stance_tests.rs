use super::*;
#[test]
fn crouch_clearance_source_ray_rejects_stand_under_actual_solid()->F<()>{
 let path=Path::new(env!("CARGO_MANIFEST_DIR")).join("..");let mut s=LiveShip::load_mission(&path)?;
 for _ in 0..15{s.tick(Input::default())?}assert!(s.press_crouch()?);for _ in 0..80{s.tick(Input::default())?;}
 // Captured verified steady clip :1316 from the production QA, relative to the body (metres).
 s.set_stance_camera(Some([0.0000003013,1.1317215,0.03354233]))?;
 let moon=ShipCollision::load_experimentation(path.join("assets/experimentation-world-fixture/collision-manifest.json"))?;s.walking.attach_outdoor(moon)?;let mut found=None;
 // Scan candidate sides of original overhead geometry; final acceptance always uses source rays/capsule.
 let offsets=[0.02f32,0.12,0.28,0.50,0.72,0.88,0.98];let mut candidates=Vec::new();
 for world in [&s.walking.s.world,&s.walking.outdoor.as_ref().unwrap().0]{for (r,_)in world.sources().filter(|(r,_)|r.is_active()&&!r.fields.trigger&&(ROOM_MASK&(1u32<<r.layer))!=0){if let Some([a,b])=world.world_bounds(&r.collider_id){if (0..3).any(|i|!a[i].is_finite()||!b[i].is_finite()||b[i]-a[i]>500.){continue}for &u in &offsets{for &v in &offsets{for yo in [-0.05,0.2,0.9]{candidates.push([a[0]+u*(b[0]-a[0]),a[1]+yo,a[2]+v*(b[2]-a[2])]);}}}}}}
 let count=candidates.len();let mut grounded=0;
 for q in candidates {let local_filter=s.walking.collision;let floor={let worlds=[&s.walking.s.world,&s.walking.outdoor.as_ref().unwrap().0];let mut nearest=None;for world in worlds{if let Some(f)=world.raycast(q,DOWN,2.60,local_filter)?{if f.world_normal[1]>0.75 && nearest.is_none_or(|(d,_)|f.distance_m<d){nearest=Some((f.distance_m,f.world_point[1]));}}}nearest};let Some((_,fy))=floor else{continue};
 let centre=[q[0],fy+s.walking.capsule_height*0.5+GAP,q[2]];let shape=s.walking.dims();
 if !s.walking.s.world.overlaps_capsule(centre,shape,local_filter)?.is_empty()||!s.walking.outdoor.as_ref().unwrap().0.overlaps_capsule(centre,shape,local_filter)?.is_empty(){continue}
 s.walking.center=centre;s.walking.ground_check()?;if !s.walking.grounded{continue}grounded+=1;
 let ray=CollisionFilter{layer_mask:ROOM_MASK,triggers:TriggerPolicy::Exclude,..Default::default()};let o=s.walking.eye();for world in [&s.walking.s.world,&s.walking.outdoor.as_ref().unwrap().0]{if let Some(h)=world.raycast(o,UP,1.1,ray)?{found=Some((h.source.collider_id.clone(),h.distance_m,o));break;}}if found.is_some(){break}
 }
 let (id,dist,eye)=found.ok_or(format!("No genuine under-ceiling witness in {count} original candidates ({grounded} real grounded poses)"))?;
 assert!(!s.press_crouch()?);assert!(s.source_stance().0);println!("Held crouch under room-mask collider {id} at {dist}m from original camera {eye:?}");
 Ok(())
}
