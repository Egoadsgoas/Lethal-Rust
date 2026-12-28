//! Candidate for the local authoritative Gordion encounter, not an ordinary-session spawn.
//! Consume the same 60 Hz palette for visible skin and hit shapes. No radius shortcut,
//! no static rest-pose callbacks and no damage function callable by an arbitrary packet.
use rapier3d::{na::{Matrix3,Vector3,Rotation3,Translation3,UnitQuaternion,Isometry3},parry::{shape::{Capsule,Cuboid},query::intersection_test}};
use std::io::{Cursor,Read};
pub type R<T>=Result<T,String>;
pub type Matrix=[f32;12];
#[derive(Clone,Debug)]pub struct Pose {pub bones:[Matrix;4],pub sensors:[Matrix;3]}
pub struct Rig {frames:[Vec<Pose>;2]}
#[derive(Clone,Copy,Debug)]pub struct CapsulePose{pub center:[f32;3],pub height:f32,pub radius:f32}
fn word(r:&mut Cursor<&[u8]>)->R<u32>{let mut a=[0;4];r.read_exact(&mut a).map_err(|e|e.to_string())?;Ok(u32::from_le_bytes(a))}
fn mat(r:&mut Cursor<&[u8]>)->R<Matrix>{let mut a=[0.;12];for v in &mut a{*v=f32::from_bits(word(r)?);if !v.is_finite(){return Err("nonfinite original Gordion pose".into())}}Ok(a)}
impl Rig{
 pub fn parse(b:&[u8])->R<Self>{
  if b.len()!=16+2*(20+181*7*48) || &b[..4]!=b"JEB1"{return Err("wrong local Gordion palette".into())}
  let mut r=Cursor::new(b);r.set_position(4);
  if [word(&mut r)?,word(&mut r)?,word(&mut r)?]!=[2,181,60]{return Err("unexpected rig or timestep".into())}
  let mut frames=[Vec::new(),Vec::new()];
  for (i,hdr) in [[3166,73,2929,2941,3021],[3159,76,2912,2958,2998]].into_iter().enumerate(){
   for n in hdr{if word(&mut r)?!=n{return Err("unbound source Gordion actor".into())}}
   for _ in 0..181 {
    let mut p=Pose{bones:[[0.;12];4],sensors:[[0.;12];3]};
    for m in p.bones.iter_mut().chain(&mut p.sensors){*m=mat(&mut r)?;}
    for m in p.sensors {box_pose(m)?;}
    frames[i].push(p);
   }
  }
  Ok(Self{frames})
 }
 pub fn pose(&self,which:usize,tick:u16)->Option<&Pose>{self.frames.get(which)?.get(usize::from(tick))}
 pub fn overlaps(&self,tick:u16,p:CapsulePose)->R<u8>{
  if !(p.radius.is_finite()&&p.height.is_finite()&&p.radius>0.&&p.height>=2.*p.radius&&p.center.iter().all(|n|n.is_finite())){return Err("invalid actual player capsule".into())}
  let player=Capsule::new_y(0.5*p.height-p.radius,p.radius);
  let loc=Isometry3::translation(p.center[0],p.center[1],p.center[2]);
  let mut mask=0;
  for arm in 0..2 {
   let f=self.pose(arm,tick).ok_or("missing source tentacle frame")?;
   for (j,m) in f.sensors.iter().copied().enumerate(){let (tr,b)=box_pose(m)?;
    if intersection_test(&loc,&player,&tr,&b).map_err(|_|"unsupported actual collider")?{mask|=1<<(arm*3+j)}
   }
  }
  Ok(mask)
 }
}
fn box_pose(m:Matrix)->R<(Isometry3<f32>,Cuboid)>{
 let cols:[Vector3<f32>;3]=std::array::from_fn(|i|Vector3::new(m[i],m[i+4],m[i+8]));
 let sz=Vector3::new(cols[0].norm(),cols[1].norm(),cols[2].norm());
 if sz.min()<0.0001{return Err("zero authored box".into())}
 let a=Matrix3::from_columns(&[cols[0]/sz.x,cols[1]/sz.y,cols[2]/sz.z]);let rot=a.transpose()*a;
 if (rot-Matrix3::identity()).norm()>0.0002 || (a.determinant()-1.).abs()>0.0002{return Err("non-OBB source transform".into())}
 let q=UnitQuaternion::from_rotation_matrix(&Rotation3::from_matrix_unchecked(a));
 Ok((Isometry3::from_parts(Translation3::new(m[3],m[7],m[11]),q),Cuboid::new(sz*0.5)))
}
#[derive(Default)]pub struct Attack {age:Option<u16>,pending:Option<u16>,delivered:bool,overlap:Option<u8>}
#[derive(Debug,PartialEq,Eq)]pub enum Event{Clear,Contact{collider:u32,animation_id:u8},LocalGrabKill}
impl Attack{
 /// Caller must provide the stock server-side patience result, not a local keypress.
 pub fn begin(&mut self,outcome:lre_original_gordion_return::desk_patience::Effect)->bool{
  use lre_original_gordion_return::desk_patience::Effect;
  if outcome!=Effect::RequestAttackPlayers||self.age.is_some()||self.pending.is_some(){return false}
  self.age=Some(0);self.overlap=None;self.delivered=false;true
 }
 pub fn tick(&mut self,model:&Rig,player:CapsulePose,owner_alive:bool)->R<Event>{
  let active=self.age;
  let now=model.overlaps(active.unwrap_or(0),player)?;
  let entered=now & !self.overlap.replace(now).unwrap_or(now);
  if let Some(i)=active{self.age=(i<179).then_some(i+1);}
  if let Some(left)=self.pending{
   if left<=1{self.pending=None;if !self.delivered&&owner_alive{self.delivered=true;return Ok(Event::LocalGrabKill)}}else{self.pending=Some(left-1)}
   return Ok(Event::Clear)
  }
  if active.is_none()||self.delivered||!owner_alive||entered==0{return Ok(Event::Clear)}
  let ids=[2929,2941,3021,2912,2958,2998];
  // Both physical arms really serialize monsterAnimationID=0 in this local scene.
  self.pending=Some(3);
  return Ok(Event::Contact{collider:ids[entered.trailing_zeros() as usize],animation_id:0});
 }
}
impl Attack{pub(super) fn edge_time(&self)->Option<u16>{self.age} pub(super) fn busy(&self)->bool{self.age.is_some()||self.pending.is_some()}}
