use super::*;
impl App{
 pub(super) fn crouch_smoke(&mut self)->R<()>{
 self.lock(true);let route:Value=serde_json::from_slice(&fs::read(self.opt.root.join("ship-walk/private-output/walk-report.json")).map_err(msg)?).map_err(msg)?;
 let p=&route["frames"].as_array().and_then(|v|v.last()).ok_or("no aisle")?["look"];let e=self.ship.as_ref().unwrap().view().eye;self.qa_aim([p[0].as_f64().unwrap()as f32,e[1],p[2].as_f64().unwrap()as f32]);for _ in 0..5{self.step()?;}let mut rows=vec![];let mut states=std::collections::BTreeSet::new();let mut cases=Vec::new();
 for (tag,ticks) in [("stand",3),("lower",58),("crouch-walk",26),("release-move",19),("rise",95)]{
 if tag=="lower"||tag=="rise"{self.press(KeyCode::ControlLeft,true,false,None)?;self.press(KeyCode::ControlLeft,false,false,None)?;}
 if tag=="crouch-walk"{self.press(KeyCode::KeyW,true,false,None)?}if tag=="release-move"{self.press(KeyCode::KeyW,false,false,None)?}
 if tag=="crouch-walk"{self.press(KeyCode::Space,true,false,None)?;self.press(KeyCode::Space,false,false,None)?;if self.ship.as_ref().unwrap().jump_in_progress(){return Err("Crouching jump bypassed".into())}}
 for k in 0..ticks{self.step()?;let s=self.ship.as_ref().unwrap();let st=s.source_stance();let v=s.view();let root=s.player_body_pose().0;let ev=self.gpu.as_ref().unwrap().hand_evidence.clone();let clips=ev["base_clips"].clone();let named=ev["active_base_state"].as_str().unwrap_or("?").to_owned();states.insert(named.clone());if k==ticks-1{cases.push(json!({"stage":tag,"eye":v.eye,"body":root,"stance":st,"state":named}));}
 if k==1||k==5||k==12||k+1==ticks{let mut frames=vec![];for hide in [false,true,false]{self.gpu.as_mut().unwrap().hide_hand=hide;self.qa("real crouch input and skin")?;frames.push(self.gpu.as_ref().unwrap().readback_samples.clone());}if frames[0]!=frames[2]{return Err("Crouch skin baseline drifted".into());}let seen=frames[0].iter().zip(&frames[1]).filter(|(a,b)|a!=b).count();rows.push(json!({"tag":tag,"i":k,"eye":v.eye,"body":root,"state":named,"clips":clips,"height":st.2,"source_camera":self.gpu.as_ref().unwrap().stance_eye,"skin_samples":seen}));}}
 }
 let height=|i:usize|cases[i]["eye"][1].as_f64().unwrap();let lower=height(0)-height(1);let restores=(height(4)-height(0)).abs();let d=|i:usize,j:usize|{let v=|p:usize,k:usize|cases[p]["body"][k].as_f64().unwrap();((v(i,0)-v(j,0)).powi(2)+(v(i,2)-v(j,2)).powi(2)).sqrt()};
 let sample_count=rows.iter().filter(|r|r["tag"]=="crouch-walk").filter_map(|r|r["skin_samples"].as_u64()).max().unwrap_or(0);
 let ok=cases[1]["stance"][0]==true && cases[4]["stance"][0]==false&&lower>0.20&&restores<0.15&&d(1,2)>0.20&&cases[1]["stance"][2].as_f64().unwrap()<1.53&&cases[4]["stance"][2].as_f64().unwrap()>2.45&&states.iter().any(|x|x.contains("Crouch"));
 let report=json!({"passed":ok,"camera_lowering":lower,"return_eye_error":restores,"actual_crouch_walk_m":d(1,2),"native_crouch_walk_skin_samples":sample_count,"states":states,"stages":cases,"rows":rows,"limits":"Direct Ctrl/W/Space events, real ship capsule and camera curve on the real floor. No claim of PhysX/remote parity or obstructed-ceiling test from this open-aisle traversal."});fs::write(self.opt.root.join("renderer/private-output/native-crouch-input-qa.json"),serde_json::to_vec_pretty(&report).map_err(msg)?).map_err(msg)?;if !ok{return Err(format!("Source stance evidence failed: {}",report["stages"]))}Ok(())
 }
}
