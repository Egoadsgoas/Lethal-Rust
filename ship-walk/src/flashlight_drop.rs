//! Sharedassets1:17510 landing, including original level3:6899 Hermite curves.
use super::{F,Path,source::json_file};
use serde_json::Value;
pub type V=[f32;3];pub type Q=[f32;4];
#[derive(Clone,Copy)]struct Key{t:f32,v:f32,i:f32,o:f32}
pub(crate) struct DropRules{bounce:Vec<Key>,long:Vec<Key>,pub offset:f32,pub floor_y:i32,pub rest:V}
fn num(d:&Value,k:&str)->F<f32>{Ok(d[k].as_f64().filter(|v|v.is_finite()).ok_or("missing source drop number")? as f32)}
impl DropRules{
 pub fn for_pro(mut self,f:&Value)->F<Self>{
  if f["itemId"]!=1 || f["spawnPrefab"]["ref"]!=super::flashlight_power::pro::PREFAB || f["isScrap"]!=0 || f["allowDroppingAheadOfPlayer"]!=1 {return Err("invalid Pro-flashlight drop".into())}
  self.offset=num(f,"verticalOffset")?;self.floor_y=f["floorYOffset"].as_i64().ok_or("no original floor yaw")?.try_into()?;
  self.rest=[num(&f["restingRotation"],"x")?,num(&f["restingRotation"],"y")?,num(&f["restingRotation"],"z")?];Ok(self)
 }
 pub fn for_item(mut self,f:&Value)->F<Self>{
  if f["allowDroppingAheadOfPlayer"]!=1 || f["isScrap"]!=1 {return Err("unsupported drop item".into());}
  self.offset=num(f,"verticalOffset")?;self.floor_y=f["floorYOffset"].as_i64().ok_or("no drop yaw")?.try_into()?;
  self.rest=[num(&f["restingRotation"],"x")?,num(&f["restingRotation"],"y")?,num(&f["restingRotation"],"z")?];Ok(self)
 }
 pub fn load(dir:&Path)->F<Option<Self>>{
  let path=dir.join("original-grabbable-drop-curves.json");if !path.is_file(){return Ok(None)}
  let j=json_file(&path)?; let p=json_file(&dir.join("original-flashlight-pickup-fields.json"))?;let f=&p["typed_item_fields"];
  if j["source"]!="level3:6899"||j["script"]!="StartOfRound"||p["source_item_id"]!="sharedassets1.assets:17510"||f["allowDroppingAheadOfPlayer"]!=true{return Err("wrong original drop source".into())}
  let curve=|name:&str,n:usize|->F<Vec<Key>>{let a=j["curves"][name]["m_Curve"].as_array().ok_or("missing fall curve")?;if a.len()!=n{return Err("incomplete fall curve".into())}
   let mut r=vec![];for k in a{if k["weightedMode"]!=0{return Err("unsupported weighted fall curve".into())}r.push(Key{t:num(k,"time")?,v:num(k,"value")?,i:num(k,"inSlope")?,o:num(k,"outSlope")?})}if r[0].t!=0.||r.last().unwrap().t!=1.||r.windows(2).any(|s|s[0].t>=s[1].t){return Err("invalid source key order".into())} Ok(r)};
  Ok(Some(Self{bounce:curve("objectFallToGroundCurve",4)?,long:curve("objectFallToGroundCurveNoBounce",3)?,
   offset:num(f,"verticalOffset")?,floor_y:f["floorYOffset"].as_i64().ok_or("no original floor yaw")? as i32,
   rest:[num(&f["restingRotation"],"x")?,num(&f["restingRotation"],"y")?,num(&f["restingRotation"],"z")?]}))
 }
 fn sample(&self,long:bool,t:f32)->f32{
  let keys=if long{&self.long}else{&self.bounce};for s in keys.windows(2){if t<=s[1].t{
   let(a,b)=(s[0],s[1]);let d=b.t-a.t;let u=((t-a.t)/d).clamp(0.,1.);let(u2,u3)=(u*u,u*u*u);
   return (2.*u3-3.*u2+1.)*a.v+(u3-2.*u2+u)*d*a.o+(-2.*u3+3.*u2)*b.v+(u3-u2)*d*b.i
  }} keys.last().unwrap().v
 }
}
fn qmul(a:Q,b:Q)->Q{[a[3]*b[0]+a[0]*b[3]+a[1]*b[2]-a[2]*b[1],a[3]*b[1]-a[0]*b[2]+a[1]*b[3]+a[2]*b[0],a[3]*b[2]+a[0]*b[1]-a[1]*b[0]+a[2]*b[3],a[3]*b[3]-a[0]*b[0]-a[1]*b[1]-a[2]*b[2]]}
pub fn rotate(q:Q,v:V)->V{let x=qmul(qmul(q,[v[0],v[1],v[2],0.]),[-q[0],-q[1],-q[2],q[3]]);[x[0],x[1],x[2]]}
fn euler(x:f32,y:f32,z:f32)->Q{let (sx,cx)=(x.to_radians()*0.5).sin_cos();let(sy,cy)=(y.to_radians()*0.5).sin_cos();let(sz,cz)=(z.to_radians()*0.5).sin_cos();qmul(qmul([0.,sy,0.,cy],[sx,0.,0.,cx]),[0.,0.,sz,cz])}
pub(crate) fn item_rest_rotation(r:&DropRules,yaw:f32)->Option<Q>{yaw.is_finite().then(||euler(r.rest[0],(yaw.rem_euclid(360.) as i32+r.floor_y) as f32+90.,r.rest[2]))}
#[derive(Clone,Copy)] pub struct Fall{pub start:V,pub target:V,q:Q,end:Q,time:f32}
impl Fall{
 pub fn new(r:&DropRules,start:V,q:Q,target:V,yaw:f32)->Option<Self>{
  if !start.into_iter().chain(target).chain(q).chain([yaw]).all(f32::is_finite) || (q.iter().map(|v|v*v).sum::<f32>()-1.).abs()>0.002{return None}
  let y=yaw.rem_euclid(360.) as i32;Some(Self{start,q,target,end:euler(r.rest[0],(y+r.floor_y) as f32+90.,r.rest[2]),time:0.})
 }
 pub fn step(&mut self,dt:f32,r:&DropRules)->(V,Q,bool){
  if self.time>=1.{return(self.target,self.end,true)}
  let dy=self.start[1]-self.target[1];let blend=r.sample(dy>5.,self.time).clamp(0.,1.);
  let pos=std::array::from_fn(|a|self.start[a]+(self.target[a]-self.start[a])*blend);
  let u=(14.*dt/dy).clamp(0.,1.);let dot=(0..4).map(|a|self.q[a]*self.end[a]).sum::<f32>();
  let tmp:Q=std::array::from_fn(|a|self.q[a]+((if dot<0.{-self.end[a]}else{self.end[a]})-self.q[a])*u);
  let mag=tmp.iter().map(|v|v*v).sum::<f32>().sqrt();self.q=tmp.map(|v|v/mag);
  self.time+=(dt*6./dy).abs();(pos,self.q,false)
 }
}
