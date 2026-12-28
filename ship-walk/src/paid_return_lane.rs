//! Native paid untimed Company flight. Shared physical HangarShip flight supplies real samples.
use super::*;
use lre_original_gordion_return as g;
use g::desk_link::SettledDeskEconomy;
use std::{num::NonZeroU64,path::PathBuf,sync::Arc};
pub(crate) struct PaidLane {
 assets:PathBuf, pending:Option<(NonZeroU64,SettledDeskEconomy)>, accepted:bool,
 flight:Option<g::GordionReturn>, visit:u64, sources:Option<Arc<g::Source>>, save_slot:Option<g::native_paid_slot::PaidOrbitSlot>,
 pub(crate) saved:Option<serde_json::Value>, selected:bool,
}
impl PaidLane{
 pub fn new(assets:&Path)->Self{Self{assets:assets.into(),pending:None,accepted:false,flight:None,visit:0,sources:None,save_slot:None,saved:None,selected:false}}
 pub fn offer(&mut self,visit:NonZeroU64,ledger:SettledDeskEconomy)->F<()>{check(!self.active()&&self.pending.is_none(),"duplicate native Company return ledger")?;self.pending=Some((visit,ledger));Ok(())}
 pub fn select_campaign(&mut self,slot:g::native_paid_slot::PaidOrbitSlot)->F<()>{
    check(!self.active()&&self.pending.is_none()&&!self.selected,"campaign already selected")?;
    self.save_slot=Some(slot);self.selected=true;Ok(())
 }
 pub fn next_sortie(&mut self,dir:&Path){
    let choice=if self.selected{self.save_slot.take()}else{None};
    *self=Self::new(dir);self.selected=choice.is_some();self.save_slot=choice;
 }
 pub fn campaign_save_notice(&self)->Option<String>{
    if !self.selected{return None}
    let saved=self.saved.as_ref()?;
    Some(if let Some(e)=saved["error"].as_str(){format!("Campaign NOT saved: {e}")}else{
        format!("Campaign saved / ${}",saved["credits"])
    })
 }
 pub fn campaign_selected(&self)->bool{self.selected}
 pub fn campaign_pending(&self)->bool{self.selected&&self.saved.is_none()}
 pub fn finish_regular_snapshot(&mut self,proof:&lre_original_mission_session::departure::StableOrbit,cargo:std::result::Result<g::native_paid_slot::ShipCargo,String>){
    if !self.campaign_pending(){return}
    let saved=(||self.save_slot.as_mut().ok_or("no selected Rust campaign slot")?.commit_regular(proof,cargo?))();
    self.saved=Some(saved.unwrap_or_else(|error|serde_json::json!({"saved":false,"error":error})));
 }
 pub fn needs_campaign_snapshot(&self)->bool{
    self.selected && self.saved.is_none() && self.phase()==Some(ReturnPhase::StableOrbit)
 }
 pub fn finish_campaign_snapshot(&mut self,cargo:std::result::Result<g::native_paid_slot::ShipCargo,String>){
    if !self.needs_campaign_snapshot(){return}
    let saved=(||{
        let proof=self.flight.as_ref().ok_or("no paid flight")?.sealed_stable_orbit_observation()?;
        let cargo=cargo?;
        self.save_slot.as_mut().ok_or("no selected Rust campaign slot")?.commit_with_cargo(&proof,cargo)
    })();
    self.saved=Some(saved.unwrap_or_else(|error|serde_json::json!({"saved":false,"error":error})));
 }
 pub fn ready(&self)->bool{self.pending.is_some()&&!self.active()}
 pub fn active(&self)->bool{self.flight.is_some()||self.accepted}
 pub fn accept(&mut self)->F<()>{check(self.ready(),"no confirmed source sale to return")?;
 self.sources=Some(g::Source::load(&self.assets)?);
 // Capture original revision before takeoff. No slot may be selected on the user's behalf.
 if !self.selected {
 self.save_slot=std::env::var("LRE_RUST_ORBIT_SLOT").ok().map(|label|g::native_paid_slot::PaidOrbitSlot::open(&self.assets,&label)).transpose()?;}
 self.accepted=true;Ok(())}
 pub fn start(&mut self,walk:&Walk,m:&MissionSession)->F<()>{
 let src=self.sources.as_ref().ok_or("missing paid source")?;let (v,ledger)=self.pending.take().ok_or("no confirmed desk settlement")?;
 let world=walk.outdoor.as_ref();let scoped=world.is_some_and(|(w,_)|w.source_scene==src.destination.serialized_scene&&w.scene_name==src.destination.unity_project_path);
 let observation=g::CrewObservation{visit:v.get(),source:m.present_destination().clone(),source_scene_at_additive_index_one:scoped,loaded_scenes:1+u16::from(world.is_some()),
 connected_players:1,host:true,challenge:false,source_ship_has_landed_before_manual_leave:m.phase()==Phase::CrewLandedCallback&&scoped,
 original_manual_leave_callback_delivered:self.accepted,moving_global_time_forward:src.clock_planet().has_time};
 let f=match g::GordionReturn::start_after_verified_desk_clearance(Arc::clone(src),observation,m.clock(),ledger){Ok(f)=>f,Err(e)=>{self.pending=Some((v,e.paid));return Err(e.why.into())}};
 self.flight=Some(f);self.accepted=false;self.visit=v.get();Ok(())}
 pub fn phase(&self)->Option<ReturnPhase>{use g::Phase as G;use ReturnPhase as R;if self.accepted{return Some(R::DepartureLeverSpecial)};Some(match self.flight.as_ref()?.phase(){
 G::ShipLeavePlaying=>R::ShipLeavePlaying,G::BeforeUnload=>R::BeforeUnload,G::AwaitingUnloadDispatch=>R::UnloadRequestIssued,G::AfterUnloadNeedsFrame=>R::AfterUnloadFrameYield,G::AwaitingActualUnload=>R::AwaitingUnloadAck,G::AwaitingEndGame=>R::AwaitingEndOfGameDelivery,G::BeforeMonitor=>R::BeforeStats,G::BeforeSkippedTimedMusic=>R::BeforeStatsMusic,G::BeforeCleanup=>R::BeforeCleanup,G::AwaitingCleanup=>R::AwaitingCleanupAck,G::AwaitingLocalRevive=>R::AwaitingLocalReviveAck,G::BeforePassTime=>R::BeforePassTime,G::BeforeAllRevived=>R::BeforeAllRevived,G::AwaitingRevivedAcknowledgements=>R::AwaitingAllRevived,G::AwaitingSourceQuotaHost|G::AwaitingSourceQuotaDelivery=>R::QuotaRolloverRequired,G::AwaitingShipReady=>R::AwaitingShipReadyDelivery,G::CrewFiringRequired=>R::FiringRequired,G::StableOrbit=>R::StableOrbit})}
 pub fn credits(&self)->Option<i32>{Some(self.flight.as_ref()?.quota().credits)}
 pub fn clip(&mut self,clip:&str,s:f32,aboard:Option<bool>)->F<Option<Event>>{let f=self.flight.as_mut().ok_or("no live Gordion departure")?;
 if f.phase()!=g::Phase::ShipLeavePlaying{return Ok(None)}
 Ok(f.advance_original_departure_clip(clip,s,aboard.map(|v|g::BoardingAtSourceCallback{local_alive:true,is_in_elevator:v}))?.map(|_|Event::ShipHasLeft))}
 pub fn requested(&self)->Option<ReturnSceneDetach>{let r=self.flight.as_ref()?.unload_request()?;Some(ReturnSceneDetach{destination:r.route,nonce:r.visit,original_additive_scene_index:i32::from(r.source_additive_index)})}
 pub fn unload(&mut self,ack:&ReturnSceneDetach)->F<()>{let f=self.flight.as_mut().ok_or("no Gordion native flight")?;let r=f.unload_request().ok_or("missing original Gordion unload request")?;
 check(r.visit==ack.nonce&&r.route==ack.destination&&i32::from(r.source_additive_index)==ack.original_additive_scene_index,"mismatched Gordion detach")?;Ok(f.acknowledge_original_unload_dispatch(&r)?)}
 pub fn sealed(&self)->Option<g::StableGordionOrbit>{self.flight.as_ref()?.sealed_stable_orbit_observation().ok()}
 pub(super) fn tick_events(&mut self,dt:f32,walk:&Walk,board:&BoardingAuthority)->F<Option<Event>>{use g::Phase as G;use g::Event as X; let f=self.flight.as_mut().ok_or("no Gordion return")?;
 let state=g::ShipObservation{visit:self.visit,source_scene_count:1+u16::from(walk.outdoor.is_some()),observed_local_players:1,connected_players:1,
 loaded_scene7_on_gpu_or_physics:walk.outdoor.is_some(),dungeon_generating:walk.indoor.is_some(),route_or_credit_delivery_pending:false};
 let event=match f.phase(){
 G::ShipLeavePlaying|G::AwaitingUnloadDispatch|G::StableOrbit|G::CrewFiringRequired|G::AwaitingSourceQuotaHost|G::AwaitingSourceQuotaDelivery=>None,
 G::BeforeUnload|G::BeforeMonitor|G::BeforeSkippedTimedMusic|G::BeforeCleanup|G::BeforePassTime|G::BeforeAllRevived=>f.advance_managed_wait(dt)?,
 G::AfterUnloadNeedsFrame=>Some(f.observe_next_source_frame()?),
 G::AwaitingActualUnload=>Some(f.acknowledge_actual_unload(state)?),
 G::AwaitingEndGame=>{check(board.check(walk)?,"end of Company day requires actual surviving crew")?;f.receive_end_game(1,1)?;None},
 G::AwaitingCleanup=>Some(f.observe_original_cleanup_done(state)?),
 G::AwaitingLocalRevive=>{check(board.check(walk)?,"Company revive requires actual aboard player")?;f.observe_revived_local_survivor(state)?;None},
 G::AwaitingRevivedAcknowledgements=>Some(f.observe_all_players_have_revived_host_gate(state,1)?),
 G::AwaitingShipReady=>{let e=f.receive_original_set_ship_ready_to_land(state)?;let proof=f.sealed_stable_orbit_observation()?;if !self.selected {if let Some(slot)=self.save_slot.as_mut(){self.saved=Some(slot.commit(&proof)?);}}
 Some(e)}
 };
 Ok(event.and_then(|e|Some(match e{
 X::RequestActualAdditiveUnload=>Event::RequestRealSceneUnload,X::SourceFrameYielded=>Event::SourceFrameYielded,X::EndGameDeliveryDue=>Event::EndOfGameReceiptAllowed,
 X::SwapMapMonitorToInfo|X::NoTimedStatsMusic=>return None,X::SourcePropsCleanupDue=>Event::CleanupDue,X::ImmediateReviveAfterUntimedCleanup=>Event::ReviveRequested,
 X::DayAdvancedAndMarketRefreshDue=>Event::DayAdvanced,X::AllRevivedHostGateDue=>Event::ReviveHostGateDue,X::AllPlayersHaveRevivedReceiptDue=>Event::AllPlayersHaveRevivedDeliveryDue,
 X::SetNewProfitQuotaHostDue=>Event::QuotaRolloverDue,X::OriginalCrewFiringDue=>Event::CrewFiringDue,X::SetShipReadyToLandAndAutoSave=>Event::ShipReadyToLandAndAutoSave,_=>return None})))
 }
}