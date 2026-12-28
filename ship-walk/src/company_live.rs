//! Source-bounded Gordion bell/desk runtime. Never mints scrap, money, RNG, damage or sales.
use super::{check,source::json_file,CollisionFilter,Walk,TriggerPolicy,F,Path,Vec3};
use lre_original_gordion_return::desk_producer as d;
use lre_original_company_sale as sale;
use lre_original_mission_session::MissionSession;
use lre_original_gordion_return::desk_link::{DeskReceiptMailbox,SettledDeskEconomy};
use super::{apparatus_live,company_transfer::CounterFrame};
use std::{sync::Arc,path::PathBuf,num::NonZeroU64};
#[derive(Clone,Debug)]
pub struct CompanyDeskFrame{pub jeb_pose:Option<(u64,u16,[[[f32;12];4];2])>,pub jeb_grabs:u32,pub visit:u64,pub seq:u64,pub last_press_opened:bool,pub seconds:f32,pub clip:&'static str,pub state:&'static str,pub heard:f32,pub listener_received:bool,pub audio_position:[f32;3],pub stop:Option<String>}
struct Query<'a>{walk:&'a Walk, visit:NonZeroU64}
impl d::WorldQueries for Query<'_>{
fn scoped_to_company_visit(&self,v:NonZeroU64)->bool{v==self.visit && self.walk.indoor.is_none() && self.walk.outdoor.as_ref().is_some_and(|(w,_)|w.source_scene=="level7")}
fn first_stock_hover(&self,ray:d::PickRay)->d::Result<Option<d::PickHit<'_>>>{
let (out,_)=self.walk.outdoor.as_ref().ok_or(d::Error::WorldUnverified)?;let f=CollisionFilter{layer_mask:ray.mask,triggers:TriggerPolicy::Include,..Default::default()};
let a=out.raycast(ray.eye,ray.forward,ray.reach_m,f).map_err(|_|d::Error::WorldUnverified)?;
let b=self.walk.s.world.raycast(ray.eye,ray.forward,ray.reach_m,f).map_err(|_|d::Error::WorldUnverified)?;
let h=match (a,b){(Some(a),Some(b))=>if a.distance_m<b.distance_m{Some(a)}else{Some(b)},(a,b)=>a.or(b)};
Ok(h.map(|h|{let s=h.source;d::PickHit{collider_source_id:&s.collider_id,layer:s.layer,game_object_source_id:&s.game_object_id,
tag:if s.collider_id=="level7:2943"&&s.game_object_id=="level7:248"{"InteractTrigger"}else{""},distance_m:h.distance_m}}))
}
fn desk_noise_listener_received(&self,n:d::NoiseSphere,collider:&str,owner:&str)->d::Result<bool>{
let (out,_)=self.walk.outdoor.as_ref().ok_or(d::Error::WorldUnverified)?;let f=CollisionFilter{layer_mask:n.layer_mask,triggers:TriggerPolicy::Include,..Default::default()};
let a=out.overlaps_sphere(n.position,n.radius_m,f).map_err(|_|d::Error::WorldUnverified)?;
let b=self.walk.s.world.overlaps_sphere(n.position,n.radius_m,f).map_err(|_|d::Error::WorldUnverified)?;
if a.len()+b.len()>20{return Err(d::Error::WorldUnverified)} // actual RoundManager.tempColliderResults length
Ok(a.iter().chain(b.iter()).any(|x|x.collider_id==collider&&x.game_object_id==owner))
}}
pub(crate) struct CompanyLive{pub(super) jeb:super::jeb_ctrl::Runtime,root:PathBuf,source:Option<Arc<d::ProducerSource>>,pub(super) active:Option<(NonZeroU64,d::DeskProducer)>,serial:u64,seq:u64,last_open:bool,received:bool,pos:Vec3,pub(super) stop:Option<String>,
 counter_last:Option<Vec3>,pub(super) counter_frame:Option<CounterFrame>,pub(super) ranges:sale::placement_random::PlacementRandom,pub(super) transfer_cooldown:f32,stats:i32,last_paid:Option<(NonZeroU64,SettledDeskEconomy)>,last_sale:Option<serde_json::Value>}
