//! Live local-authority LungApparatus from a surviving SpawnSyncedObject (not a generic random scrap).
//! Unity world coordinates. Keeps the authority ID distinct from marker and prefab IDs.
use super::{check,source::json_file,Vec3,Path,F};
use crate::flashlight_drop::{rotate,DropRules,Fall};
use lre_original_dungeon::placement::{FactoryEcs,prop_visibility::{FloorActivity,State}};
use serde_json::{json,Value as J};
use std::sync::Arc;
const TILE:&str="sharedassets3.assets:8137";
const OWNER:&str="sharedassets3.assets:8249";
const PREFAB:&str="sharedassets1.assets:3391";
const CONFIG:&str="sharedassets1.assets:17515";
pub const APPARATUS_MANIFEST:&str="assets/private-factory-fixtures/seed139-apparatus/manifest.json";
#[derive(Clone,Copy,Debug,PartialEq)]
pub enum ApparatusPose { World{position:Vec3,rotation_xyzw:[f32;4]}, LocalItemHolder }
#[derive(Clone,Copy,Debug,PartialEq)]
pub struct ApparatusPresentation{pub instance_id:u64,pub scrap_value:i32,pub pose:ApparatusPose,pub powered:bool,pub outside_ship:bool}
#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub(crate) enum Side {Factory, Moon, Ship}
#[derive(Clone,Copy,Debug)]
pub(crate) struct Pose{pub p:Vec3,pub q:[f32;4]}
pub(crate) struct Spec{docked:Pose,center:Vec3,half:Vec3,value:i32,powered:bool,pub weight:f32,pub drop:DropRules}
fn arr<const N:usize>(j:&J)->F<[f32;N]>{let a=j.as_array().filter(|a|a.len()==N).ok_or("bad apparatus vector")?;
 let mut r=[0.;N];for (v,x) in r.iter_mut().zip(a){*v=x.as_f64().ok_or("absent apparatus number")? as f32;check(v.is_finite(),"nonfinite apparatus number")?;}Ok(r)}
