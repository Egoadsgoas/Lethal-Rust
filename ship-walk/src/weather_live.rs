//! Authoritative local weather state. Source parameters are checked in from typed local v81
//! observations; events carry actual actor identities and query-confirmed positions. This module
//! does not create particles, meshes, sound or collectible meteorites. Never enable live damage
//! until the matching presentation and owner authorities have admitted this frame.
use serde_json::Value;
pub type V3=[f32;3];
type R<T>=Result<T,String>;
pub const STORM:u8=2;
const OBSTRUCTION:u32=1107298561;
const BLAST_MASK:u32=1073742080;
fn vadd(a:V3,b:V3)->V3{std::array::from_fn(|i|a[i]+b[i])}
fn vsub(a:V3,b:V3)->V3{std::array::from_fn(|i|a[i]-b[i])}
fn mul(a:V3,k:f32)->V3{a.map(|x|x*k)}
fn len(a:V3)->f32{a.iter().map(|x|x*x).sum::<f32>().sqrt()}
fn dist(a:V3,b:V3)->f32{len(vsub(a,b))}
fn finite(a:V3)->bool{a.into_iter().all(f32::is_finite)}
fn num(j:&Value)->R<f32>{j.as_f64().filter(|x|x.is_finite()).map(|x|x as f32).filter(|x|x.is_finite()).ok_or("invalid typed native parameter".into())}
fn point(j:&Value)->R<V3>{let a=j.as_array().filter(|x|x.len()==3).ok_or("missing source point")?;Ok([num(&a[0])?,num(&a[1])?,num(&a[2])?])}
#[derive(Clone,Debug)]
pub struct DayRandom{table:[i32;56],i:usize,j:usize}
impl DayRandom{
 pub fn new(seed:i32)->Self{
  let mut a=[0;56];let mut x=161803398i32-seed.checked_abs().unwrap_or(i32::MAX);a[55]=x;let mut y=1;let mut k=0;
  for _ in 1..55{k=(k+21)%55;a[k]=y;y=x.wrapping_sub(y);if y<0{y=y.wrapping_add(i32::MAX)}x=a[k];}
  for _ in 0..4{for i in 1..56{a[i]=a[i].wrapping_sub(a[1+(i+30)%55]);if a[i]<0{a[i]=a[i].wrapping_add(i32::MAX)}}}
  Self{table:a,i:0,j:21}
 }
 fn unit(&mut self)->f64{
  self.i=self.i%55+1;self.j=self.j%55+1;let mut n=self.table[self.i].wrapping_sub(self.table[self.j]);if n==i32::MAX{n-=1}if n<0{n=n.wrapping_add(i32::MAX)}self.table[self.i]=n;n as f64*(1./i32::MAX as f64)
 }
 pub fn range(&mut self,a:i32,b:i32)->i32{a+((b-a) as f64*self.unit()) as i32}
}
#[derive(Clone,Debug)]struct Key{time:f32,v:f32,ins:f32,outs:f32,iw:f32,ow:f32,weighted:u8}
#[derive(Clone,Debug)]struct Curve(Vec<Key>);
impl Curve{
 fn parse(j:&Value)->R<Self>{
  let mut out:Vec<Key>=vec![];for k in j["m_Curve"].as_array().ok_or("native curve absent")?{let time=num(&k["time"])?;let v=num(&k["value"])?;let ins=num(&k["inSlope"])?;let outs=num(&k["outSlope"])?;let iw=num(&k["inWeight"])?;let ow=num(&k["outWeight"])?;let weighted=k["weightedMode"].as_u64().filter(|x|*x<4).ok_or("invalid native tangent mode")? as u8;if !(0. ..=1.).contains(&iw)||!(0. ..=1.).contains(&ow)||out.last().is_some_and(|p|p.time>=time){return Err("invalid source tangent/clock".into())}out.push(Key{time,v,ins,outs,iw,ow,weighted});}
  if out.len()<2{return Err("missing native curve segments".into())}Ok(Self(out))
 }
 /// Weighted Bezier reconstruction of serialized keys; not a claim of native Animator ULP parity.
 fn sample(&self,t:f32)->f32{
  let knots=&self.0;if t<=knots[0].time{return knots[0].v;}if t>=knots.last().unwrap().time{return knots.last().unwrap().v;}
  let [a,b]=knots.windows(2).find(|p|t<=p[1].time).unwrap() else{unreachable!()};
  let dt=b.time-a.time;let x=((t-a.time)/dt).clamp(0.,1.);let wa=if a.weighted&2!=0{a.ow}else{1./3.};let wb=if b.weighted&1!=0{b.iw}else{1./3.};
  let bez=|u:f32,p0:f32,p1:f32,p2:f32,p3:f32|{let v=1.-u;v*v*v*p0+3.*v*v*u*p1+3.*v*u*u*p2+u*u*u*p3};
  let (mut lo,mut hi)=(0.,1.);for _ in 0..28{let u=(lo+hi)*0.5;if bez(u,0.,wa,1.-wb,1.)<x{lo=u}else{hi=u}}
  bez((lo+hi)*0.5,a.v,a.v+dt*wa*a.outs,b.v-dt*wb*b.ins,b.v)
 }
}
#[derive(Clone,Debug)]pub struct ChosenMoon{pub source:String,pub kind:i8,pub intensity:Option<f32>}
#[derive(Clone,Debug)]pub struct Source{doc:Value,nodes:Value,pick_curve:Curve,count_curve:Curve,size_curve:Curve,land_curve:Curve}
impl Source{
 pub fn load(root:&std::path::Path)->R<Self>{
  let doc:Value=serde_json::from_slice(&crate::prepared_input::read_prepared(root,std::path::Path::new("ship-walk/weather-data/stock-weather-v81.json"),8*1024*1024)?).map_err(|e|e.to_string())?;
  let nodes:Value=serde_json::from_slice(&crate::prepared_input::read_prepared(root,std::path::Path::new("ship-walk/weather-data/outdoor-nodes-v81.json"),8*1024*1024)?).map_err(|e|e.to_string())?;
  if doc["schema"]!=1||doc["TimeOfDay"]!="level3:7069"||doc["StartOfRound"]!="level3:6899"||doc["StormyWeather"]!="level3:7015"||doc["MeteorShowers"]!="level3:7503"||doc["overrideMeteorChance"]!=-1||doc["methodParameters"]["meteor"]["chancePer1000"]!=7||doc["masks"]["lightningObstruction"]!=OBSTRUCTION||doc["masks"]["blastOcclusion"]!=BLAST_MASK||doc["items"].as_object().map(|x|x.len())!=Some(93)||nodes["schema"]!=1{return Err("unbound original weather configuration".into())}
  let met=&doc["meteorSettings"];if num(&met["baseMeteorSize"])?!=110.||num(&met["baseWarningTime"])?!=0.06||num(&met["heightInSky"])?!=2700.||num(&met["landingSpeed"])?!=0.6||num(&met["skyAngularTilt"])?!=0.5{return Err("unbound native meteor parameters".into())}
  let pick_curve=Curve::parse(&doc["moonSelection"]["curve"])?;let count_curve=Curve::parse(&met["numberOfMeteorsCurve"])?;let size_curve=Curve::parse(&met["meteorSizeVarianceCurve"])?;let land_curve=Curve::parse(&met["landingTimeCurve"])?;
  Ok(Self{doc,nodes,pick_curve,count_curve,size_curve,land_curve})
 }
 pub fn conductive(&self,id:&str)->Option<bool>{self.doc["items"][id]["conductive"].as_bool()}
 pub fn planet_weathers(&self,seed:i32,days_to_deadline:i32,participants:usize,survival_streak:i32)->R<Vec<ChosenMoon>>{
  let order=self.doc["moonSelection"]["order"].as_array().ok_or("no stock level order")?;
  let mut candidates=(0..order.len()).collect::<Vec<_>>();let mut result=Vec::new();
  for id in order{let s=id.as_str().ok_or("invalid level PPtr")?;let m=&self.doc["moons"][s];
   let kind=if m["overrideKind"]==1{m["override"].as_i64().ok_or("invalid source override")? as i8}else{-1};
   result.push(ChosenMoon{source:s.into(),kind,intensity:None});
  }
  let mut rand=DayRandom::new(seed.wrapping_add(35));let mult=if participants>1&&survival_streak>2&&survival_streak%3==0{rand.range(15,25) as f32*0.1}else{1.};
  let chance=(self.pick_curve.sample(rand.unit() as f32)*mult).clamp(0.,1.);let n=((chance*(order.len() as f32-3.)) as usize).min(order.len());
  for _ in 0..n{if candidates.is_empty(){break}let j=rand.range(0,candidates.len() as i32) as usize;let i=candidates[j];let s=&result[i].source;
   if self.doc["moonSelection"]["levelInfo"][s]["id"]==0&&days_to_deadline==3{continue}
   if let Some(rows)=self.doc["moons"][s]["randomWeathers"].as_array().filter(|v|!v.is_empty()){
    let r=&rows[rand.range(0,rows.len() as i32) as usize];result[i].kind=r["weatherType"].as_i64().ok_or("invalid source weather type")? as i8;
    result[i].intensity=Some(num(&r["weatherVariable"])?);
   }
   candidates.remove(j);
  }
  Ok(result)
 }
 pub fn meteor_start(&self,seed:i32)->Option<f32>{
  let mut r=DayRandom::new(seed.wrapping_add(28));if r.range(0,1000)<7{Some(r.range(5,80) as f32/100.)}else{None}
 }
 pub fn nodes(&self,scene:&str)->R<Vec<V3>>{
  let a=self.nodes["scenes"][scene]["nodes"].as_array().filter(|x|!x.is_empty()).ok_or("no authored active outside nodes")?;
  a.iter().map(|x|point(&x["p"])).collect()
 }
 pub fn entrance(&self,scene:&str)->R<V3>{let a=self.nodes["scenes"][scene]["main_entrances"].as_array().filter(|x|x.len()==1).ok_or("no unique outside entrance")?;point(&a[0]["p"])}
}
#[derive(Clone,Copy,Debug,Eq,PartialEq)]pub enum Zone{Outdoor,Ship,Factory,Hidden}
#[derive(Clone,Copy,Debug)]pub struct ConductiveActor<'a>{pub id:u64,pub item:&'a str,pub position:V3,pub zone:Zone,pub held:bool}
#[derive(Clone,Copy,Debug)]pub struct Player{pub root:V3,pub center:V3,pub radius:f32,pub height:f32,pub alive:bool,pub zone:Zone}
#[derive(Clone,Copy,Debug)]pub struct GroundHit{pub world:V3}
pub trait World{
 /// Nearest physical first non-trigger hit. Native callers must use live collider geometry.
 fn cast(&self,from:V3,to:V3,mask:u32)->R<Option<GroundHit>>;
 /// Existing authoritative navigation query, or None so stock fallback is the actual tagged node.
 /// A native caller without a navmesh must return None rather than fake a projected location.
 fn nav_point(&self,_candidate:V3,_max_distance:f32,_mask:i32)->R<Option<V3>>{Ok(None)}
}
#[derive(Clone,Copy,Debug,PartialEq)]pub enum Hazard{Lightning,Meteor}
#[derive(Clone,Copy,Debug,PartialEq)]pub struct Impact{pub id:u64,pub hazard:Hazard,pub at:V3,pub kill_radius:f32,pub damage_radius:f32,pub nonlethal:i32}
#[derive(Clone,Debug,PartialEq)]pub enum Event{
 Charge{actor:u64,seconds_left:f32,particle_offset_s:f32},ClearCharge{actor:u64},
 Bolt{origin:V3,dest:V3,target:Option<u64>},MeteorStart{count:usize},MeteorApproaching{id:u64,position:V3,size:f32},
 Impact(Impact)
}
#[derive(Clone,Copy,Debug,PartialEq)]pub enum BlastContact{None,Damage(i32),Death}
pub fn blast_contact(w:&impl World,i:Impact,p:Player)->R<BlastContact>{
 if !p.alive||p.zone==Zone::Factory||!finite(p.root)||!finite(p.center)||!finite(i.at)||!(p.radius>0.&&p.height>=2.*p.radius){return Ok(BlastContact::None)}
 let half=p.height*0.5-p.radius;let nearest=[p.center[0],i.at[1].clamp(p.center[1]-half,p.center[1]+half),p.center[2]];
 if dist(nearest,i.at)>p.radius+i.damage_radius{return Ok(BlastContact::None)}
 let d=dist(i.at,p.root);if d>=i.damage_radius{return Ok(BlastContact::None)}
 if d>4. && w.cast(i.at,vadd(p.root,[0.,0.3,0.]),BLAST_MASK)?.is_some(){return Ok(BlastContact::None)}
 Ok(if d<i.kill_radius{BlastContact::Death}else{BlastContact::Damage(i.nonlethal)})
}
fn actual_bolt(w:&impl World,p:V3,r:&mut DayRandom)->R<Option<(V3,V3)>>{
 if !finite(p){return Err("nonfinite target actor world position".into())}
 let mut sky=p;for i in 0..7{
  sky=vadd(p,if i==6{[0.,80.,0.]}else{[r.range(-32,32) as f32,80.,r.range(-32,32) as f32]});
  if w.cast(sky,vadd(p,[0.,0.5,0.]),OBSTRUCTION)?.is_none(){return Ok(Some((sky,p)))}
 }
 let d=mul(vsub(p,sky),100./dist(p,sky));let hit=w.cast(sky,vadd(sky,d),OBSTRUCTION)?;
 Ok(hit.map(|h|(sky,h.world)))
}
fn nav_pos(w:&impl World,node:V3,r:&mut DayRandom,mask:i32)->R<V3>{
 let x=(r.unit() as f32-0.5)*15.;let _y=(r.unit() as f32-0.5)*15.;let z=(r.unit() as f32-0.5)*15.;
 let q=vadd(node,[x,0.,z]);Ok(w.nav_point(q,dist(q,node)+2.,mask)?.filter(|x|finite(*x)).unwrap_or(node))
}
#[derive(Clone,Debug)]struct Target{id:u64,remaining:f32,warned:bool}
#[derive(Clone,Debug)]pub struct Storm{
 elapsed:f32,scan:f32,target:Option<Target>,pick:DayRandom,bolt:DayRandom,scenic:DayRandom,next_global:f32,previous_global:f32,last:Option<V3>,intensity:f32,next_event:u64
}
impl Storm{
 pub fn begin(seed:i32,global:f32,intensity:f32)->R<Self>{
  if !global.is_finite()||!intensity.is_finite(){return Err("unverified local weather clock".into())}
  let mut s=Self{elapsed:0.,scan:0.,target:None,pick:DayRandom::new(seed.wrapping_add(0x23576)),bolt:DayRandom::new(seed),scenic:DayRandom::new(seed),next_global:global+7.,previous_global:global+7.,last:None,intensity:intensity.clamp(1.,100.),next_event:0};s.schedule();Ok(s)
 }
 fn schedule(&mut self){self.previous_global=self.next_global;self.next_global+=(self.scenic.range(-5,110) as f32*0.25).clamp(0.6,110.)/self.intensity}
 fn strike(&mut self,w:&impl World,p:V3,target:Option<u64>,scenic:bool,out:&mut Vec<Event>)->R<()>{
  let mut r=DayRandom::new(0);
  let rand=if scenic{r=DayRandom::new(self.scenic.range(0,10000));&mut r}else{&mut self.bolt};
  if let Some((origin,dest))=actual_bolt(w,p,rand)?{self.next_event+=1;out.push(Event::Bolt{origin,dest,target});out.push(Event::Impact(Impact{id:self.next_event,hazard:Hazard::Lightning,at:vadd(dest,[0.,0.25,0.]),kill_radius:2.4,damage_radius:5.,nonlethal:50}));}Ok(())
 }
 pub fn tick(&mut self,source:&Source,dt:f32,global:f32,w:&impl World,nodes:&[V3],actors:&[ConductiveActor<'_>],player:Player,ready:bool)->R<Vec<Event>>{
  if !dt.is_finite()||!(0. ..=0.25).contains(&dt)||!global.is_finite(){return Err("bad storm tick".into())}let mut out=vec![];
  if !ready{if let Some(t)=self.target.take(){out.push(Event::ClearCharge{actor:t.id})}return Ok(out)}
  self.elapsed+=dt;
  if global>self.next_global&&!nodes.is_empty(){let near=self.scenic.range(0,100)<60&&(self.next_global-self.previous_global)*self.intensity<3.;
   let p=if let Some(last)=self.last.filter(|_|near){last}else{let index=self.scenic.range(0,nodes.len() as i32) as usize;nav_pos(w,nodes[index],&mut self.scenic,-1)?};self.last=Some(p);self.strike(w,p,None,true,&mut out)?;self.schedule();
  }
  if self.elapsed<15.{return Ok(out)}
  let usable=|a:&ConductiveActor<'_>|a.id!=0&&a.zone==Zone::Outdoor&&finite(a.position)&&a.position[0]!=3000.&&source.conductive(a.item)==Some(true);
  if let Some(mut t)=self.target.take(){
   if let Some(a)=actors.iter().find(|a|a.id==t.id&&usable(a)){
    t.remaining-=dt;
    if t.remaining<=0.{self.strike(w,a.position,Some(a.id),false,&mut out)?;out.push(Event::ClearCharge{actor:a.id});self.scan=5.;}
    else{if t.remaining<10.&&!t.warned{t.warned=true;out.push(Event::Charge{actor:a.id,seconds_left:t.remaining,particle_offset_s:(t.remaining-10.).abs()});}self.target=Some(t)}
   }else{out.push(Event::ClearCharge{actor:t.id});self.scan=5.}
   return Ok(out)
  }
  if self.scan<=4.{self.scan+=dt;return Ok(out)}
  self.scan=0.;let mut timer=(1.+27.*self.pick.unit() as f32).clamp(0.,20.);let mut nearest=1000.;let mut chosen=None;
  // Actual live actor snapshots arrive in stable instance order. A fresh local deterministic
  // stream replaces an unavailable Unity historical global-RNG state.
  let mut sorted=actors.iter().filter(|a|usable(a)).collect::<Vec<_>>();sorted.sort_by_key(|a|a.id);
  if !player.alive{return Ok(out)}
  for a in sorted{let d=dist(a.position,player.root);if d<nearest{nearest=d;chosen=Some(a)}if self.pick.range(0,100)<20{break}}
  if let Some(a)=chosen{if a.held{timer=(timer+dt).clamp(4.,20.)}self.target=Some(Target{id:a.id,remaining:timer,warned:false});}
  Ok(out)
 }
 pub fn target(&self)->Option<(u64,f32,bool)>{self.target.as_ref().map(|t|(t.id,t.remaining,t.warned))}
}
#[derive(Clone,Copy,Debug)]struct Meteor{id:u64,at:V3,sky:V3,size:f32,landing:f32,phase:u8,t:f32,p:V3,start:V3}
#[derive(Clone,Debug)]pub struct MeteorShower{state:Option<f32>,seed:i32,meteors:Vec<Meteor>,announced:bool}
impl MeteorShower{
 pub fn day(source:&Source,seed:i32)->Self{Self{state:source.meteor_start(seed),seed,meteors:vec![],announced:false}}
 pub fn start_time(&self)->Option<f32>{self.state}
 fn build(&mut self,source:&Source,clock:f32,w:&impl World,nodes:&[V3],ship:V3,entrance:V3)->R<()>{
  let mut r=DayRandom::new(self.seed.wrapping_add(12));
  let n=((source.count_curve.sample(r.range(0,100) as f32/100.)*200.).clamp(160.,250.)/(clock*2.5).clamp(1.,10.)).round_ties_even() as usize;
  let base=(110./(n as f32*0.1)).clamp(12.,110.);let large=if base<18.{r.range(1,5)}else{0};
  let safe=nodes.iter().filter(|p|distance_valid(**p,ship,entrance,base)).copied().collect::<Vec<_>>();
  if safe.is_empty(){return Ok(())}
  let mut min_val=0;for i in 0..50{if source.land_curve.sample(i as f32/50.)>clock+0.07{min_val=i*2;break}}
  self.meteors.clear();for k in 0..n {
   let scale=(base*source.size_curve.sample(r.range(0,100) as f32/100.)).clamp(base*0.25,base*1.8);
   let node=safe[r.range(0,safe.len() as i32) as usize];let p=nav_pos(w,node,&mut r,-273)?;
   let hit=w.cast(vadd(p,[0.,100.,0.]),vadd(p,[0.,-50.,0.]),OBSTRUCTION)?;
   let sky=[r.range(-10,10) as f32*0.5,10.,r.range(-10,10) as f32*0.5];let sky=mul(sky,1./len(sky));
   let landing=source.land_curve.sample(r.range(min_val,100) as f32/100.).clamp(0.06,0.93);
   // No in-air explosion if actual native terrain has no supporting ray witness.
   let Some(h)=hit else{continue};if !finite(h.world){continue}
   self.meteors.push(Meteor{id:(1u64<<63)|k as u64,at:h.world,sky,size:scale,landing,phase:0,t:0.,p:vadd(h.world,mul(sky,800.)),start:[0.;3]});
  }
  for _ in 0..large{if self.meteors.is_empty(){break}let i=r.range(0,self.meteors.len() as i32) as usize;self.meteors[i].size=(self.meteors[i].size+r.range(8,40) as f32).clamp(25.,110.);}
  Ok(())
 }
 pub fn tick(&mut self,source:&Source,normalized:f32,dt:f32,w:&impl World,nodes:&[V3],ship:V3,entrance:V3,ready:bool)->R<Vec<Event>>{
  let mut out=vec![];if !dt.is_finite()||!(0. ..=0.25).contains(&dt)||!normalized.is_finite(){return Err("invalid meteor clock".into())}
  if !ready{return Ok(out)}
  if let Some(t)=self.state.filter(|&t|normalized>=t){self.state=None;if normalized<=0.8{self.build(source,normalized,w,nodes,ship,entrance)?;if !self.meteors.is_empty(){self.announced=true;out.push(Event::MeteorStart{count:self.meteors.len()});}}}
  for m in &mut self.meteors{let delay=m.landing-normalized;
   match m.phase{
    0 if delay<0.06=>{m.phase=1;out.push(Event::MeteorApproaching{id:m.id,position:m.p,size:m.size});}
    1=>{let u=((0.06-delay)/0.06).clamp(0.,1.);let dest=vadd(m.at,mul(m.sky,2700.+(150.-2700.)*u));m.p=vadd(m.p,mul(vsub(dest,m.p),(5.*dt).clamp(0.,1.)));out.push(Event::MeteorApproaching{id:m.id,position:m.p,size:m.size});
     if delay<=0.{m.phase=2;m.start=m.p;m.t=0.;}
    },
    2=>{m.t=(m.t+0.6*dt).min(1.3);m.p=vadd(m.start,mul(vsub(m.at,m.start),m.t));m.p[1]=m.p[1].max(-80.);out.push(Event::MeteorApproaching{id:m.id,position:m.p,size:m.size});if m.t>=1.{m.phase=3;m.t=0.;}},
    3=>{m.t+=dt;if m.t>=0.05{m.phase=4;out.push(Event::Impact(Impact{id:m.id,hazard:Hazard::Meteor,at:m.at,kill_radius:m.size,damage_radius:(m.size*1.4).min(m.size+12.),nonlethal:40}));}},
    _=>()
   }
  }
  self.meteors.retain(|m|m.phase<4);Ok(out)
 }
 pub fn active(&self)->bool{self.announced}
}
fn distance_valid(p:V3,ship:V3,entrance:V3,base:f32)->bool{finite(p)&&finite(ship)&&finite(entrance)&&dist(p,ship)>=base*2.&&dist(p,entrance)>=base+24.}
#[cfg(test)]#[path="weather_tests.rs"]mod tests;
