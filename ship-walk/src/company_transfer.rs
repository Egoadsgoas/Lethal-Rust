//! Normal host-local held item → actual Gordion desk, in the existing playable client.
use super::*;
use crate::company_live::CompanyLive;
use lre_original_company_sale as sale;
use lre_original_gordion_return::desk_producer as desk;
use std::num::NonZeroU64;
#[derive(Clone,Copy)]
pub(super)struct CounterFrame{root:Vec3,diag:Vec3}
impl CounterFrame{
 pub fn from_original(v:&Value)->F<Self>{let o=&v["desk"]["native_desk_item_container"]["owner"];
  check(o["transform_id"]=="level7:1390"&&o["object_id"]=="level7:517","wrong stock desk container transform")?;
  let m: [[f32;4];4]=serde_json::from_value(o["worldMatrixUnityRowMajor"].clone())?;let d=[m[0][0],m[1][1],m[2][2]];
  check(d==[-1.,1.,-1.]&&m[3]==[0.,0.,0.,1.]&&(0..3).all(|i|(0..3).all(|k|i==k||m[i][k]==0.)),"unsupported source desk axes")?;
  let seq=o["ancestry"].as_array().ok_or("missing source hierarchy")?;check(seq.len()==3&&seq[0]["id"]=="level7:1179"&&seq[1]["id"]=="level7:1045"&&seq[2]["id"]=="level7:1390"&&seq[2]["localRotation"]["w"]==1.,"unsupported counter local transform")?;
  let pos=|j:&Value|->F<Vec3>{Ok([j["x"].as_f64().ok_or("missing x")? as f32,j["y"].as_f64().ok_or("missing y")? as f32,j["z"].as_f64().ok_or("missing z")? as f32])};
  let lp=pos(&seq[2]["localPosition"])?;let frame=Self{root:pos(&seq[0]["localPosition"])?,diag:d};
  check(length(sub(frame.counter_origin(lp),[m[0][3],m[1][3],m[2][3]]))<0.0001,"counter parent matrix mismatch")?;Ok(frame)}
 pub fn counter_origin(self,local:Vec3)->Vec3{std::array::from_fn(|i|self.root[i]+self.diag[i]*local[i])}
 pub fn local(self,origin:Vec3,p:Vec3)->Vec3{std::array::from_fn(|i|(p[i]-origin[i])*self.diag[i])}
 pub fn world(self,origin:Vec3,p:Vec3)->Vec3{std::array::from_fn(|i|origin[i]+p[i]*self.diag[i])}
}
impl CompanyLive{
 pub(super)fn counter_ready(&self)->Option<(NonZeroU64,desk::DeskCursor,CounterFrame)>{
  let (v,p)=self.active.as_ref()?;let cur=p.cursor();
  if self.stop.is_some()||self.transfer_cooldown>0.||matches!(cur.phase,desk::Phase::Hook|desk::Phase::Paid){return None} Some((*v,cur,self.counter_frame?))}
 pub(super)fn finish_transfer(&mut self,c:sale::PlacementCommit<'_>)->F<()>{let(v,p)=self.active.as_mut().ok_or("no Company visit")?;
  p.place_committed(super::company_live::actor(*v),c).map_err(|e|format!("rejected Gordion transfer {e:?}"))?;self.transfer_cooldown=1.;Ok(())}
}