impl Spec{
 pub fn load(root:&Path,world:&FactoryEcs)->F<Option<Arc<Self>>>{
  let file=root.join(APPARATUS_MANIFEST);if world.certified_map_seed()!=Some(139)||!file.exists(){return Ok(None)}
  let mask=json_file(&root.join("assets/private-factory-fixtures/seed139-active-prop-state.json"))?;
  let a=FloorActivity::from_source_replay(&mask,world)?;
  check(a.lookup(19,TILE,OWNER)?==State::Active,"apparatus source prop not active")?;
  Self::load_fixture(root).map(Some)
 }
 fn load_fixture(root:&Path)->F<Arc<Self>>{
  let j=json_file(&root.join(APPARATUS_MANIFEST))?;
  check(j["schema"]==1&&j["mapSeed"]==139&&j["slot"]==19&&j["tile"]==TILE&&j["markerOwner"]==OWNER&&j["marker"]=="sharedassets3.assets:35096"&&j["markerTransform"]=="sharedassets3.assets:20696"&&j["spawnPrefab"]==PREFAB&&j["itemConfig"]==CONFIG&&j["catalogueIndex"]==7&&j["networkComponent"]=="sharedassets1.assets:17833"&&j["lungComponent"]=="sharedassets1.assets:18443","wrong or inactive factory lung source")?;
  let f=&j["item"];let g=&j["grabbable"];let b=&j["boxes"][0];
  check(f["isScrap"]==1&&f["twoHanded"]==1&&f["twoHandedAnimation"]==1&&f["grabAnim"]=="HoldLung"&&f["itemSpawnsOnGround"]==0&&f["itemId"]==3&&f["spawnPrefab"]["ref"]=="sharedassets1.assets:3390"&&g["grabbable"]==1&&g["isLungDocked"]==1&&g["isLungPowered"]==1&&g["scrapValue"]==80,"unexpected stock apparatus item/prop")?;
  check(b["id"]=="sharedassets1.assets:15322"&&b["owner"]==PREFAB&&b["layer_name"]=="Props"&&b["tag_name"]=="PhysicsProp"&&b["is_trigger"]==false&&b["active"]==true&&b["enabled"]==true&&j["boxes"][1]["layer_name"]=="ScanNode","wrong source-grabbable layer or collider")?;
  let c:Vec3=arr(&b["center"])?;let size:Vec3=arr(&b["size"])?;let mut scale=[0.;3];
  for k in 0..3{let row:[f32;4]=arr(&b["matrix"][k])?;scale[k]=row[k];check(row.iter().enumerate().all(|(i,&x)|if i==k{x>0.}else{x.abs()<1e-6})&&size[k]>0.,"unsupported source collider frame")?;}
  let q:[f32;4]=arr(&j["spawnRotation"])?;check((q.iter().map(|v|v*v).sum::<f32>()-1.).abs()<0.0001,"invalid stock apparatus rotation")?;
  let drop=DropRules::load(&root.join("assets"))?.ok_or("missing original shared fall curves")?.for_item(f)?;
  Ok(Arc::new(Self{docked:Pose{p:arr(&j["spawnPosition"])?,q},center:std::array::from_fn(|i|c[i]*scale[i]),half:std::array::from_fn(|i|size[i]*0.5*scale[i]),value:g["scrapValue"].as_i64().unwrap() as i32,powered:g["isLungPowered"]==1,weight:f["weight"].as_f64().ok_or("no source weight")? as f32,drop}))
 }
}
#[derive(Clone,Copy)]
enum Where{Docked,Held{slot:u8},Counter{visit:u64,local:Vec3,pose:Pose},Loose{side:Side,pose:Pose,fall:Option<Fall>}}
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub struct ApparatusScrapInventory{pub instance_id:u64,pub source_item:&'static str,pub scrap_value:i32,pub held_by_local:bool,pub in_ship:bool,pub scanner_known:bool,pub was_touched:bool}
pub(crate) struct Actor{id:u64,spec:Arc<Spec>,state:Where,undock:f32,seen:bool,touched:bool}
impl Actor{
 fn pose(&self,side:Side)->Option<Pose>{match self.state{Where::Docked if side==Side::Factory=>Some(self.spec.docked),Where::Counter{pose,..} if side!=Side::Factory=>Some(pose),Where::Loose{side:s,pose,..} if s==side||s==Side::Ship&&side==Side::Moon||s==Side::Moon&&side==Side::Ship=>Some(pose),_=>None}}
 fn target(&self,side:Side,eye:Vec3,d:Vec3,max:f32)->Option<f32>{let w=self.pose(side)?;let q=[-w.q[0],-w.q[1],-w.q[2],w.q[3]];let e=super::sub(rotate(q,super::sub(eye,w.p)),self.spec.center);let v=rotate(q,d);let mut lo=0f32;let mut hi=max;let mut outside=false;
  for k in 0..3{let h=self.spec.half[k];outside|=e[k].abs()>h;if v[k].abs()<1e-7{if e[k].abs()>h{return None}}else{let a=(-h-e[k])/v[k];let b=(h-e[k])/v[k];lo=lo.max(a.min(b));hi=hi.min(a.max(b));if hi<lo{return None}}}outside.then_some(lo)}
 fn frame(&self,side:Side)->Option<ApparatusPresentation>{let pose=match self.state{Where::Held{..}=>ApparatusPose::LocalItemHolder,_=>{let p=self.pose(side)?;ApparatusPose::World{position:p.p,rotation_xyzw:p.q}}};let outside_ship=match self.state{Where::Held{..}=>side==Side::Moon,Where::Counter{..}=>true,Where::Loose{side,..}=>side==Side::Moon,Where::Docked=>false};Some(ApparatusPresentation{instance_id:self.id,scrap_value:self.spec.value,pose,powered:self.spec.powered,outside_ship})}
}
#[derive(Default)]pub(crate) struct Runtime{pub pending:Option<Arc<Spec>>,actors:Vec<Actor>, pub grab_timer:f32, pub factory_power_off:bool, pub first_flicker:bool,pub radiation_warning:bool}
impl Runtime{
 pub(crate) fn can_spawn_synced(&self,id:u64)->bool{
    id>0&&!self.actors.iter().any(|a|a.id==id||matches!(a.state,Where::Docked))
 }
 pub fn spawn(&mut self,id:u64,s:Arc<Spec>)->F<()>{
  check(id>0&&!self.actors.iter().any(|a|a.id==id||matches!(a.state,Where::Docked)),"duplicate live apparatus")?;
  self.actors.push(Actor{id,spec:s,state:Where::Docked,undock:-1.,seen:false,touched:false});Ok(())
 }
 pub fn selected(&self)->Option<(u64,u8,f32,f32)>{self.actors.iter().find_map(|a|if let Where::Held{slot}=a.state{Some((a.id,slot,a.spec.weight,a.spec.drop.offset))}else{None})}
 pub fn aimed(&self,side:Side,eye:Vec3,d:Vec3,max:f32,obstacle:Option<f32>)->Option<(u64,Vec3,f32)>{let u=super::unit(d).ok()?;let cap=obstacle.unwrap_or(max).min(max);if !cap.is_finite()||cap<=0.{return None}
 self.actors.iter().filter(|a|!matches!(a.state,Where::Counter{..})).filter_map(|a|Some((a.id,a.pose(side)?.p,a.target(side,eye,u,cap)?))).min_by(|a,b|a.2.total_cmp(&b.2))}
 pub fn counter_ids(&self,visit:u64)->Vec<u64>{self.actors.iter().filter(|a|matches!(a.state,Where::Counter{visit:v,..} if v==visit)).map(|a|a.id).collect()}
 pub fn counter_world_ray(&self,side:Side,eye:Vec3,dir:Vec3,max:f32)->Option<f32>{self.actors.iter().filter_map(|a|a.target(side,eye,dir,max)).min_by(|a,b|a.total_cmp(b))}
 pub fn bind_counter(&mut self,id:u64,visit:u64,local:Vec3,world:Vec3,yaw:f32)->Option<i32>{let a=self.actors.iter_mut().find(|a|a.id==id&&matches!(a.state,Where::Held{..}))?;
   let q=crate::flashlight_drop::item_rest_rotation(&a.spec.drop,yaw)?;a.state=Where::Counter{visit,local,pose:Pose{p:world,q}};Some(a.spec.value)}
 pub fn follow_counter(&mut self,visit:u64,world:impl Fn(Vec3)->Vec3){for a in &mut self.actors{if let Where::Counter{visit:v,local,pose}=&mut a.state{if *v==visit{pose.p=world(*local)}}}}
 pub fn remove_sold(&mut self,visit:u64,ids:&[std::num::NonZeroU64])->F<()>{check(ids.iter().all(|id|self.counter_ids(visit).contains(&id.get())),"required original physical desk member absent")?;
    self.actors.retain(|a|!matches!(a.state,Where::Counter{visit:v,..} if v==visit&&ids.iter().any(|i|a.id==i.get())));Ok(())}
 pub fn actor_exists(&self,id:u64)->bool{self.actors.iter().any(|a|a.id==id)}
 pub fn grab(&mut self,id:u64,slot:u8)->bool{if slot>3||self.selected().is_some(){return false}let Some(a)=self.actors.iter_mut().find(|a|a.id==id)else{return false};if matches!(a.state,Where::Docked){a.undock=0.}a.state=Where::Held{slot};a.touched=true;a.seen=true;self.grab_timer=0.4;true}
 pub fn drop_held(&mut self,id:u64,side:Side,start:Pose,to:Vec3,yaw:f32)->bool{let Some(a)=self.actors.iter_mut().find(|a|a.id==id&&matches!(a.state,Where::Held{..}))else{return false};let Some(f)=Fall::new(&a.spec.drop,start.p,start.q,to,yaw)else{return false};a.state=Where::Loose{side,pose:start,fall:Some(f)};true}
 pub fn tick(&mut self,dt:f32){self.grab_timer=(self.grab_timer-dt).max(0.);for a in &mut self.actors{if a.undock>=0. {let old=a.undock;a.undock+=dt;self.first_flicker|=old<1.1&&a.undock>=1.1;self.factory_power_off|=old<3.6&&a.undock>=3.6;self.radiation_warning|=old<4.35&&a.undock>=4.35;}
  if let Where::Loose{pose,fall,..}=&mut a.state{if let Some(f)=fall{let(p,q,done)=f.step(dt,&a.spec.drop);*pose=Pose{p,q};if done{*fall=None;}}}}}
 #[cfg(feature="live-return")]
 pub(crate) fn detach_to_actual_ship(&mut self,frame:&super::campaign_cargo::ShipFrame){
    self.actors.retain_mut(|a|match &mut a.state{
        Where::Held{..}=>true,
        Where::Loose{side,pose,..} if matches!(side,Side::Ship|Side::Moon)&&frame.contains(pose.p.map(f64::from))=>{*side=Side::Ship;true}
        _=>false,
    });
    for a in &mut self.actors{a.undock=-1.;}
    self.pending=None;self.factory_power_off=false;self.first_flicker=false;self.radiation_warning=false;
 }
 #[cfg(feature="live-return")]
 pub(crate) fn snapshot_ship_cargo(&self,frame:&super::campaign_cargo::ShipFrame,out:&mut Vec<super::campaign_cargo::ShipItem>)->F<()>{
    for a in &self.actors{
        match a.state{
            Where::Held{..}=>return Err("Put carried apparatus down inside the ship before saving cargo".into()),
            Where::Loose{side:Side::Ship|Side::Moon,pose,fall} if frame.contains(pose.p.map(f64::from))=>{
                check(fall.is_none(),"boarded apparatus still falling")?;
                out.push(super::campaign_cargo::ShipItem{id:a.id,source_item:CONFIG.into(),scrap_value:Some(a.spec.value),
                    ship_position:frame.local(pose.p.map(f64::from)),ship_rotation:pose.q.map(f64::from),battery_charge:None});
            }
            _=>{}
        }
    }
    Ok(())
 }
 #[cfg(feature="live-return")]
 pub(crate) fn prepare_ship_restore(root:&Path,frame:&super::campaign_cargo::ShipFrame,cargo:&super::campaign_cargo::ShipCargo)->F<Self>{
    let mut result=Self::default();let rows=cargo.items.iter().filter(|x|x.source_item==CONFIG).collect::<Vec<_>>();
    if !rows.is_empty(){
        let spec=Spec::load_fixture(root)?;
        for x in rows{
            check(x.scrap_value==Some(spec.value)&&x.battery_charge.is_none()&&!result.actor_exists(x.id),"saved apparatus does not match the real source")?;
            let p=frame.world(x.ship_position)?.map(|v|v as f32);let q=x.ship_rotation.map(|v|v as f32);
            result.actors.push(Actor{id:x.id,spec:spec.clone(),state:Where::Loose{side:Side::Ship,pose:Pose{p,q},fall:None},undock:-1.,seen:true,touched:true});
        }
    }
    Ok(result)
 }
 pub fn detach(&mut self){self.actors.retain(|a|matches!(a.state,Where::Held{..}|Where::Loose{side:Side::Ship,..}));for a in &mut self.actors{a.undock=-1.;}self.pending=None;self.factory_power_off=false;self.first_flicker=false;self.radiation_warning=false}
 pub fn mark_scanned(&mut self,id:u64)->bool{let Some(a)=self.actors.iter_mut().find(|x|x.id==id)else{return false};if a.seen{return false}a.seen=true;true}
 pub fn inventory(&self,local_in_ship:bool,in_ship:impl Fn(Vec3)->bool)->Vec<ApparatusScrapInventory>{self.actors.iter().map(|a|{
   let held=matches!(a.state,Where::Held{..});let boarded=match a.state{Where::Held{..}=>local_in_ship,Where::Loose{side:Side::Ship,pose,..}|Where::Loose{side:Side::Moon,pose,..}=>in_ship(pose.p),_=>false};
   ApparatusScrapInventory{instance_id:a.id,source_item:CONFIG,scrap_value:a.spec.value,held_by_local:held,in_ship:boarded,scanner_known:a.seen,was_touched:a.touched}
 }).collect()}
 pub fn frames(&self,side:Side)->Vec<ApparatusPresentation>{self.actors.iter().filter_map(|a|a.frame(side)).collect()}
 pub fn receipt(&self)->J{json!({"sourcePrefab":PREFAB,"itemConfig":CONFIG,"actors":self.actors.iter().map(|a|json!({"id":a.id,"value":a.spec.value,"state":match a.state{Where::Docked=>"docked",Where::Held{..}=>"held",Where::Loose{..}=>"dropped",Where::Counter{..}=>"company-counter"}})).collect::<Vec<_>>(),"first_flicker":self.first_flicker,"factory_power_off":self.factory_power_off,"radiation_warning":self.radiation_warning,"server_rng_min_enemies":"not simulated","replicated":false})}
}
#[cfg(test)]#[path="apparatus_test.rs"] mod tests;
