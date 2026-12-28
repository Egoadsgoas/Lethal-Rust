//! Optional hidden QA of actual input on paid, distinct instance ids; no state injection.
use super::*;
impl App{
 pub(super) fn item_qa_row(&mut self,tag:&str,tick:u32,present:bool)->R<Value>{
 let s=self.ship.as_ref().unwrap();let id=s.selected_flashlight_instance();let count=s.held_flashlights();let writes:Vec<_>=s.gait_writes().iter().filter(|w|format!("{w:?}").contains("Grab")||format!("{w:?}").contains("Hold")||format!("{w:?}").contains("Throw")).map(|w|format!("{w:?}")).collect();let ev=self.gpu.as_ref().unwrap().hand_evidence.clone();
 let skin=if present{let mut p=vec![];for hidden in [false,true,false]{self.gpu.as_mut().unwrap().hide_hand=hidden;self.qa("paid item and original animated gloves on/off/on; frozen tick")?;p.push(self.gpu.as_ref().unwrap().readback_samples.clone());}if p[0]!=p[2]{return Err("Restored frame differs".into())}Some(p[0].iter().zip(&p[1]).filter(|(a,b)|a!=b).count())}else{None};
 Ok(json!({"action":tag,"tick":tick,"selected_id":id,"inventory_count":count,"writes":writes,"upper":ev["weighted_upper"],"holder":ev["holder_unity"],"bounds":ev["arm_bounds_obj"],"mesh_visible":ev["held_mesh_visible"],"skin_samples":skin}))
 }
 fn item_qa_observe(&mut self,tag:&str,rows:&mut Vec<Value>,first_already:bool)->R<()>{for i in 0..36{if i!=0||!first_already{self.step()?;}if [0,2,6,9,15,34].contains(&i){rows.push(self.item_qa_row(tag,i,i==6||i==34)?);}}Ok(())}
 pub(super) fn smoke_paid_item_animation(&mut self,id:u64,other:&[u64],rows:&mut Vec<Value>)->R<()>{
 self.item_qa_observe("E-regrab",rows,true)?;let save=|app:&App, rows:&Vec<Value>,swapped:bool,reach:&Vec<Value>|->R<()>{let r=json!({"passed":swapped,"paid_item":id,"other_paid":other,"same_instance_after_drop_regrab":true,"two_distinct_instances_swapped_and_restored":swapped,"readback":"Glove skin only on/off/on, same tick, hidden real swapchain","rows":rows,"approach":reach,"scope":"Regular delivered flashlights only, real E/G/Tab/Wheel. No multiplayer assertion."});fs::write(app.opt.root.join("renderer/private-output/native-paid-item-actions.json"),serde_json::to_vec_pretty(&r).map_err(msg)?).map_err(msg)};
 let mut reach=vec![];save(self,rows,false,&reach)?;
 let other_id=*other.first().ok_or("second real paid/delivered light absent")?;let ctr=self.ship.as_ref().unwrap().flashlight_placements().iter().find(|p|p.instance_id==other_id).ok_or("second real object lost")?.collider_center.map(|n|n as f32);
 let mut hit=false;let start=self.ship.as_ref().unwrap().view().eye;let outer_x=start[0].max(ctr[0])+4.8;let outer_z=ctr[2]-4.2;
 for (x,z) in [(outer_x,start[2]),(outer_x,outer_z),(ctr[0],outer_z),(ctr[0],ctr[2]-1.4),(ctr[0]-4.4,outer_z),(ctr[0]-3.4,ctr[2]),(ctr[0]-1.35,ctr[2])]{
 for _ in 0..86{self.qa_aim(ctr);self.step()?;let s=self.ship.as_ref().unwrap();hit=s.targeted_flashlight().and_then(|i|s.flashlight_placements().get(i)).is_some_and(|p|p.instance_id==other_id);if hit{break}let eye=s.view().eye;let dx=x-eye[0];let dz=z-eye[2];if dx.hypot(dz)<0.20{break}self.qa_aim([eye[0]+dx,eye[1],eye[2]+dz]);self.press(KeyCode::KeyW,true,false,None)?;for _ in 0..3{self.step()?;}self.press(KeyCode::KeyW,false,false,None)?;}
 reach.push(json!({"target":[x,z],"eye":self.ship.as_ref().unwrap().view().eye,"other_ray":hit}));if hit{break}
 }
 if !hit{save(self,rows,false,&reach)?;return Err(format!("Second paid item out of real line of sight: {ctr:?} {reach:?}"))}
 self.press(KeyCode::KeyE,true,false,None)?;self.press(KeyCode::KeyE,false,false,None)?;self.item_qa_observe("E-second-paid",rows,false)?;
 let s=self.ship.as_ref().unwrap();if s.selected_flashlight_instance()!=Some(other_id)||s.held_flashlights()!=2{return Err("second delivery was not genuinely selected".into())}
 for (tag,expected) in [("Tab-to-original",id),("Wheel-to-second",other_id)]{if tag=="Tab-to-original"{self.press(KeyCode::Tab,true,false,None)?;self.press(KeyCode::Tab,false,false,None)?;}else{self.wheel(MouseScrollDelta::LineDelta(0.,1.));}self.item_qa_observe(tag,rows,false)?;if self.ship.as_ref().unwrap().selected_flashlight_instance()!=Some(expected){save(self,rows,false,&reach)?;return Err(format!("real same-type swap did not select {expected}"))}}
 let swap=rows.iter().filter(|r|r["action"]=="Tab-to-original"||r["action"]=="Wheel-to-second").filter(|r|r["writes"].as_array().into_iter().flatten().any(|w|w.as_str()==Some("Trigger(\"SwitchHoldAnimation\")"))).count();
 let regrab=rows.iter().filter(|r|r["action"]=="E-regrab").flat_map(|r|r["upper"].as_array().into_iter().flatten()).any(|x|x["clip"]=="sharedassets3.assets:1324");
 let has_throw=rows.iter().filter(|r|r["action"]=="G-drop").flat_map(|r|r["upper"].as_array().into_iter().flatten()).any(|x|x["clip"]=="sharedassets3.assets:1347"&&x["weight"].as_f64().unwrap_or(0.)>0.);
 let reacquire_geometry=rows.iter().filter(|r|r["action"]=="E-regrab").map(|r|(&r["holder"],&r["bounds"])).collect::<Vec<_>>().windows(2).any(|s|s[0]!=s[1]);
 let hold=rows.iter().any(|r|r["skin_samples"].as_u64().unwrap_or(0)>0 && r["upper"].as_array().into_iter().flatten().any(|x|x["clip"]=="sharedassets3.assets:1332"));
 save(self,rows,swap>=2&&regrab&&hold&&has_throw&&reacquire_geometry,&reach)?;if swap<2||!regrab||!hold||!has_throw||!reacquire_geometry{return Err(format!("paid item source evidence missing: switch {swap}, regrab {regrab}, hold {hold}, throw {has_throw}, posed mesh {reacquire_geometry}"))}Ok(())
 }
}
