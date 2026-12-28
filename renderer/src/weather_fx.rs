//! Native event-bound, world-space weather presentation. No independent strike scheduler.
use super::*;
use lre_original_ship_walk::weather_live::{Event,Hazard};
use std::collections::BTreeMap;
const MAX_VERTICES:usize=32768;
const BOLT_TICKS:u8=15;
const HIT_TICKS:u8=32;
// Enable production admission only once native render/readback and matching event ownership pass.
const VERIFIED_LIGHTNING:bool=true; // isolated native GPU charge/bolt proof: SHA 29CAD09A...02A1A
#[derive(Clone,Copy,Debug)]struct Bolt{origin:Vec3,dest:Vec3,target:Option<u64>,ttl:u8}
#[derive(Clone,Copy,Debug)]struct Meteor{p:Vec3,previous:Vec3,size:f32,ttl:u8}
#[derive(Clone,Copy,Debug)]struct Burst{p:Vec3,meteor:bool,ttl:u8}
#[derive(Default,Clone)]pub(crate) struct State{
 visit:Option<(String,i32)>,tick:u64,charge:Option<(u64,Vec3,f32)>,
 bolts:Vec<Bolt>,meteors:BTreeMap<u64,Meteor>,bursts:Vec<Burst>,
}
fn mirror_pos(a:[f32;3])->Option<Vec3>{let p=Vec3::from_array(a)*Vec3::new(-1.,1.,1.);p.is_finite().then_some(p)}
fn hash(i:u64)->f32{let z=i.wrapping_mul(0x9E3779B97F4A7C15);(((z^(z>>27))>>40)&0xffff)as f32/65535.*2.-1.}
impl State{
 pub(super) fn observe(&mut self,visit:Option<(&str,i32)>,events:Vec<Event>,charge:Option<(u64,[f32;3],f32)>){
  if self.visit.as_ref().map(|(s,i)|(s.as_str(),*i))!=visit{
   *self=Self{visit:visit.map(|(s,i)|(s.into(),i)),..Self::default()};
  }
  if self.visit.is_none(){return}
  self.tick=self.tick.wrapping_add(1);
  self.bolts.retain_mut(|p|{p.ttl=p.ttl.saturating_sub(1);p.ttl>0});
  self.bursts.retain_mut(|p|{p.ttl=p.ttl.saturating_sub(1);p.ttl>0});
  self.meteors.retain(|_,p|{p.ttl=p.ttl.saturating_sub(1);p.ttl>0});
  // Charge requires the live actor pose on this same tick; no position retained if it disappears.
  self.charge=charge.and_then(|(id,p,t)| (t.is_finite()&&t>0.&&t<=10.).then(||mirror_pos(p).map(|p|(id,p,t))).flatten());
  for e in events{
   match e{
    Event::ClearCharge{actor}=>{if self.charge.is_some_and(|(id,_,_)|id==actor){self.charge=None}}
    Event::Bolt{origin,dest,target}=>{if let(Some(origin),Some(dest))=(mirror_pos(origin),mirror_pos(dest)){if origin.distance(dest)>0.1&&origin.distance(dest)<3000.&&self.bolts.len()<32{self.bolts.push(Bolt{origin,dest,target,ttl:BOLT_TICKS})}}}
    Event::MeteorApproaching{id,position,size}=>{if let Some(p)=mirror_pos(position){if size.is_finite()&&(0.1..=200.).contains(&size)&&(self.meteors.contains_key(&id)||self.meteors.len()<128){let previous=self.meteors.get(&id).map_or(p,|m|m.p);self.meteors.insert(id,Meteor{p,previous,size,ttl:3});}}}
    Event::Impact(i)=>{if i.hazard==Hazard::Meteor{self.meteors.remove(&i.id);}if let Some(p)=mirror_pos(i.at){if self.bursts.len()<32{self.bursts.push(Burst{p,meteor:i.hazard==Hazard::Meteor,ttl:HIT_TICKS})}}}
    Event::Charge{..}|Event::MeteorStart{..}=>{}
   }
  }
 }
 fn active(&self)->bool{self.charge.is_some()||!self.bolts.is_empty()||!self.meteors.is_empty()||!self.bursts.is_empty()}
}
#[repr(C)]#[derive(Clone,Copy,bytemuck::Pod,bytemuck::Zeroable)]
struct Vertex{p:[f32;3],uv:[f32;2],c:[f32;3],kind:f32}
fn quad(v:&mut Vec<Vertex>,p:[Vec3;4],c:[f32;3],kind:f32){
 if v.len()+6>MAX_VERTICES||!p.iter().all(|q|q.is_finite()){return}
 for i in [0,1,2,2,1,3]{v.push(Vertex{p:p[i].to_array(),uv:[[-1.,-1.],[1.,-1.],[-1.,1.],[1.,1.]][i],c,kind})}
}
fn color(c:[f32;3],f:f32)->[f32;3]{c.map(|x|x*f)}
fn ribbon(v:&mut Vec<Vertex>,eye:Vec3,a:Vec3,b:Vec3,width:f32,c:[f32;3]){
 let dir=b-a;if dir.length_squared()<1e-10{return}
 let side=dir.cross(eye-(a+b)*0.5).try_normalize().or_else(||dir.cross(Vec3::Y).try_normalize()).unwrap_or(Vec3::X)*width;
 quad(v,[a-side,a+side,b-side,b+side],c,0.);
}
fn glow(v:&mut Vec<Vertex>,eye:Vec3,p:Vec3,r:f32,c:[f32;3]){
 let forward=(eye-p).normalize_or_zero();let x=Vec3::Y.cross(forward).try_normalize().unwrap_or(Vec3::X);let y=forward.cross(x).try_normalize().unwrap_or(Vec3::Z);
 quad(v,[p-x*r-y*r,p+x*r-y*r,p-x*r+y*r,p+x*r+y*r],c,1.);
}
fn bolt_points(b:Bolt)->[Vec3;11]{
 let delta=b.dest-b.origin;
 let salt=b.target.unwrap_or(u64::from(b.dest.x.to_bits())^u64::from(b.dest.z.to_bits()));
 std::array::from_fn(|i|if i==0{b.origin}else if i==10{b.dest}else{
  let u=i as f32/10.;let jitter=(delta.length()*0.018).clamp(0.06,5.)* (std::f32::consts::PI*u).sin();
  b.origin+delta*u+Vec3::new(hash(salt+2*i as u64),0.,hash(salt+2*i as u64+1))*jitter
 })
}
fn geometry(s:&State,eye:Vec3,charge_bounds:Option<[Vec3;2]>)->Vec<Vertex>{
 if !s.active(){return vec![]}
 let mut v=Vec::with_capacity(1500);
 if let (Some((id,p,t)),Some([min,max]))=(s.charge,charge_bounds){
  let center=(min+max)*0.5;let half=(max-min)*0.5;
  if min.is_finite()&&max.is_finite()&&half.min_element()>0.&&half.max_element()<3.&&center.distance(p)<3.{
   // True rendered mesh bounds of this exact admitted actor. Start sparks just outside
   // the envelope of the camera-facing surface, not inside a solid metal model.
   // Source p is still the authoritative strike anchor; bounds never alter collision target.
   let toward=(eye-center).normalize_or_zero();let abs=toward.abs();
   let axis=if abs.y>=abs.x&&abs.y>=abs.z{1}else if abs.x>=abs.z{0}else{2};
   let mut normal=Vec3::ZERO;normal[axis]=if toward[axis]>=0.{1.}else{-1.};
   if axis==1&&normal.y<0.{normal=Vec3::Y;} // never emit underneath the terrain support.
   let strength=(1.-t/10.).clamp(0.,1.);let n=if strength>0.5{12}else{8};
   for k in 0..n{
    let seed=id.wrapping_mul(41).wrapping_add((k as u64)*811).wrapping_add((s.tick/3)*129);
    let tangent=(Vec3::new(hash(seed),hash(seed+1),hash(seed+3))*(Vec3::ONE-normal.abs())).normalize_or_zero();
    let surface=center+half*normal+tangent*half*0.75;
    let a=surface+normal*0.06;let b=a+normal*(0.15+strength*0.18)+tangent*0.22;
    let c=(a+b)*0.5+tangent*hash(seed+8)*0.065;
    for (a,b) in [(a,c),(c,b)]{
     ribbon(&mut v,eye,a,b,0.044,[0.3,0.68,1.3]);ribbon(&mut v,eye,a,b,0.011,[2.8,3.8,5.]);
    }
    glow(&mut v,eye,a,0.105,[0.4,0.9,1.8]);
   }
  }
 }
 for b in &s.bolts{
  let fade=(b.ttl as f32/BOLT_TICKS as f32).powf(1.7);
  let p=bolt_points(*b);
  for pair in p.windows(2){
   ribbon(&mut v,eye,pair[0],pair[1],0.24,color([0.38,0.65,1.15],fade));
   ribbon(&mut v,eye,pair[0],pair[1],0.048,color([4.,5.,7.],fade));
  }
  for i in [2,5,7]{
   let d=(p[i+1]-p[i])*0.8;let b=p[i]+d+Vec3::new(hash(i as u64)*3.,0.,hash(i as u64+5)*3.);
   ribbon(&mut v,eye,p[i],b,0.032,color([1.2,2.,4.],fade));
  }
 }
 for m in s.meteors.values(){
  let radius=(m.size*0.06).clamp(0.3,10.);
  glow(&mut v,eye,m.p,radius*2.,[1.9,0.2,0.025]);
  glow(&mut v,eye,m.p,radius,[8.,3.7,0.6]);
  if m.previous.distance_squared(m.p)>0.001{
   ribbon(&mut v,eye,m.p,m.previous,radius*0.9,[2.8,0.6,0.1]);
  }
 }
 for b in &s.bursts{
  let f=b.ttl as f32/HIT_TICKS as f32;let age=1.-f;
  glow(&mut v,eye,b.p,if b.meteor{1.+age*13.}else{0.65+age*1.1},color(if b.meteor{[4.,1.0,0.2]}else{[1.,2.,4.]},f*f));
 }
 v
}
pub(super) struct Fx{pub(super) state:State,pipe:g::RenderPipeline,group:g::BindGroup,vertex:g::Buffer,count:u32,pub(super) drawn:u64}
impl Fx{
 pub(super) fn new(d:&g::Device,cam:&g::Buffer,fmt:g::TextureFormat,reverse_depth:bool)->Self{
  let shader=d.create_shader_module(g::ShaderModuleDescriptor{label:Some("native event-bound luminous ribbons"),source:g::ShaderSource::Wgsl(include_str!("weather_fx.wgsl").into())});
  let layout=d.create_bind_group_layout(&g::BindGroupLayoutDescriptor{label:Some("weather world camera"),entries:&[g::BindGroupLayoutEntry{binding:0,visibility:g::ShaderStages::VERTEX,ty:g::BindingType::Buffer{ty:g::BufferBindingType::Uniform,has_dynamic_offset:false,min_binding_size:None},count:None}]});
  let group=d.create_bind_group(&g::BindGroupDescriptor{label:Some("same real exterior camera"),layout:&layout,entries:&[g::BindGroupEntry{binding:0,resource:cam.as_entire_binding()}]});
  let p=d.create_pipeline_layout(&g::PipelineLayoutDescriptor{label:Some("native weather pipeline"),bind_group_layouts:&[&layout],push_constant_ranges:&[]});
  let pipe=d.create_render_pipeline(&g::RenderPipelineDescriptor{
   label:Some("depth-tested weather particles"),layout:Some(&p),
   vertex:g::VertexState{module:&shader,entry_point:Some("vs"),compilation_options:Default::default(),buffers:&[g::VertexBufferLayout{array_stride:std::mem::size_of::<Vertex>() as u64,step_mode:g::VertexStepMode::Vertex,attributes:&g::vertex_attr_array![0=>Float32x3,1=>Float32x2,2=>Float32x3,3=>Float32]}]},
   fragment:Some(g::FragmentState{module:&shader,entry_point:Some("fs"),compilation_options:Default::default(),targets:&[Some(g::ColorTargetState{format:fmt,blend:Some(g::BlendState{color:g::BlendComponent{src_factor:g::BlendFactor::One,dst_factor:g::BlendFactor::One,operation:g::BlendOperation::Add},alpha:g::BlendComponent{src_factor:g::BlendFactor::Zero,dst_factor:g::BlendFactor::One,operation:g::BlendOperation::Add}}),write_mask:g::ColorWrites::ALL})]}),
   primitive:g::PrimitiveState{cull_mode:None,..Default::default()},
   depth_stencil:Some(g::DepthStencilState{format:g::TextureFormat::Depth32Float,depth_write_enabled:false,depth_compare:if reverse_depth{g::CompareFunction::GreaterEqual}else{g::CompareFunction::LessEqual},stencil:Default::default(),bias:Default::default()}),
   multisample:Default::default(),multiview:None,cache:None,
  });
  let vertex=d.create_buffer(&g::BufferDescriptor{label:Some("bounded weather geometry"),size:(MAX_VERTICES*std::mem::size_of::<Vertex>()) as u64,usage:g::BufferUsages::VERTEX|g::BufferUsages::COPY_DST,mapped_at_creation:false});
  Self{state:State::default(),pipe,group,vertex,count:0,drawn:0}
 }
 pub(super) fn prepare(&mut self,q:&g::Queue,eye:Vec3,visible:bool,charge_bounds:Option<[Vec3;2]>){
  self.count=0;if !visible||!self.state.active(){return}
  let v=geometry(&self.state,eye,charge_bounds);self.count=v.len() as u32;
  if !v.is_empty(){q.write_buffer(&self.vertex,0,bytemuck::cast_slice(&v));}
 }
 pub(super) fn draw(&mut self,p:&mut g::RenderPass<'_>)->usize{
  if self.count==0{return 0}
  p.set_pipeline(&self.pipe);p.set_bind_group(0,&self.group,&[]);p.set_vertex_buffer(0,self.vertex.slice(..));p.draw(0..self.count,0..1);self.drawn+=1;1
 }
}
impl Gpu{
 pub(crate) fn sync_weather(&mut self,s:&mut lre_original_ship_walk::LiveShip){
  let visit=s.weather_visit().map(|(scene,seed)|(scene.to_owned(),seed));
  let valid=visit.as_ref().is_some_and(|(scene,_)|self.display_exterior&&self.exterior.as_ref().is_some_and(|w|w.metrics["scene"].as_str()==Some(scene.as_str())));
  let events=s.weather_events();
  let active=if valid{visit.as_ref().map(|(scene,seed)|(scene.as_str(),*seed))}else{None};
  let charge=s.weather_charge();
  self.weather_fx.state.observe(active,events,charge);
  if let Some((scene,_))=visit{
   // Scope of native A/B/A proof is a dropped source Apparatus on actual outdoor terrain.
   // Do not admit held/unrendered props, other item types, scenic lightning or meteors.
   let approved=if VERIFIED_LIGHTNING&&valid&&!self.factory_active{
    self.apparatus.as_ref().and_then(|r|r.slots.iter().filter(|a|{
     let [lo,hi]=a.bounds;let half=(hi-lo)*0.5;
     a.outside_ship&&!a.inside_factory&&!a.local_held&&lo.is_finite()&&hi.is_finite()&&half.min_element()>0.&&half.max_element()<3.&&((lo+hi)*0.5).distance(a.pos)<3.
    }).min_by_key(|a|a.instance_id)).map(|a|(a.instance_id,(a.pos*Vec3::new(-1.,1.,1.)).to_array()))
   }else{None};
   s.ack_weather_lightning_actor(&scene,approved);
  }
  if let Some((position,_))=self.actual_held_pose(){
   if let Some(id)=self.apparatus.as_ref().and_then(|r|r.slots.iter().find(|s|s.local_held)).map(|s|s.instance_id){
    s.observe_weather_held_pose(id,position);
   }
  }
 }
 pub(super) fn prepare_weather(&mut self,eye:Vec3){
  let visible=self.display_exterior&&!self.factory_active&&self.exterior.as_ref().is_some_and(|w|self.weather_fx.state.visit.as_ref().is_some_and(|(scene,_)|w.metrics["scene"].as_str()==Some(scene.as_str())));
  let actor_bounds=self.weather_fx.state.charge.and_then(|(id,_,_)|self.apparatus.iter().chain(self.cargo.iter()).chain(self.pro_cargo.iter()).flat_map(|r|&r.slots).find(|s|s.instance_id==id&&s.outside_ship&&!s.inside_factory).map(|s|s.bounds));
  self.weather_fx.prepare(&self.q,self.exterior_from_ship.transform_point3(eye),visible,actor_bounds);
 }
}
#[cfg(test)]mod tests{
 use super::*;
 #[test]fn events_own_world_effects_and_expire(){
  let mut s=State::default();let visit=Some(("level4",139));let src=[3.,40.,1.];let dst=[4.,0.,2.];
  s.observe(visit,vec![],None);assert!(geometry(&s,Vec3::Z,None).is_empty());
  s.observe(visit,vec![Event::Charge{actor:2,seconds_left:8.,particle_offset_s:2.}],Some((2,dst,8.)));
  assert!(geometry(&s,Vec3::Z,None).is_empty());let p=Vec3::new(-4.,0.,2.);assert!(!geometry(&s,Vec3::Z,Some([p-Vec3::splat(0.3),p+Vec3::splat(0.3)])).is_empty());assert_eq!(s.charge.unwrap().1,p);
  s.observe(visit,vec![Event::ClearCharge{actor:2},Event::Bolt{origin:src,dest:dst,target:Some(2)}],None);
  let b=s.bolts[0];assert_eq!(bolt_points(b)[0],Vec3::new(-3.,40.,1.));assert_eq!(bolt_points(b)[10],Vec3::new(-4.,0.,2.));assert!(s.charge.is_none());
  for _ in 0..BOLT_TICKS{s.observe(visit,vec![],None)}assert!(!s.active());
  s.observe(visit,vec![Event::MeteorApproaching{id:11,position:dst,size:30.}],None);assert!(s.meteors.contains_key(&11));assert!(!geometry(&s,Vec3::Z,None).is_empty());
  s.observe(visit,vec![Event::Impact(lre_original_ship_walk::weather_live::Impact{id:11,hazard:Hazard::Meteor,at:dst,kill_radius:15.,damage_radius:23.,nonlethal:40})],None);
  assert!(!s.meteors.contains_key(&11));assert!(!s.bursts.is_empty());
  s.observe(Some(("level5",140)),vec![],None);assert!(!s.active());
 }
}

// CPU state is cloned/restored for scoped hidden A/B/A pixel proofs only.
// Not used by the normal day scheduler and never switches on hazard damage.
impl Gpu{
 pub(crate) fn qa_take_weather_visual(&mut self)->State{std::mem::take(&mut self.weather_fx.state)}
 pub(crate) fn qa_set_weather_visual(&mut self,scene:&str,seed:i32,events:Vec<Event>,charge:Option<(u64,[f32;3],f32)>){
  self.weather_fx.state=State::default();self.weather_fx.state.observe(Some((scene,seed)),events,charge);
 }
 pub(crate) fn qa_restore_weather_visual(&mut self,state:State){self.weather_fx.state=state;}
 pub(crate) fn qa_weather_visual_info(&self)->Value{let f=&self.weather_fx;json!({"state_active":f.state.active(),"vertices":f.count,"submitted_weather_passes":f.drawn,"scene":self.exterior.as_ref().map(|w|&w.metrics["scene"]),"simulation_visit":f.state.visit,"factory":self.factory_active})}
}
