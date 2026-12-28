//! Opt-in view reached on foot using the player's controls from March's ordinary landing point.
//! No teleport, synthetic floor or edits to the original asset, camera, player or save.
use super::*;
impl App {
 pub(super) fn walk_march_shore(&mut self)->R<()>{
   let mut path=vec![];let mut steps=0;let mut walked=0.; let mut peak:f32=0.;
   let initial=self.ship.as_ref().unwrap().view().eye;
   for (x,z) in [(-13.2f32,-14.0f32),(-13.0,-10.0),(-14.1,-7.2),(-16.7,-5.3),(-20.0,-3.5)]{
       let mut reached=false;
       for i in 0..290{
         let a=self.ship.as_ref().unwrap().view().eye;let d=(a[0]-x).hypot(a[2]-z);
         if d<0.20{reached=true;break}
         self.qa_aim([x,a[1],z]);self.press(KeyCode::KeyW,true,false,None)?;self.step()?;
         let b=self.ship.as_ref().unwrap().view().eye;let ds=(b[0]-a[0]).hypot(b[2]-a[2]);if ds>0.2{return Err("shore probe exceeded normal walking speed".into())}
         walked+=ds;peak=peak.max(ds);steps+=1;
         if i%20==0{path.push(json!({"tick":steps,"eye":b,"floor":self.ship.as_ref().unwrap().current_floor_source()}));}
       }
       self.press(KeyCode::KeyW,false,false,None)?;for _ in 0..8{self.step()?;}
       if !reached{return Err(format!("March dry-shore walk blocked at {x},{z}: {:?}",self.ship.as_ref().unwrap().view().eye))}
   }
   let s=self.ship.as_ref().unwrap();let eye=s.view().eye;
   if s.current_floor_source()!=Some("level9:6759")||!s.on_ground(){return Err("dry camera did not reach original March terrain".into())}
   let w=lre_original_physics::ShipCollision::load_march(self.opt.root.join("assets/march-world-fixture/collision-manifest.json")).map_err(msg)?;
   let hit=w.raycast([eye[0],100.,eye[2]],[0.,-1.,0.],500.,lre_original_physics::CollisionFilter{only_source:Some("level9:6759"),..Default::default()}).map_err(msg)?.ok_or("no native ground facing the March shore")?;
   // y coordinate of the ORIGINAL local DividedPlane wetland, not a hand-tuned sea level.
   let raw:Value=serde_json::from_slice(&fs::read(self.opt.root.join("assets/march-world-fixture/manifest.json")).map_err(msg)?).map_err(msg)?;
   let plane=raw["instances"].as_array().ok_or("no native March instances")?.iter().find(|r|r["renderer_id"]=="level9:4474").ok_or("missing original water plane")?;
   let sea=plane["sourceWorldMatrixUnityRowMajor"][1][3].as_f64().ok_or("March water position missing")? as f32;
   if hit.world_point[1]-sea<1.0||walked<10.{return Err(format!("not on firm shoreline: {eye:?}, {}",hit.world_point[1]-sea))}
   self.qa_aim([-25.0,0.12,1.5]);self.step()?;
   let out=self.opt.root.join("renderer/private-output/March-shore-on-foot.png");if out.exists(){return Err("refusing to replace March shore capture".into())}
   self.gpu.as_mut().unwrap().save_next_png=Some(out);self.qa("march-shore-on-foot")?;
   let report=json!({"status":"pass","initial_eye":initial,"final_eye":eye,"end_floor":"level9:6759","ray_ground_y":hit.world_point[1],"nearby_authored_water_plane_y":sea,"dry_floor_minus_water_m":hit.world_point[1]-sea,"walked_m":walked,"max_step_xz_m":peak,"walk_ticks":steps,"samples":path,"scope":"Reached by normal walking; a geometric dry shoreline vs local water elevation, not an assertion of weather/wetness equivalence."});
   fs::write(self.opt.root.join("renderer/private-output/march-shore-on-foot.json"),serde_json::to_vec_pretty(&report).unwrap()).map_err(msg)?;
   Ok(())
 }
}