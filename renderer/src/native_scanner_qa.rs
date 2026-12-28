//! Hidden input-driven scanner proof. All nodes and rays come from actual source world.
use super::*;
impl App{
 pub(super) fn qa_scan_apparatus_before(&mut self,id:u64)->R<Value>{
   let s=self.ship.as_ref().unwrap();
   let entry=s.apparatus_scrap_inventory().into_iter().find(|e|e.instance_id==id).ok_or("missing actual scanner scrap actor")?;
   if entry.was_touched||entry.scanner_known||entry.scrap_value<=0{return Err("scanner QA requires fresh unmarked actual scrap".into())}
   let world=match s.apparatus_presentations().into_iter().find(|f|f.instance_id==id).ok_or("missing physical scan scrap")?.pose{
     lre_original_ship_walk::ApparatusPose::World{position,..}=>position,_=>return Err("held before scanner QA".into())
   };
   self.qa_aim(world);self.step()?;
   if Vec3::from_array(self.ship.as_ref().unwrap().player_body_pose().0).distance(Vec3::from_array(world))<=1.05{
    self.press(KeyCode::KeyS,true,false,None)?;
    for _ in 0..18{self.step()?;if Vec3::from_array(self.ship.as_ref().unwrap().player_body_pose().0).distance(Vec3::from_array(world))>1.2{break}}
    self.press(KeyCode::KeyS,false,false,None)?;self.qa_aim(world);self.step()?;
   }
   if !self.secondary_click()?{return Err("real apparatus scanner RMB not accepted".into())}
   for _ in 0..16{self.step()?}
   let shown=self.ui().scan;
   let id_text=format!("apparatus:{id}");
   let s=self.ship.as_ref().unwrap();
   let known=s.apparatus_scrap_inventory().into_iter().find(|e|e.instance_id==id).ok_or("scan actor disappeared")?;
   if !shown.markers.iter().any(|m|m.key==id_text)||shown.summary.as_ref().is_none_or(|sum|sum.scanned!=entry.scrap_value)||!known.scanner_known||known.was_touched{
      return Err(format!("actual scrap scanner failed: {:?}, known={}",shown,known.scanner_known))
   }
   if !s.scan_line_clear(world).map_err(msg)?{return Err("fresh unknown scrap passed occluded scan".into())}
   self.qa("actual Apparatice scanned through source ray")?;
   Ok(json!({"id":id,"value":entry.scrap_value,"unknown_before":true,"known_after_real_rmb":true,
     "touched_before_e":false,"visible_marker":true,"one_tracked_scan_sum":shown.summary.unwrap().scanned}))
 }
 pub(super) fn qa_scan_apparatus_carried(&self,id:u64,proof:&Value)->R<()>{
   let s=self.ship.as_ref().unwrap();let row=s.apparatus_scrap_inventory().into_iter().find(|e|e.instance_id==id).ok_or("actual carried scrap disappeared")?;
   let u=self.ui().scan;let info=u.summary.ok_or("no actual carried value widget")?;
   if !s.is_inside_factory()||info.in_ship_room{return Err("Factory loot must never show the ship readout".into())}
   if !row.held_by_local||!row.was_touched||!row.scanner_known||info.carried!=row.scrap_value||u.markers.iter().any(|m|m.key==format!("apparatus:{id}")){
       return Err("held scan must use carried value without also counting the same world node".into())
   }
   let v=json!({"status":"pass","source_scan":proof,"accepted_e_touch":true,"stable_instance":id,"actual_carried_value":info.carried,
     "ship_line_hidden_in_factory":!info.in_ship_room,"world_marker_removed_on_pickup":true,"ship_value":info.ship,"quota":info.quota,
     "note":"Actual seed139 source actor with QA staging route; ordinary RMB/E accepted; no invented values"});
   fs::write(self.opt.root.join("renderer/private-output/native-apparatus-scanner.json"),serde_json::to_vec_pretty(&v).map_err(msg)?).map_err(msg)?;
   Ok(())
 }
 pub(super) fn scanner_smoke(&mut self)->R<()>{
   let s=self.ship.as_ref().ok_or("no actual scanner player")?;
   let root0=Vec3::from_array(s.player_body_pose().0);
   let sources=self.scanner.as_ref().ok_or("source scanner missing")?.ship_nodes_for_qa();
   let node=sources.iter().filter(|(_,p)|Vec3::from_array(*p).distance(root0)<6.).find(|(_,p)|s.scan_line_clear(*p).unwrap_or(false)).cloned().ok_or("no actually visible source node from stock spawn")?;
   let blocked=sources.iter().filter(|(_,p)|Vec3::from_array(*p).distance(root0)<6.).find(|(_,p)|!s.scan_line_clear(*p).unwrap_or(true)).cloned();
   self.lock(true);self.qa_aim(node.1);self.step()?;
   if !self.secondary_click()? || self.secondary_click()?{return Err("RMB failed original cooldown".into())}
   for _ in 0..49{self.step()?}
   let shown=self.ui();
   if !shown.scan.summary.as_ref().is_some_and(|v|v.active_ping&&v.in_ship_room){return Err("ship scanner has no contextual active readout".into())}
   if !shown.scan.markers.iter().any(|n|n.key==node.0){return Err(format!("actual source scanner node not presented: {} {:?}",self.scanner.as_ref().unwrap().receipt(),shown.scan.markers))}
   let s=self.ship.as_ref().unwrap();let view=s.view();
   let fov=self.front.as_ref().map_or(view.fov,|m|m.profile.fov(view.fov));
   let mut absent=shown.clone();absent.scan.markers.clear();
   let g=self.gpu.as_mut().unwrap();let mut frames=Vec::new();
   for (index,ui) in [&shown,&absent,&shown].into_iter().enumerate(){
    if index==2 && std::env::var_os("LRE_QA_SCAN_FRAME").is_some(){
        g.save_next_png=Some(self.opt.root.join("renderer/private-output/native-scanner-frame.png"));
    }
    if !g.draw(view.eye,view.look,fov,self.near,self.far,ui,true)?{return Err("no actual scanner framebuffer".into())}
    frames.push(g.readback_samples.clone());
   }
   let changed=frames[0].iter().zip(&frames[1]).filter(|(a,b)|a!=b).count();
   if frames[0]!=frames[2] || changed<20 {return Err(format!("source scanner marker A/B/A failed: {changed}"))}
   let used=self.scanner.as_ref().unwrap().receipt();
   let mut occlusion=Value::Null;
   if let Some((id,pos))=blocked{
    self.qa_aim(pos);self.step()?;for _ in 0..36{self.step()?}
    if !self.secondary_click()?{return Err("source scan cooldown did not release".into())}
    for _ in 0..20{self.step()?}
    let current=self.scanner.as_ref().unwrap().receipt();
    if self.ui().scan.markers.iter().any(|n|n.key==id) || !current["occluded"].as_array().is_some_and(|a|a.iter().any(|v|v==&id)){
      return Err(format!("blocked real source scan node unexpectedly visible: {current}"))
    }
    occlusion=json!({"source_node":id,"ray_blocked":true,"marker_hidden":true,"evidence":current});
   }
   let media=self.media.report();
   let proof=json!({"status":"pass","source_marker":node.0,"native_marker_aba_changed":changed,"sample_count":frames[0].len(),
      "exact_restore":true,"real_mouse_handler":"RMB","source_scan":used,"physical_occlusion":occlusion,
      "device":media["device"],"source_scan_events":media["counts"]["scan.ping"],"accepted_actual_marker":shown.scan.markers.iter().map(|n|&n.key).collect::<Vec<_>>()});
   fs::write(self.opt.root.join("renderer/private-output/native-scanner-smoke.json"),serde_json::to_vec_pretty(&proof).map_err(msg)?).map_err(msg)?;
   println!("NATIVE_SCAN {proof}");
   Ok(())
 }
}