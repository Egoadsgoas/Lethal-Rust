//! Hidden full client probe from the ordinary terminal and lever. No spawn/teleport or synthetic moon.
use super::*;
#[path="native_march_shore_qa.rs"] mod shore;
impl App {
 pub(super) fn smoke_march_surface(&mut self,hatch:Value)->R<()> {
    let dest=self.ship.as_ref().unwrap().present_destination().ok_or("missing crew destination")?;
    let (scene,source,n,tag)=match std::env::var("LRE_QA_MESH_MOON").as_deref(){Ok("assurance")=>("level5","sharedassets3.assets:34521",138,"assurance"),Ok("offense")=>("level12","sharedassets3.assets:34537",168,"offense"),Ok("vow")=>("level6","sharedassets3.assets:34563",328,"vow"),Ok("adamance")=>("level15","sharedassets3.assets:34519",422,"adamance"),_=>("level9","sharedassets3.assets:34536",179,"march")};
    if dest.serialized_scene!=scene || dest.level_asset_ref!=source {return Err(format!("client did not land on the stock {tag} destination"))}
    // The catwalk belongs to the persistent ship; walk to its open side using controls.
    let mut reached=false;
    for _ in 0..600{
      let v=self.ship.as_ref().unwrap().view().eye;let d=(v[0]+7.46).hypot(v[2]+17.85);
      if d<0.13{reached=true;break}self.qa_aim([-7.46,v[1],-17.85]);self.press(KeyCode::KeyW,true,false,None)?;
      for _ in 0..if d>1.{5}else{1}{self.step()?;}
      if d<0.7{self.press(KeyCode::KeyW,false,false,None)?;for _ in 0..5{self.step()?;}}
    }
    self.press(KeyCode::KeyW,false,false,None)?;if !reached{return Err("did not reach ship catwalk on March".into())}
    for _ in 0..12{self.step()?;}let start=self.ship.as_ref().unwrap().view().eye;
    self.qa_aim([start[0]-5.,start[1],start[2]]);self.step()?;
    self.press(KeyCode::Space,true,false,None)?;self.press(KeyCode::Space,false,false,None)?;
    self.press(KeyCode::KeyW,true,false,None)?;let mut floor=None;let mut samples=vec![];
    for i in 0..205{self.step()?;let s=self.ship.as_ref().unwrap();
      if i%9==0{samples.push(json!({"tick":i,"eye":s.view().eye,"floor":s.current_floor_source()}));}
      if s.on_ground() && s.current_floor_source().is_some_and(|id|id.split_once(':').is_some_and(|(b,_)|b==scene)){floor=s.current_floor_source().map(str::to_owned);break}
    }
    self.press(KeyCode::KeyW,false,false,None)?;let floor=floor.ok_or_else(||format!("no original March floor after disembarking from {start:?}: {samples:?}"))?;
    for _ in 0..12{self.step()?;}let on_ground=self.ship.as_ref().unwrap().view().eye;
    self.press(KeyCode::KeyW,true,false,None)?;for _ in 0..36{self.step()?;}self.press(KeyCode::KeyW,false,false,None)?;
    let end=self.ship.as_ref().unwrap().view().eye;let walked=(end[0]-on_ground[0]).hypot(end[2]-on_ground[2]);
    if walked<0.25{return Err(format!("March walking <25 cm on original {floor}: {walked}"))}
    if std::env::var("LRE_QA_MARCH_PICTURE").as_deref()==Ok("1"){
       let out=self.opt.root.join("renderer/private-output").join(if tag=="march"{"March-from-real-ground.png".to_string()}else{format!("{tag}-from-real-ground.png")});if out.exists(){return Err("refusing to replace March capture".into())}
       self.gpu.as_mut().unwrap().save_next_png=Some(out);
    }
    self.qa(&format!("continuous-ship-to-{tag}-surface-walk"))?;
    let g=self.gpu.as_ref().unwrap();let s=self.ship.as_ref().unwrap();let world=g.scene_metrics();
    if world["moon"]["scene"]!=scene || world["moon"]["instances"]!=n || world["exterior_visible"]!=true || g.exterior_draws==0 || s.credits()!=60 || s.ordered_count()!=0 {return Err("March route, render or preserved economy mismatch".into())}
    let record=json!({"status":"pass","source_destination":source,"scene":scene,"credits":s.credits(),"paid_slots":s.ordered_count(),"hatch":hatch,"original_ground_collider":floor,"end_floor":s.current_floor_source(),"landed_eye":on_ground,"walked_m":walked,"end_eye":end,"sampled_path":samples,"gpu":world,"visible_exterior_draws":g.exterior_draws,"audit":self.audit,"scope":"Actual local terminal, lever, opening, walk out of the persistent ship and surface only. No selected moon interior, NPCs, delivery, weather, Unity HDRP or multiplayer claim."});
    fs::write(self.opt.root.join("renderer/private-output").join(format!("client-{tag}-surface.json")),serde_json::to_vec_pretty(&record).unwrap()).map_err(msg)?;
    if matches!(tag,"offense"|"assurance") && std::env::var_os("LRE_QA_LANDMARK").is_some() {
       let file=self.opt.root.join("assets").join(format!("{tag}-world-fixture")).join("manifest.json");
       let src:Value=serde_json::from_slice(&fs::read(file).map_err(msg)?).map_err(msg)?;
       let ids=if tag=="assurance"{[("tank","level5:1879"),("scaffold","level5:2103")]}else{[("crane","level12:2083"),("tank","level12:1868")]};
       let mut pics=Vec::new();
       for (label,id) in ids {
        let render=src["instances"].as_array().ok_or("missing instances")?.iter().find(|r|r["renderer_id"]==id).ok_or("landmark missing")?;
        let b=&render["geometry"]["bounds_unity_world"];
        if render["mesh_in_world_space"]!=true||render["initial_active_and_camera_mask_eligible"]!=true{return Err("landmark not a genuine active static bake".into())}
        let mut aim=[0.;3];for axis in 0..3 {aim[axis]=((b[0][axis].as_f64().ok_or("landmark min")?+b[1][axis].as_f64().ok_or("landmark max")?)*0.5) as f32;}
        self.qa_aim(aim);self.step()?;let name=format!("{tag}-view-toward-{label}.png");
        let f=self.opt.root.join("renderer/private-output").join(&name);if f.exists(){return Err("refusing to replace actual QA image".into())}
        self.gpu.as_mut().unwrap().save_next_png=Some(f);self.qa(&format!("{tag}-view-toward-{label}"))?;
        let eye=self.ship.as_ref().unwrap().view().eye;let vis=self.gpu.as_ref().unwrap().scene_metrics();let sky=&vis["march_sky"];
        if sky["source_scene"]!=scene||sky["actual_draws"].as_u64().unwrap_or(0)==0{return Err(format!("original outdoor sky did not draw: {sky}, issue={}",vis["moon"]["march_hdr_sky_issue"]))}
        pics.push(json!({"source_renderer":id,"source_name":render["name"],"authored_world_bounds":b,"aim_position":aim,"physical_player_eye":eye,"floor":self.ship.as_ref().unwrap().current_floor_source(),"png":name,"sky":sky}));
       }
       let f=self.opt.root.join("renderer/private-output").join(format!("client-{tag}-landmarks.json"));
       fs::write(f,serde_json::to_vec_pretty(&json!({"scene":scene,"status":"pass","walked_m":walked,"landmarks":pics,"scope":"Original authored targets viewed by rotating the normal grounded player's camera only. Line of sight to these targets is not asserted."})).unwrap()).map_err(msg)?;
    }
    if tag=="march" && std::env::var_os("LRE_QA_MARCH_SHORE").is_some(){self.walk_march_shore()?;}
    Ok(())
 }
}
