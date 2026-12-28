//! Stock PingScan state, real source ScanNode world positions and occlusion.
//! User enhancement: 80m real scrap and known/ship scrap may remain visible.
use glam::Vec3;
use lre_original_ship_walk::{ApparatusPose,LiveShip};
use serde_json::{json,Value};
use std::{collections::BTreeMap,path::Path};
type R<T>=Result<T,String>;
#[derive(Clone,Debug,PartialEq,Eq)]
pub struct Marker {pub key:String,pub x:u16,pub y:u16,pub age:u8,pub kind:u8,pub header:String,pub sub:String}
#[derive(Clone,Debug,Default,PartialEq,Eq)]
pub struct ScanUi {pub markers:Vec<Marker>,pub summary:Option<Summary>}
#[derive(Clone,Debug,PartialEq,Eq)]
pub struct Summary{pub active_ping:bool,pub in_ship_room:bool,pub scanned:i32,pub ship:i32,pub carried:i32,pub quota:Option<(i32,i32,i32)>}

#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub struct Carried { pub amount: i32, pub delta: i32, pub age: u8 }

#[derive(Default)]
pub struct LootPulse {
    slots: [Option<u64>; 5],
    from: i32,
    target: i32,
    frame: Carried,
}
impl LootPulse {
    pub fn view(&self) -> Carried { self.frame }
    pub fn step(&mut self, live: &LiveShip) {
        let next = live.flashlight_slots();
        if next != self.slots {
            self.slots = next;
            let total = live.apparatus_scrap_inventory().iter().filter(|a| a.held_by_local)
                .fold(0_i32, |v, a| v.saturating_add(a.scrap_value.max(0)));
            self.changed(total);
        }
        self.advance();
    }
    fn changed(&mut self, total: i32) {
        if self.target == total { return; }
        self.from = self.frame.amount;
        self.frame.delta = total - self.target;
        self.frame.age = 0;
        self.target = total;
    }
    fn advance(&mut self) {
        if self.frame.delta == 0 { return; }
        self.frame.age += 1;
        let t = f64::from(self.frame.age.min(24)) / 24.;
        let step = (f64::from(self.target - self.from) * t*t*(3. - 2.*t)).round();
        self.frame.amount = self.from + step as i32;
        if self.frame.age >= 72 { self.frame = Carried {amount: self.target, ..Default::default()}; }
    }
}
#[test]
fn carried_change_reverses_without_resetting_amount_or_replaying_delta() {
    let mut pulse = LootPulse::default();
    pulse.changed(80);
    for _ in 0..12 { pulse.advance(); }
    assert_eq!(pulse.view(), Carried {amount:40, delta:80, age:12});
    pulse.changed(80);
    assert_eq!(pulse.view().age, 12);
    pulse.changed(0);
    assert_eq!(pulse.view(), Carried {amount:40, delta:-80, age:0});
    for _ in 0..72 { pulse.advance(); }
    assert_eq!(pulse.view(), Carried::default());
}
#[derive(Clone,Debug)]struct Node{
 id:String,actor:Option<u64>,p:Vec3,radius:f32,min:f32,max:f32,los:bool,kind:u8,header:String,sub:String,value:i32
}
#[derive(Clone)]struct Assigned{n:Node,tick:u64}
pub struct Scanner{
 base:Vec<Node>,apparatus:Node,tick:u64,timer:i32,next:u64,assigned:BTreeMap<String,Assigned>,
 pub accepted:u64,pub denied:u64,pub lost_los:u64,pub assigned_real:u64,pub bypassed_known:u64,
 pub last_visible:usize,pub last_occluded:Vec<String>,
}
fn read(root:&Path,p:&str)->R<Value>{serde_json::from_slice(&std::fs::read(root.join(p)).map_err(|e|e.to_string())?).map_err(|e|e.to_string())}
fn f(v:&Value)->R<f32>{v.as_f64().map(|v|v as f32).filter(|r|r.is_finite()).ok_or("nonfinite source ScanNode field".into())}
fn txt(v:&Value)->R<String>{v.as_str().filter(|s|s.len()<=512).map(ToOwned::to_owned).ok_or("missing original scan label".into())}
fn fields(id:String,d:&Value,p:Vec3,radius:f32)->R<Node>{
 let min=f(&d["minRange"])?;let max=f(&d["maxRange"])?;
 let kind=d["nodeType"].as_u64().filter(|n|*n<=2).ok_or("scan node kind")? as u8;
 if min<0.||max<=min||max>500.||!p.is_finite()||radius<=0.||radius>80.{return Err("invalid original ScanNode bounds".into())}
 Ok(Node{id,actor:None,p,radius,min,max,los:d["requiresLineOfSight"]==1,kind,header:txt(&d["headerText"])?,sub:txt(&d["subText"])?,value:0})
}
impl Scanner {
 pub fn load(root:&Path)->R<Self>{
  let t=read(root,"assets/original-ship-monitors.json")?;let data=&t["scan_hud_source"];
  if f(&data["candidate_spherecast_radius_m"])?!=20. || f(&data["candidate_start_ahead_camera_m"])?!=20. || f(&data["candidate_range_m"])?!=80. || data["candidate_layer_mask"]!=4194304 || data["linecast_mask"]!=134217984 {
   return Err(format!("unexpected source scanner bounds {}",data))
  }
  let mut base=Vec::new();
  for n in data["scene_source_scan_nodes"].as_array().ok_or("missing source ship nodes")? {
   let owner=&n["owner"];if owner["layer"]!=22||owner["hierarchy_active"]!=true{continue}
   let m=&owner["worldMatrixUnityRowMajor"];let p=Vec3::new(f(&m[0][3])?,f(&m[1][3])?,f(&m[2][3])?);
   let mut radius=0f32;
   for sh in n["source_shapes"].as_array().ok_or("missing source scanner shape")? {
    if sh["source_type"]!="BoxCollider"||sh["fields"]["m_Enabled"]!=true{continue}
    let size=&sh["fields"]["m_Size"];let center=&sh["fields"]["m_Center"];
    let mut ext=Vec3::ZERO;
    for (i,key) in ["x","y","z"].into_iter().enumerate() {
     let axis=Vec3::new(f(&m[0][i])?,f(&m[1][i])?,f(&m[2][i])?);
     ext+=axis.abs()*(f(&size[key])?.abs()*0.5+f(&center[key])?.abs());
    }
    radius=radius.max(ext.length());
   }
   if radius>0. {base.push(fields(txt(&n["source_scannode_id"])?,&n["native_fields"],p,radius)?);}
  }
  if base.is_empty(){return Err("no genuine ship scanner nodes".into())}
  let app=read(root,"assets/original-scan-hud/apparatus-node.json")?;
  if app["source"]!="sharedassets1.assets:18776"||app["shape"]!="sharedassets1.assets:15780"||app["offset"]!=json!([0.0,0.0,0.0]){return Err("unexpected source Apparatus scan binding".into())}
  let apparatus=fields("sharedassets1.assets:18776".into(),&app["fields"],Vec3::ZERO,f(&app["radius"])?)?;
  Ok(Self{base,apparatus,tick:0,timer:-80,next:0,assigned:BTreeMap::new(),accepted:0,denied:0,lost_los:0,assigned_real:0,bypassed_known:0,last_visible:0,last_occluded:vec![]})
 }
 pub fn press(&mut self,live:&LiveShip)->bool{
  if live.scanner_allowed()&&self.timer<=-60 {self.timer=18;self.next=self.tick;self.accepted+=1;true}else{self.denied+=1;false}
 }
 fn nodes(&self,live:&LiveShip)->Vec<Node>{
  let mut out=Vec::with_capacity(self.base.len()+13);
  if !live.is_inside_factory(){for src in &self.base{let mut n=src.clone();n.p=Vec3::from_array(live.scan_ship_node_world(n.p.to_array()));out.push(n)}}
  let inv=live.apparatus_scrap_inventory();
  for a in live.apparatus_presentations(){
   if let ApparatusPose::World{position,..}=a.pose {
    let Some(real)=inv.iter().find(|r|r.instance_id==a.instance_id)else{continue};
    if real.scrap_value!=a.scrap_value||a.scrap_value<0{continue}
    let mut n=self.apparatus.clone(); n.id=format!("apparatus:{}",a.instance_id);
    n.actor=Some(a.instance_id); n.p=Vec3::from_array(position);n.value=a.scrap_value;
    n.max=80.;n.los=!(real.scanner_known||real.was_touched||real.in_ship);
    n.sub=format!("Value: ${}",a.scrap_value);out.push(n);
   }
  }
  out
 }
 fn viewport(p:Vec3,live:&LiveShip,fov:f32,aspect:f32)->Option<(u16,u16)>{
  let v=live.view();let eye=Vec3::from_array(v.eye);let z=(Vec3::from_array(v.look)-eye).try_normalize()?;
  let right=Vec3::Y.cross(z).try_normalize()?;
  let up=z.cross(right);let d=p-eye;let depth=d.dot(z);if depth<=0.05||!fov.is_finite()||aspect<=0.{return None}
  let h=(fov.to_radians()*0.5).tan()*depth;
  let x=0.5+d.dot(right)/(2.*h*aspect);let y=0.5-d.dot(up)/(2.*h);
  (x.is_finite()&&y.is_finite()&&(0.0..=1.0).contains(&x)&&(0.0..=1.0).contains(&y)).then(||((x*10000.).round() as u16,(y*10000.).round() as u16))
 }
 pub fn step(&mut self,live:&mut LiveShip,fov:f32,aspect:f32)->R<()>{
  self.tick+=1;
  if self.timer>-90{self.timer-=1;}
  if !live.scanner_allowed() || self.timer<=-60 {self.assigned.clear();return Ok(())}
  // With no admitted marker and no active ping, avoid needless world raycasts.
  if self.timer<0&&self.assigned.is_empty(){return Ok(())}
  if self.tick<self.next{return Ok(())}
  self.next=self.tick+15;
  let v=live.view();let eye=Vec3::from_array(v.eye);
  let z=(Vec3::from_array(v.look)-eye).normalize_or_zero();
  let root=Vec3::from_array(live.player_body_pose().0);
  let start=eye+z*20.;
  let candidates=self.nodes(live);
  let mut matched=BTreeMap::new();
  self.last_occluded.clear();
  for n in candidates {
   let distance=n.p.distance(root);
   if !(distance>n.min&&distance<n.max){continue}
   let along=(n.p-start).dot(z).clamp(0.,80.);
   if n.actor.is_none() && n.p.distance(start+z*along)>20.+n.radius{continue}
   // Source assignment visibility is view/physical occlusion, never an invented id.
   if Self::viewport(n.p,live,fov,aspect).is_none(){continue}
   if n.los&&!live.scan_line_clear(n.p.to_array()).map_err(|e|e.to_string())?{
    self.last_occluded.push(n.id.clone());self.lost_los+=1;continue
   }
   if n.actor.is_some()&&!n.los{self.bypassed_known+=1}
   matched.insert(n.id.clone(),n);
  }
  self.last_visible=matched.len();
  self.assigned.retain(|id,a|if let Some(n)=matched.remove(id){a.n=n;true}else{false});
  if self.timer>=0{
   // Deterministic first-hit order and bounded 13 elements; no duplicate actor.
   let mut next:Vec<_>=matched.into_values().collect();
   next.sort_by(|a,b|a.p.distance_squared(eye).total_cmp(&b.p.distance_squared(eye)).then(a.id.cmp(&b.id)));
   for n in next.into_iter().take(13usize.saturating_sub(self.assigned.len())) {
    if let Some(id)=n.actor{live.mark_apparatus_scanned(id);}
    self.assigned_real+=1;self.assigned.insert(n.id.clone(),Assigned{n,tick:self.tick});
   }
  }
  Ok(())
 }
 pub fn ui(&self,live:&LiveShip,fov:f32,aspect:f32)->ScanUi{
  let active_ping=self.accepted>0 && self.timer>-60 && live.scanner_allowed();
  let in_ship_room=live.scan_inside_ship_room();
  if !active_ping && !in_ship_room && live.apparatus_slot().is_none(){return ScanUi::default()}
  let inv=live.apparatus_scrap_inventory();
  let mut summary=Summary{active_ping,in_ship_room,scanned:0,ship:0,carried:0,quota:live.scan_quota()};
  let mut markers=Vec::new();
  for a in &inv{
   let value=a.scrap_value.max(0);if a.in_ship{summary.ship=summary.ship.saturating_add(value);}
   if a.held_by_local{summary.carried=summary.carried.saturating_add(value);}
  }
  if active_ping&&!self.assigned.is_empty(){
   let now=self.nodes(live);for (id,a) in &self.assigned{
    let Some(n)=now.iter().find(|n|&n.id==id)else{continue};
    let Some((x,y))=Self::viewport(n.p,live,fov,aspect)else{continue};
    // Continuous transform tracking; LoS is re-evaluated at original 0.25-second scanner cadence.
    if n.actor.is_some(){summary.scanned=summary.scanned.saturating_add(n.value);}
    markers.push(Marker{key:id.clone(),x,y,age:(self.tick-a.tick).min(48) as u8,kind:n.kind,header:n.header.clone(),sub:n.sub.clone()});
   }
  }
  // Show actual carried value independently; scanned total and ship/quota on a recent scan.
  let show=active_ping||in_ship_room||summary.carried>0;
  ScanUi{markers,summary:show.then_some(summary)}
 }
 pub fn receipt(&self)->Value{json!({"source":"HUDManager level3:6963","accepted":self.accepted,"denied":self.denied,"source_nodes":self.base.len(),
 "visible_candidates":self.last_visible,"occluded":self.last_occluded,"ray_blocked":self.lost_los,"known_or_ship_bypass":self.bypassed_known,
 "assigned":self.assigned.keys().collect::<Vec<_>>(),"assigned_real":self.assigned_real,"source_los_mask":134217984,"source_buffer":25,"source_ui_slots":13,"scrap_enhanced_range_m":80})}
 pub fn ship_nodes_for_qa(&self)->Vec<(String,[f32;3])>{self.base.iter().map(|n|(n.id.clone(),n.p.to_array())).collect()}
}

#[test]
fn idle_ship_scan_lifetime_uses_real_native_state() -> R<()> {
 let root=Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
 let mut live=LiveShip::load_mission(&root).map_err(|e|e.to_string())?;
 let mut scan=Scanner::load(&root)?;
 let idle=scan.ui(&live,66.,16./9.);
 let info=idle.summary.expect("fresh local player's stock spawn is inside ship");
 assert!(info.in_ship_room&&!info.active_ping&&idle.markers.is_empty());
 assert_eq!((info.ship,info.carried),(0,0));
 assert!(scan.press(&live));assert!(!scan.press(&live));
 scan.step(&mut live,66.,16./9.)?;
 assert!(scan.ui(&live,66.,16./9.).summary.unwrap().active_ping);
 for _ in 0..78 {scan.step(&mut live,66.,16./9.)?;}
 let after=scan.ui(&live,66.,16./9.);
 assert!(after.markers.is_empty());
 let info=after.summary.unwrap();assert!(info.in_ship_room&&!info.active_ping);
 Ok(())
}