pub(super) fn actor(v:NonZeroU64)->sale::Authority<'static>{sale::Authority{visit:v,original_level_pptr:sale::DESTINATION,original_desk_receiver_pptr:sale::DESK_RECEIVER,landed_and_active:true,is_server:true,local_client_is_host:true,connected_players:1}}
impl CompanyLive{
pub fn new(root:&Path)->Self{Self{jeb:Default::default(),root:root.to_owned(),source:None,active:None,serial:0,seq:0,last_open:false,received:false,pos:[0.;3],stop:None,counter_last:None,counter_frame:None,stats:0,last_paid:None,last_sale:None,transfer_cooldown:0.,
 ranges:sale::placement_random::PlacementRandom::init(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().subsec_nanos() as i32)}}
pub(super) fn set_model_ready(&mut self,ready:bool)->F<()>{self.jeb.enable(&self.root,ready)}
pub(crate) fn restore_campaign_ledger(&mut self,last_visit:u64,stats:i32){
    self.serial=last_visit;self.stats=stats;
}
pub fn reset(&mut self){self.jeb=Default::default();self.active=None;self.stop=None;self.transfer_cooldown=0.;self.counter_last=None;self.last_open=false;self.received=false}
pub(crate) fn paid_visit(&self)->Option<NonZeroU64>{self.last_paid.as_ref().map(|x|x.0)}
pub(crate) fn take_paid_for_return(&mut self,visit:NonZeroU64)->Option<SettledDeskEconomy>{if self.active.as_ref()?.0==visit&&self.paid_visit()==Some(visit){self.last_paid.take().map(|x|x.1)}else{None}}
pub fn sale_receipt(&self)->Option<&serde_json::Value>{self.last_sale.as_ref()}
pub fn advance(&mut self,walk:&mut Walk,dt:f32,session:&mut MissionSession,actors:&mut apparatus_live::Runtime)->F<()>{
let before=session.quota();let (credits,sold,quotas,rate)=(before.credits,before.sold,before.fulfilled_count,before.buying_rate);
self.transfer_cooldown=(self.transfer_cooldown-dt).max(0.);
if self.stop.is_some(){return Ok(())}
if self.active.is_none(){
let Some((w,_))=&walk.outdoor else{return Ok(())};check(w.source_scene=="level7"&&w.source("level7:2943").is_some()&&w.source("level7:2915").is_some(),"missing original Gordion bell/listener")?;
if self.source.is_none(){let a=self.root.join("assets");let g=json_file(&a.join("original-gameplay-serialized.json"))?;let st=json_file(&a.join("original-gordion-deposit.json"))?;let inspect=json_file(&a.join("original-gordion-desk-producer-source.json"))?;
check(st["bell"]["press_interaction"]["source_game_object_tag"]==20001 && inspect["NoiseReceiver"]["game_object_id"]=="level7:171","original bell or desk tag invalid")?;
self.counter_frame=Some(CounterFrame::from_original(&st)?);
self.source=Some(Arc::new(d::ProducerSource::from_extracted(&g,&st,&inspect).map_err(|e|format!("Gordion desk source: {e:?}"))?));}
if quotas!=0{self.stop=Some("later source company moods not observed".into());return Ok(())}
let visit=NonZeroU64::new(self.serial.checked_add(1).ok_or("Gordion visit overflow")?).ok_or("zero source visit")?;
let producer=self.source.as_ref().unwrap().clone().start(actor(visit),"sharedassets3.assets:34524",quotas).map_err(|e|format!("source first SetCompanyMood: {e:?}"))?;
self.serial=visit.get();self.active=Some((visit,producer));}
let (v,p)=self.active.as_mut().unwrap();if self.jeb.advance(walk,p,v.get(),dt)? {return Ok(())}let mut accounts=sale::Accounts{group_credits:credits,quota_fulfilled:sold,stats_scrap_value_collected:self.stats};
match p.update(actor(*v),dt,rate,&mut accounts){
Ok(None)=>{check(accounts.group_credits==credits&&accounts.quota_fulfilled==sold,"unexpected unbound desk economy")?},
Ok(Some(paid))=>{
    let e=paid.event_s;let before_stats=self.stats;let ids=paid.receipt.paid_roster_in_source_order().to_vec();
    let vnum=v.get();check(!ids.is_empty()&&ids.iter().all(|x|actors.counter_ids(vnum).contains(&x.get())),"native hook includes an actor not on this desk")?;
    let mut mailbox=DeskReceiptMailbox::new(*v);mailbox.store_after_pay(paid.receipt,before,before_stats).map_err(|err|err.why)?;
    p.acknowledge_local_desk_frame(&mut mailbox,actor(*v),true,accounts)?;let roster=mailbox.pending_native_despawn_roster().ok_or("source receipt has no despawn list")?.to_vec();
    check(roster==ids,"sink/receipt disagree")?;actors.remove_sold(vnum,&roster)?;
    let removed=roster.iter().copied().filter(|i|!actors.actor_exists(i.get())).collect::<Vec<_>>();mailbox.observe_absent_on_native_frame(vnum,&removed)?;
    let cleared=mailbox.take_settled_ledger().ok_or("desk not physically clear")?;session.synchronize_company_receipt(before,cleared.quota())?;self.stats=cleared.stats_scrap_value_collected();self.last_paid=Some((*v,cleared));
    self.last_sale=Some(serde_json::json!({"visit":vnum,"physicalActorIds":removed.iter().map(|v|v.get()).collect::<Vec<_>>(),"eventSeconds":e,"sourceAnimator":sale::DESK_ANIMATOR,"sourceClip":sale::HOOK_CLIP,
      "before":{"credits":credits,"sold":sold},"after":{"credits":session.quota().credits,"sold":session.quota().sold},"buyingRate":rate,"physicallyAbsent":true}));
 },
Err(d::Error::UnsupportedIdleOrJudgement) if self.jeb.ready=>{self.jeb.idle(p,&mut self.ranges)?;p.native_advance_attack(dt);},
Err(d::Error::UnsupportedIdleOrJudgement)=>self.stop=Some("empty-desk idle judgement not bound".into()),
Err(e)=>return Err(format!("Gordion desk clock {e:?}").into())}
if let Some(frame)=self.counter_frame{let origin=frame.counter_origin(p.cursor().source_counter_local_position);
  if self.counter_last!=Some(origin){let (level,_)=walk.outdoor.as_mut().ok_or("missing Company level for counter motion")?;level.company_counter_at(origin)?;self.counter_last=Some(origin)}
  actors.follow_counter(v.get(),|local|frame.world(origin,local));}
Ok(())
}
pub fn press(&mut self,walk:&Walk,eye:Vec3,forward:Vec3,eligible:bool,two_handed:bool,closures:bool)->F<bool>{
let Some((v,d))=self.active.as_mut() else{return Ok(false)};if self.stop.is_some(){return Ok(false)}
let query=Query{walk,visit:*v};
let b=match d.press_bell_for_native(actor(*v),&query,d::BellPress{eye,forward,original_player_action_eligible:eligible,two_handed,hangar_doors_closed:closures},self.jeb.ready){
Ok(b)=>b,Err(d::Error::WrongFirstHit|d::Error::TriggerCoolingDown|d::Error::ActorNotEligible|d::Error::UnsupportedPostWakeBell)=>return Ok(false),Err(e)=>return Err(format!("bell world callback {e:?}").into())};
check(b.animator_trigger==("level7:3154","press")&&b.source_sound==("level7:3124","sharedassets7.assets:94"),"incorrect bell source callback")?;
self.jeb.bell(d,&b,&mut self.ranges)?;self.seq+=1;self.last_open=b.opened_source_door;self.received=b.listener_received;self.pos=b.noise.position;
Ok(true)}
pub fn frame(&self)->Option<CompanyDeskFrame>{let (v,d)=self.active.as_ref()?;let c=d.cursor();
Some(CompanyDeskFrame{jeb_pose:self.jeb.pose(),jeb_grabs:self.jeb.hits,visit:v.get(),seq:self.seq,last_press_opened:self.last_open,seconds:c.clip_s,clip:c.clip,state:match c.phase{d::Phase::Closed=>"Closed",d::Phase::Opening=>"Opening",d::Phase::Open=>"Open",d::Phase::Hook=>"Hook",d::Phase::Paid=>"Paid"},heard:d.wake_noise_total(),listener_received:self.received,audio_position:self.pos,stop:self.stop.clone()})}
}