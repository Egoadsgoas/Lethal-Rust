//! A local Rust-only paid checkpoint. Source ES3, installed game and other slots are never written.
use std::path::Path;
use super::{Result,StableGordionOrbit};
use lre_original_progress_save::{Defaults,orbit::{Commit,OrbitSlot,Revision}};
pub use lre_original_progress_save::orbit::{Resume as CampaignResume,ShipCargo,ShipItem,SHIP_CARGO_LIMIT};
use lre_original_return_orbit_save::OrbitSources;
pub struct PaidOrbitSlot { sources:OrbitSources, slot:OrbitSlot, at_start:Revision, label:String }
impl PaidOrbitSlot{
 pub fn open(assets:&Path,label:&str)->Result<Self>{let sources=OrbitSources::load(assets)?;let slot=OrbitSlot::slot(label)?;
 let at_start=slot.revision(&sources.catalog)?;Ok(Self{sources,slot,at_start,label:label.to_owned()})}
 pub fn selected(port_root:&Path,label:&str)->Result<Self>{
    let sources=OrbitSources::load(port_root.join("assets"))?;
    let slot=OrbitSlot::selected_campaign(port_root,label)?;
    let at_start=slot.revision(&sources.catalog)?;
    Ok(Self{sources,slot,at_start,label:label.to_owned()})
 }
 pub fn resume(&self,assets:&Path)->Result<Option<CampaignResume>>{
    let data:serde_json::Value=serde_json::from_slice(&std::fs::read(assets.join("original-gameplay-serialized.json")).map_err(|e|e.to_string())?).map_err(|e|e.to_string())?;
    // Only the exact existing keys are read; the two unused Defaults fields
    // are not consumed by an orbit record's explicit route/economy restore.
    let basis=Defaults::from_extracted(&data,0,0)?;
    let r=self.at_start.read(&self.sources.catalog,&basis)?;
    if let Some(x)=&r{
        if x.optional.seed.is_some() ||
           x.optional.story_logs.as_ref().is_some_and(|s|!s.is_empty()) || x.optional.enemy_scans.as_ref().is_some_and(|s|!s.is_empty()) ||
           x.optional.warranty_ticket==Some(true) || x.optional.shown_ad==Some(true){
            return Err("unsupported saved campaign fields; refusing partial restore".into());
        }
    }
    Ok(r)
 }
 pub fn commit_regular(&mut self,proof:&lre_original_mission_session::departure::StableOrbit,cargo:ShipCargo)->Result<serde_json::Value>{
    let count=cargo.items.len();
    let p=self.sources.prepare(proof,&self.slot,&self.at_start)?.with_ship_cargo(cargo)?;
    let commit=self.slot.commit(&self.sources.catalog,&p)?;
    let rev=match commit{Commit::Written{revision}|Commit::AlreadyCommitted{revision}|Commit::Unchanged{revision}=>revision,other=>return Err(format!("ordinary campaign save was not applied: {other:?}"))};
    let saved=self.slot.revision(&self.sources.catalog)?;if saved.number()!=Some(rev){return Err("ordinary save did not preserve the same Rust slot".into())}
    self.at_start=saved;let q=proof.quota();let d=proof.destination();
    Ok(serde_json::json!({"slot":self.label,"revision":rev,"route":d.route_index,"scene":d.scene_name,"credits":q.credits,"sold":q.sold,"target":q.target,
        "timeLeft":q.time_left,"buyingRate":q.buying_rate,"shipCargoCount":count,"paid":null}))
 }
 pub fn commit(&mut self,proof:&StableGordionOrbit)->Result<serde_json::Value>{self.commit_inner(proof,None)}
 pub fn commit_with_cargo(&mut self,proof:&StableGordionOrbit,cargo:ShipCargo)->Result<serde_json::Value>{self.commit_inner(proof,Some(cargo))}
 fn commit_inner(&mut self,proof:&StableGordionOrbit,cargo:Option<ShipCargo>)->Result<serde_json::Value>{
 let p=proof.prepare_paid_save(&self.sources,&self.slot,&self.at_start)?;
 let cargo_count=cargo.as_ref().map(|x|x.items.len());
 let p=if let Some(cargo)=cargo{p.with_ship_cargo(cargo)?}else{p};
 let commit=self.slot.commit(&self.sources.catalog,&p)?;
 let rev=match commit{Commit::Written{revision}|Commit::AlreadyCommitted{revision}=>revision,other=>return Err(format!("paid commit unexpectedly not applied: {other:?}"))};
 let saved=self.slot.revision(&self.sources.catalog)?;if saved.number()!=Some(rev){return Err("paid write did not advance same Rust slot".into())}
 self.at_start=saved;
 let q=proof.quota(); Ok(serde_json::json!({"slot":self.label,"revision":rev,"visit":proof.visit(),"route":proof.route().route_index,"scene":proof.route().scene_name,"credits":q.credits,"sold":q.sold,"target":q.target,"timeLeft":q.time_left,"buyingRate":q.buying_rate,"paid":proof.cleared_payment(),"shipCargoCount":cargo_count}))
 }
}