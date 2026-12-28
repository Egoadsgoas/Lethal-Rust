//! Explicit hidden QA only: use a real Factory Apparatus and a user-like drop,
//! then the normal authored return. Never writable against a personal runtime.
use super::*;
impl App {
 pub(super) fn campaign_cargo_route_qa(&self)->bool{
    self.opt.smoke&&self.opt.return_probe&&std::env::var("LRE_QA_CARGO_PHYSICAL").as_deref()==Ok("1")
    &&self.opt.root.file_name().is_some_and(|x|x.to_string_lossy().starts_with("qa-campaign-"))
 }
 pub(super) fn cargo_slot_path(&self)->PathBuf{self.opt.root.join("native-campaign-slots/lre-progress-v1-orbit-campaign-1.json")}
 pub(super) fn start_campaign_cargo_route_qa(&mut self)->R<()> {
    if !self.campaign_cargo_route_qa(){return Ok(())}
    if self.cargo_slot_path().exists()||std::env::var("LRE_QA_FULL_EARNED_ROUTE").as_deref()!=Ok("1")||std::env::var("LRE_QA_GORDION_REAL_APPARATUS").as_deref()!=Ok("1"){return Err("cargo QA needs a fresh isolated campaign and full physical Factory route".into())}
    self.ship.as_mut().unwrap().choose_campaign("campaign-1",false).map_err(msg)
 }
 pub(super) fn drop_actual_campaign_cargo(&mut self)->R<()> {
    if !self.campaign_cargo_route_qa(){return Ok(())}
    let id=self.ship.as_ref().unwrap().apparatus_presentations().first().ok_or("no real boarded apparatus")?.instance_id;
    if !self.ship.as_ref().unwrap().apparatus_held(){return Err("not holding earned Apparatus".into())}
    for _ in 0..30{self.step()?;}
    self.qa("before real G to place earned scrap in ship")?;
    self.press(KeyCode::KeyG,true,false,None)?;self.press(KeyCode::KeyG,false,false,None)?;
    for _ in 0..240{self.step()?;}
    let s=self.ship.as_ref().unwrap();let aboard=s.apparatus_scrap_inventory().iter().any(|a|a.instance_id==id&&a.in_ship&&!a.held_by_local&&a.scrap_value==80);
    if !aboard||s.apparatus_held(){return Err("G did not leave the original apparatus as boarded physical cargo".into());}
    self.qa("earned apparatus dropped aboard before ordinary return")
 }
 pub(super) fn verify_campaign_world_items(&self,slot:&Value)->R<Value>{
    use lre_original_ship_walk::ApparatusPose;
    if slot["schema"]!=4{return Err("not a typed cargo campaign record".into())}
    let rig:Value=serde_json::from_slice(&fs::read(self.opt.root.join("assets/original-crew-landing.json")).map_err(msg)?).map_err(msg)?;
    let origin:[f64;3]=serde_json::from_value(rig["scene3_hull"]["world_position_unity"].clone()).map_err(msg)?;
    let rows=slot["cargo"]["items"].as_array().ok_or("missing ship cargo records")?;
    let ship=self.ship.as_ref().unwrap();let physical=ship.apparatus_presentations();let lights=ship.flashlight_placements();
    if physical.len()+lights.len()!=rows.len(){return Err("live actors diverge from saved cargo count".into());}
    let mut matched=Vec::new();
    for row in rows{
      let id=row["id"].as_u64().ok_or("missing cargo actor identity")?;
      let local:[f64;3]=serde_json::from_value(row["ship_position"].clone()).map_err(msg)?;
      let expected:[f64;3]=std::array::from_fn(|i|local[i]+origin[i]);let expected_q:[f64;4]=serde_json::from_value(row["ship_rotation"].clone()).map_err(msg)?;
      let (position,rotation,value)=if row["source_item"]=="sharedassets1.assets:17515"{
        let p=physical.iter().find(|p|p.instance_id==id).ok_or("saved Apparatus not instantiated")?;let ApparatusPose::World{position,rotation_xyzw}=p.pose else{return Err("restored apparatus not loose physical actor".into())};
        (position.map(f64::from),rotation_xyzw.map(f64::from),json!(p.scrap_value))
      }else{
        let p=lights.iter().find(|p|p.instance_id==id&&row["source_item"]==p.item_asset_ref).ok_or("saved flashlight not instantiated")?;
        (p.world_position,p.world_rotation_xyzw,Value::Null)
      };
      if value!=row["scrap_value"]||(0..3).any(|i|(position[i]-expected[i]).abs()>2e-6)||(0..4).any(|i|(rotation[i]-expected_q[i]).abs()>2e-6){return Err(format!("physical cargo mismatch {id}"));}
      matched.push(json!({"id":id,"source":row["source_item"],"value":value,"world_position":position,"world_rotation":rotation}));
    }
    Ok(json!({"count":matched.len(),"actual_live_actor_matches":matched,"ship_origin":origin,"charge_checked_by_cpu_regression":true}))
 }
 pub(super) fn verify_saved_campaign_cargo(&mut self)->R<()> {
    let slot:Value=serde_json::from_slice(&fs::read(self.cargo_slot_path()).map_err(msg)?).map_err(msg)?;
    let state=self.ship.as_ref().unwrap().mission_state().ok_or("missing ordinary orbit")?;
    let physical=self.verify_campaign_world_items(&slot)?;
    if physical["count"]!=1||slot["route_asset"]!="sharedassets3.assets:34528"||slot["keys"]["CurrentPlanetID"]!=0 || state["nativePaidOrbitSlot"]["shipCargoCount"]!=1 || state["originalReturnPhase"]!="StableOrbit"{return Err(format!("no real single-item ordinary-orbit save: {slot} {state}"));}
    let proof=json!({"status":"pass","return":"ordinary safe orbit","earned_by":"continuous native player input","dropped_by":"G in actual ship","actual_saved_world_actors":physical,"state":state,"saved":slot,"audio_device":self.media.report()["device"]});
    fs::write(self.opt.root.join("renderer/private-output/campaign-cargo-save-qa.json"),serde_json::to_vec_pretty(&proof).map_err(msg)?).map_err(msg)
 }
}