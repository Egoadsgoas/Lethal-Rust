//! Source-bound, caller-authoritative Hoarding Bug inventory handoff.
//! No spawn, NavMesh baking, movement, attack timing or loot fabrication. A real game
//! adapter must use this ledger INSTEAD OF independently mutating its item owner.
//! Enemy behavior here implements the requested loot/anger contract, not verified C# parity.
use crate::{Item, Position, Source};
use serde_json::Value;
use std::{collections::{BTreeMap,BTreeSet},num::NonZeroU64,path::Path};

type R<T>=Result<T,String>;
#[derive(Clone,Copy,Debug,Eq,PartialEq,Ord,PartialOrd,Hash)]
pub struct EntityId(NonZeroU64);
impl EntityId {
    pub fn new(id:u64)->R<Self>{ NonZeroU64::new(id).map(Self).ok_or("zero live authority entity id".into()) }
    pub fn get(self)->u64{self.0.get()}
}
/// Read actual type/rig fields. No fabricated movement, detection radius, cooldown or HP.
#[derive(Clone,Debug)]
pub struct BugSource {
    pub enemy_type:String,pub prefab:String,pub ai:String,pub controller:String,
    pub power_level:f32,pub diversity_power_level:u32,pub max_count:u32,
    pub stun_time_multiplier:f32,pub door_speed_multiplier:f32,
    pub chase_animator_parameter:String,
}
impl BugSource {
    pub fn load(root:&Path)->R<Self>{
        let read=|p:&str|->R<Value>{let b=std::fs::read(root.join(p)).map_err(|e|e.to_string())?;serde_json::from_slice(&b).map_err(|e|e.to_string())};
        let j=read("assets/original-spawn-serialized.json")?;
        let row=j["classes"]["EnemyType"].as_array().and_then(|a|a.iter().find(|r|r["name"]=="HoarderBug")).ok_or("missing HoarderBug EnemyType")?;
        let f=&row["fields"];
        let rig=read("assets/private-enemy-rigs/sharedassets1.assets_17490/manifest.json")?;
        let text=|v:&Value|->R<String>{v.as_str().filter(|s|!s.is_empty()).map(str::to_owned).ok_or("missing source binding".into())};
        let num=|n:&str|->R<f32>{f[n].as_f64().map(|x|x as f32).filter(|x|x.is_finite()&&*x>=0.).ok_or_else(||format!("invalid source {n}"))};
        let uint=|n:&str|->R<u32>{f[n].as_u64().and_then(|x|u32::try_from(x).ok()).ok_or_else(||format!("invalid source {n}"))};
        let chase=rig["graph"]["parameters_in_source_order"].as_array().and_then(|a|a.iter().find(|v|v["name"]=="Chase"&&v["native_type_name"]=="bool")).ok_or("missing Chase bool source")?;
        if j["schema"]!=1||rig["schema"]!=1||row["id"]!=rig["enemy"]||f["enemyPrefab"]["ref"]!=rig["prefab"]||rig["name"]!="HoarderBug"||f["isOutsideEnemy"]!=0||f["spawningDisabled"]!=0{return Err("HoarderBug source/rig pair not admitted".into())}
        Ok(Self{enemy_type:text(&row["id"])?,prefab:text(&rig["prefab"])?,ai:text(&rig["ai"])?,controller:text(&rig["controller"])?,power_level:num("PowerLevel")?,diversity_power_level:uint("DiversityPowerLevel")?,max_count:uint("MaxCount")?,stun_time_multiplier:num("stunTimeMultiplier")?,door_speed_multiplier:num("doorSpeedMultiplier")?,chase_animator_parameter:text(&chase["name"])?})
    }
}
/// An observation from a live game adapter, never a request to create a loot entity.
#[derive(Clone,Copy,Debug)]
pub struct ObservedScrap<'a> {
    pub id:EntityId,pub item_config:&'a str,pub prefab_root:&'a str,pub scrap_value:i32,
    pub position:Position,pub in_ship_room:bool,pub generation:u64,
}
#[derive(Clone,Copy,Debug,PartialEq)]
pub enum Location {
    Loose{position:Position,in_ship_room:bool},
    PlayerHeld(EntityId), EnemyHeld(EntityId), Nest{owner:EntityId,position:Position},
}
#[derive(Clone,Copy,Debug)]
pub struct ScrapView<'a>{
    pub instance_id:EntityId,pub item:&'a Item,pub value:i32,pub revision:u64,
    pub location:Location,pub claimed_by:Option<EntityId>,
    pub held_by_enemy:Option<EntityId>,pub held_by_player:Option<EntityId>,
}
#[derive(Clone,Copy,Debug)]
struct Actor<'a>{id:EntityId,item:&'a Item,value:i32,revision:u64,location:Location,claim:Option<EntityId>}
impl<'a> Actor<'a>{
 fn view(&self)->ScrapView<'a>{ScrapView{instance_id:self.id,item:self.item,value:self.value,revision:self.revision,location:self.location,claimed_by:self.claim,held_by_enemy:match self.location{Location::EnemyHeld(id)=>Some(id),_=>None},held_by_player:match self.location{Location::PlayerHeld(id)=>Some(id),_=>None}}}
 fn bump(&mut self)->R<()> {self.revision=self.revision.checked_add(1).ok_or("item revision overflow")?;Ok(())}
}
#[derive(Clone,Copy,Debug,PartialEq)]
pub struct Nest{pub anchor:EntityId,pub position:Position}
#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub enum State {Searching,Approaching(EntityId),Returning(EntityId),AtNest,Angry(EntityId)}
#[derive(Clone,Copy,Debug)]
struct Bug{nest:Nest,state:State}
#[derive(Clone,Copy,Debug,PartialEq)]
pub enum Destination{Loot{item:EntityId,position:Position,revision:u64},Nest(Nest),Player(EntityId),None}
/// Genuine runtime path-query outcome, not Euclidean distance or planned test path.
#[derive(Clone,Copy,Debug,PartialEq)]
pub enum Route {Unobserved,Blocked,Reachable{cost:f32}}
/// Exact live spawn gate. Current source-only Factory Recast diagnostics DO NOT qualify.
#[derive(Clone,Copy,Debug)]
pub struct BugAdmission {
    pub entity:EntityId,pub generation:u64,pub actually_spawned:bool,
    pub runtime_navigation_ready:bool,pub nest:Nest,pub nest_observed:bool,pub nest_in_ship_room:bool,
}
/// Produced by current scene collision/interact system. No fixed radius guessed here.
/// Revision ties the observed contact to the same item state that will be committed.
#[derive(Clone,Copy,Debug)]
pub struct Contact {
    pub generation:u64,pub actor:EntityId,pub item:EntityId,pub expected_revision:u64,
    pub physically_confirmed:bool,
}
#[derive(Clone,Copy,Debug)]
pub struct NestArrival{
    pub generation:u64,pub enemy:EntityId,pub item:EntityId,pub expected_revision:u64,
    pub anchor:EntityId,pub physically_confirmed:bool,pub grounded_drop_position:Position,
}
#[derive(Clone,Debug,PartialEq)]
pub struct TheftReceipt{pub item:EntityId,pub player:EntityId,pub angered:Vec<EntityId>}
/// Owned local world/round authority. All state changes are serialized by its mutable
/// borrow; stale competing contact observations cannot duplicate inventory. Integration
/// must not keep this ledger AND a divergent player/enemy owner for the same item.
pub struct HoardingLedger<'a>{
    source:&'a Source, generation:u64, items:BTreeMap<EntityId,Actor<'a>>,
    bugs:BTreeMap<EntityId,Bug>,
}
fn finite(p:Position)->bool{p.into_iter().all(f32::is_finite)}
impl<'a> HoardingLedger<'a>{
 pub fn new(source:&'a Source,generation:u64)->R<Self>{
    if generation==0{return Err("invalid world generation".into())}
    Ok(Self{source,generation,items:BTreeMap::new(),bugs:BTreeMap::new()})
 }
 /// Binds the authoritative actor to the original Item and root GrabbableObject PPtrs,
 /// not a serialized itemId or prefab alone. Two instances may share a source Item.
 pub fn admit_scrap(&mut self,obs:ObservedScrap<'_>)->R<()>{
    if obs.generation!=self.generation||!finite(obs.position)||obs.scrap_value<0||self.items.contains_key(&obs.id)||self.bugs.contains_key(&obs.id){return Err("invalid/stale/duplicate live scrap actor".into())}
    let item=self.source.items.iter().find(|i|i.id==obs.item_config).ok_or("unknown original item config")?;
    if !item.is_scrap||item.prefab.as_deref()!=Some(obs.prefab_root)||item.root_grabbable.root!=obs.prefab_root||item.root_grabbable.item_properties!=item.id{return Err("not an admitted scrap/root identity".into())}
    self.items.insert(obs.id,Actor{id:obs.id,item,value:obs.scrap_value,revision:0,location:Location::Loose{position:obs.position,in_ship_room:obs.in_ship_room},claim:None});Ok(())
 }
 pub fn admit_bug(&mut self,cfg:&BugSource,source_enemy_type:&str,a:BugAdmission)->R<()>{
    if source_enemy_type!=cfg.enemy_type||cfg.max_count==0||self.bugs.len()>=cfg.max_count as usize||a.generation!=self.generation||!a.actually_spawned||!a.runtime_navigation_ready||!a.nest_observed||a.nest_in_ship_room||!finite(a.nest.position)||self.bugs.contains_key(&a.entity)||self.items.contains_key(&a.entity)||a.entity==a.nest.anchor{return Err("no source-authorized live bug / nest / navigation admission".into())}
    self.bugs.insert(a.entity,Bug{nest:a.nest,state:State::Searching});Ok(())
 }
 pub fn item(&self,id:EntityId)->Option<ScrapView<'a>>{self.items.get(&id).map(Actor::view)}
 pub fn state(&self,enemy:EntityId)->Option<State>{self.bugs.get(&enemy).map(|b|b.state)}
 pub fn live_loot_value(&self)->i64{self.items.values().map(|i|i64::from(i.value)).sum()}
 fn held_item(&self,enemy:EntityId)->Option<EntityId>{self.items.values().find(|i|i.location==Location::EnemyHeld(enemy)).map(|i|i.id)}
 fn candidate(a:&Actor<'_>,enemy:EntityId)->Option<Position>{
    if a.claim.is_some_and(|x|x!=enemy){return None}
    match a.location {Location::Loose{position,in_ship_room:false}=>Some(position),_=>None}
 }
 /// Select from actual reachable external-to-ship loose scrap. An unobserved NavMesh
 /// route never authorizes target selection (no jump/teleport, no made-up waypoint).
 /// Deterministic path-cost and instance-ID tie-breaking are a native policy.
 pub fn choose(&mut self,enemy:EntityId,mut route:impl FnMut(EntityId,Position)->Route)->R<Destination>{
    let b=*self.bugs.get(&enemy).ok_or("unknown bug")?;
    if let State::Angry(player)=b.state{return Ok(Destination::Player(player))}
    if let Some(item)=self.held_item(enemy){
       self.bugs.get_mut(&enemy).unwrap().state=State::Returning(item);
       return Ok(match route(b.nest.anchor,b.nest.position){Route::Reachable{cost}if cost.is_finite()&&cost>=0.=>Destination::Nest(b.nest),_=>Destination::None})
    }
    let mut best:Option<(f32,EntityId,Position,u64)>=None;
    for a in self.items.values(){let Some(pos)=Self::candidate(a,enemy)else{continue};let Route::Reachable{cost}=route(a.id,pos)else{continue};if !cost.is_finite()||cost<0.{return Err("invalid path-cost observation".into())}
       if best.as_ref().is_none_or(|(c,id,_,_)|cost.total_cmp(c).is_lt()||cost.total_cmp(c).is_eq()&&a.id<*id){best=Some((cost,a.id,pos,a.revision));}
    }
    if let Some((_,item,position,revision))=best{
       self.bugs.get_mut(&enemy).unwrap().state=State::Approaching(item);Ok(Destination::Loot{item,position,revision})
    }else{
       self.bugs.get_mut(&enemy).unwrap().state=State::Searching;Ok(Destination::None)
    }
 }
 fn checked_contact(&self,c:Contact)->R<Actor<'a>> {
    let a=*self.items.get(&c.item).ok_or("no live item")?;
    if c.generation!=self.generation||a.revision!=c.expected_revision||!c.physically_confirmed||c.actor==c.item{return Err("stale/unconfirmed physical contact".into())}Ok(a)
 }
 /// Real contact after approach. A contested simultaneous pickup can win only once.
 pub fn enemy_pickup(&mut self,c:Contact)->R<()>{
    let mut a=self.checked_contact(c)?;
    let b=self.bugs.get(&c.actor).ok_or("unknown bug")?;
    if b.state!=State::Approaching(c.item)||self.held_item(c.actor).is_some()||Self::candidate(&a,c.actor).is_none(){return Err("enemy cannot acquire current item".into())}
    a.bump()?;a.location=Location::EnemyHeld(c.actor);a.claim=Some(c.actor);
    self.items.insert(a.id,a);self.bugs.get_mut(&c.actor).unwrap().state=State::Returning(c.item);Ok(())
 }
 /// Navigator must actually arrive at the recorded nest and the world must report the
 /// grounded drop point. No direct teleport of the enemy or its loot.
 pub fn deposit(&mut self,n:NestArrival)->R<()>{
    let b=*self.bugs.get(&n.enemy).ok_or("unknown bug")?;
    let mut a=*self.items.get(&n.item).ok_or("unknown held item")?;
    if n.generation!=self.generation||!n.physically_confirmed||!finite(n.grounded_drop_position)||b.nest.anchor!=n.anchor||a.revision!=n.expected_revision||a.location!=Location::EnemyHeld(n.enemy)||a.claim!=Some(n.enemy){return Err("invalid nest/drop contact".into())}
    a.bump()?;a.location=Location::Nest{owner:n.enemy,position:n.grounded_drop_position};
    self.items.insert(a.id,a);if !matches!(b.state,State::Angry(_)){self.bugs.get_mut(&n.enemy).unwrap().state=State::AtNest;}Ok(())
 }
 /// Authority calls only when the real player inventory has admitted this contact.
 /// Enemies are made angry as part of the same serialized transfer; no timer guessed.
 pub fn player_pickup(&mut self,c:Contact)->R<TheftReceipt>{
    let mut a=self.checked_contact(c)?;
    if self.bugs.contains_key(&c.actor)||self.items.contains_key(&c.actor)||!matches!(a.location,Location::Loose{..}|Location::Nest{..}){return Err("player cannot acquire current item".into())}
    let mut angry=BTreeSet::new();
    if let Some(owner)=a.claim{if self.bugs.contains_key(&owner){angry.insert(owner);}}
    for (&id,b) in &self.bugs{if b.state==State::Approaching(a.id){angry.insert(id);}}
    a.bump()?;a.location=Location::PlayerHeld(c.actor);
    self.items.insert(a.id,a);
    for id in &angry{self.bugs.get_mut(id).unwrap().state=State::Angry(c.actor);}
    Ok(TheftReceipt{item:c.item,player:c.actor,angered:angry.into_iter().collect()})
 }
 /// World confirms the physical drop; no stand-in object is created. Keep nest claim
 /// so the same enemy, not an unrelated fake item, can recognize its stolen loot.
 pub fn player_drop(&mut self,c:Contact,pos:Position,in_ship_room:bool)->R<()>{
    let mut a=self.checked_contact(c)?;
    if a.location!=Location::PlayerHeld(c.actor)||!finite(pos){return Err("invalid player drop".into())}
    a.bump()?;a.location=Location::Loose{position:pos,in_ship_room};self.items.insert(a.id,a);Ok(())
 }
 /// The real physics owner reports that an unheld item rolled/entered the ship.
 /// Stale path/contact observations become invalid when the location changes.
 pub fn observe_loose_position(&mut self,id:EntityId,revision:u64,generation:u64,pos:Position,in_ship_room:bool)->R<()>{
    let mut a=*self.items.get(&id).ok_or("unknown loose actor")?;
    if generation!=self.generation||a.revision!=revision||!finite(pos)||!matches!(a.location,Location::Loose{..}){return Err("invalid loose actor update".into())}
    let loc=Location::Loose{position:pos,in_ship_room};
    if a.location!=loc {a.bump()?;a.location=loc;self.items.insert(a.id,a);}Ok(())
 }
 /// External authoritative behavior event, not an invented timeout: e.g. target ceased
 /// to be valid. Caller must obtain and own this event from real player/enemy simulation.
 pub fn clear_anger(&mut self,enemy:EntityId,player:EntityId,generation:u64,confirmed:bool)->R<()>{
    let carry=self.held_item(enemy);
    let b=self.bugs.get_mut(&enemy).ok_or("unknown bug")?;
    if generation!=self.generation||!confirmed||b.state!=State::Angry(player){return Err("unconfirmed anger transition".into())}
    b.state=carry.map_or(State::Searching,State::Returning);Ok(())
 }
 /// Death/unload cannot magically destroy a held item or keep a dangling enemy owner.
 /// If the bug was carrying something, require a grounded external drop observation.
 pub fn remove_bug(&mut self,enemy:EntityId,generation:u64,confirmed:bool,drop:Option<Position>)->R<()>{
    if generation!=self.generation||!confirmed||!self.bugs.contains_key(&enemy){return Err("unconfirmed removal".into())}
    let carry=self.held_item(enemy);
    if carry.is_some()&&!drop.is_some_and(finite)||carry.is_none()&&drop.is_some(){return Err("missing or unexpected physical death drop".into())}
    let mut changed=Vec::new();
    for a in self.items.values(){
       if a.claim!=Some(enemy)&&a.location!=Location::EnemyHeld(enemy){continue}
       let mut a=*a;a.bump()?;a.claim=None;
       a.location=match a.location{Location::EnemyHeld(id)if id==enemy=>Location::Loose{position:drop.ok_or("no death drop")?,in_ship_room:false},Location::Nest{owner,position}if owner==enemy=>Location::Loose{position,in_ship_room:false},x=>x};
       changed.push(a);
    }
    for a in changed{self.items.insert(a.id,a);}
    self.bugs.remove(&enemy);Ok(())
 }
}
