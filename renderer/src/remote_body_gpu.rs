//! Opt-in local crew LOD0: one persistent stock mesh/material, per-peer GPU palette.
use super::*;
use lre_original_remote_body::{JOINTS,RemoteBody};
use lre_original_replication::{crew_motion::CrewPose,lobby::Snapshot};
use bytemuck::{Pod,Zeroable};

#[repr(C)]
#[derive(Clone,Copy,Pod,Zeroable)]
struct Vert{p:[f32;4],n:[f32;4],t:[f32;4],uv:[f32;2],j:[u32;4],w:[f32;4]}
#[repr(C)]
#[derive(Clone,Copy,Pod,Zeroable)]
struct Params{tint:[f32;4],st:[f32;4],knobs:[f32;4],eye_hdr:[f32;4],remap:[f32;4]}
struct CameraBody {pipe:g::RenderPipeline, material:g::BindGroup}
struct Peer{palette:g::Buffer,binding:g::BindGroup,pose:CrewPose,clip:&'static str,phase:f32}
pub(super) struct RemoteCrew{
 cctv:Option<CameraBody>,body:RemoteBody,vb:g::Buffer,ib:g::Buffer,pipe:g::RenderPipeline,material:g::BindGroup,params:g::Buffer,param_values:Params,
 pal_layout:g::BindGroupLayout,peers:BTreeMap<u64,Peer>,last_rev:Option<u64>,pub(super) draws:usize,
 uploads:u64,allocations:u64,hidden_qa:bool,local:Option<u64>
}
fn uni(binding:u32,visibility:g::ShaderStages)->g::BindGroupLayoutEntry{
 g::BindGroupLayoutEntry{binding,visibility,ty:g::BindingType::Buffer{ty:g::BufferBindingType::Uniform,has_dynamic_offset:false,min_binding_size:None},count:None}
}
fn tex(binding:u32)->g::BindGroupLayoutEntry{
 g::BindGroupLayoutEntry{binding,visibility:g::ShaderStages::FRAGMENT,ty:g::BindingType::Texture{sample_type:g::TextureSampleType::Float{filterable:true},view_dimension:g::TextureViewDimension::D2,multisampled:false},count:None}
}
fn float(v:&Value)->R<f32>{let x=v.as_f64().ok_or("missing original body material scalar")? as f32;if !x.is_finite(){return Err("nonfinite material".into())}Ok(x)}
fn raw_tex(d:&g::Device,q:&g::Queue,w:u32,h:u32,data:&[u8])->g::TextureView{
 let levels=w.max(h).ilog2()+1;
 let t=d.create_texture(&g::TextureDescriptor{label:Some("stock suit linear data map"),size:g::Extent3d{width:w,height:h,depth_or_array_layers:1},mip_level_count:levels,sample_count:1,dimension:g::TextureDimension::D2,format:g::TextureFormat::Rgba8Unorm,usage:g::TextureUsages::TEXTURE_BINDING|g::TextureUsages::COPY_DST,view_formats:&[]});
 let mut source=data.to_vec();let mut x=w;let mut y=h;
 for level in 0..levels{
   let mut dst=t.as_image_copy();dst.mip_level=level;
   q.write_texture(dst,&source,g::TexelCopyBufferLayout{offset:0,bytes_per_row:Some(x*4),rows_per_image:Some(y)},g::Extent3d{width:x,height:y,depth_or_array_layers:1});
   if level+1<levels{
    let nx=(x/2).max(1);let ny=(y/2).max(1);let mut next=vec![0;nx as usize*ny as usize*4];for j in 0..ny{for i in 0..nx{for k in 0..4{
      let mut sum=0u32;for dy in 0..2{for dx in 0..2{sum+=source[((((j*2+dy).min(y-1))*x+(i*2+dx).min(x-1))*4+k)as usize] as u32;}}
      next[((j*nx+i)*4+k)as usize]=((sum+2)/4)as u8;
    }}}source=next;x=nx;y=ny;
   }
 }
 t.create_view(&Default::default())
}
impl RemoteCrew{
 pub(super) fn new(root:&Path,gpu:&Gpu)->R<Self>{
  let d=&gpu.d;let q=&gpu.q;let body=RemoteBody::load(root)?;
  let base=root.join("assets/first-person-arms-fixture");let mat=src_read(&base.join("manifest.json"))?;
  let mat=&mat["material"];if mat["source_material_id"]!="sharedassets1.assets:232"{return Err("wrong stock suit material".into())}
  let read_map=|slot:&str,id:&str,file:&str,linear:bool|->R<g::TextureView>{
    let s=&mat["bound_texture_slots"][slot];if s["m_Texture"]["ref"]!=id||s["file"]!=file{return Err("wrong stock suit texture binding".into())}
    let (w,h,rgba)=load_png(&base.join(file))?;
    if w!=2048||h!=2048{return Err("unexpected stock suit texture dimensions".into())}
    Ok(if linear{raw_tex(d,q,w,h,&rgba)}else{put_tex(d,q,w,h,&rgba)})
  };
  let albedo=read_map("_BaseColorMap","sharedassets1.assets:661","textures/sharedassets1_assets_661.png",false)?;
  let normal=read_map("_NormalMap","sharedassets1.assets:420","textures/sharedassets1_assets_420.png",true)?;
  let mask=read_map("_MaskMap","sharedassets1.assets:525","textures/sharedassets1_assets_525.png",true)?;
  let prop=&mat["source_saved_properties"];
  let value=|key:&str,field:&str|->R<&Value>{prop[field].as_array().ok_or("missing suit values")?.iter().find(|r|r[0]==key).map(|r|&r[1]).ok_or("missing source suit property".into())};
  let num=|key:&str|float(value(key,"m_Floats")?);
  let tint=value("_BaseColor","m_Colors")?;
  let st=&mat["bound_texture_slots"]["_BaseColorMap"];
  let hdr=gpu.sponge.is_some();
  let param_values=Params{tint:[float(&tint["r"])?,float(&tint["g"])?,float(&tint["b"])?,float(&tint["a"])?],
   st:[float(&st["m_Scale"]["x"])?,float(&st["m_Scale"]["y"])?,float(&st["m_Offset"]["x"])?,float(&st["m_Offset"]["y"])?],
   knobs:[num("_NormalScale")?,num("_AORemapMin")?,num("_AORemapMax")?,0.],eye_hdr:[0.,0.,0.,f32::from(hdr)],
   remap:[num("_MetallicRemapMin")?,num("_MetallicRemapMax")?,num("_SmoothnessRemapMin")?,num("_SmoothnessRemapMax")?]};
  let params=buf(d,"stock remote suit parameters",g::BufferUsages::UNIFORM|g::BufferUsages::COPY_DST,bytemuck::bytes_of(&param_values));
  let fallback=if gpu.source_rig.is_none(){let mut rig=super::super::source_lights::Rig::zeroed();rig.count=[0,1,0,0];Some(buf(d,"neutral ship fallback for crew",g::BufferUsages::UNIFORM,bytemuck::bytes_of(&rig)))}else{None};
  let rig=gpu.source_rig.as_ref().map(|r|&r.0).or(fallback.as_ref()).ok_or("missing body lighting")?;
  let layout=d.create_bind_group_layout(&g::BindGroupLayoutDescriptor{label:Some("remote stock suit textures"),entries:&[tex(0),tex(1),tex(2),
   g::BindGroupLayoutEntry{binding:3,visibility:g::ShaderStages::FRAGMENT,ty:g::BindingType::Sampler(g::SamplerBindingType::Filtering),count:None},
   uni(4,g::ShaderStages::VERTEX),uni(5,g::ShaderStages::VERTEX_FRAGMENT),uni(6,g::ShaderStages::FRAGMENT)]});
  let bind_material=|cam:&g::Buffer,params:&g::Buffer|d.create_bind_group(&g::BindGroupDescriptor{label:Some("stock suit material bindings"),layout:&layout,entries:&[
   g::BindGroupEntry{binding:0,resource:g::BindingResource::TextureView(&albedo)},
   g::BindGroupEntry{binding:1,resource:g::BindingResource::TextureView(&normal)},
   g::BindGroupEntry{binding:2,resource:g::BindingResource::TextureView(&mask)},
   g::BindGroupEntry{binding:3,resource:g::BindingResource::Sampler(&gpu.sampler)},
   g::BindGroupEntry{binding:4,resource:cam.as_entire_binding()},
   g::BindGroupEntry{binding:5,resource:params.as_entire_binding()},
   g::BindGroupEntry{binding:6,resource:rig.as_entire_binding()}]});
  let material=bind_material(&gpu.cam,&params);
  let pal_layout=d.create_bind_group_layout(&g::BindGroupLayoutDescriptor{label:Some("one 43-joint remote palette"),entries:&[uni(0,g::ShaderStages::VERTEX)]});
  let pl=d.create_pipeline_layout(&g::PipelineLayoutDescriptor{label:Some("stock remote body GPU skin"),bind_group_layouts:&[&layout,&pal_layout],push_constant_ranges:&[]});
  let module=d.create_shader_module(g::ShaderModuleDescriptor{label:Some("stock body skin and material"),source:g::ShaderSource::Wgsl(include_str!("remote_body.wgsl").into())});
  let attrs=g::vertex_attr_array![0=>Float32x4,1=>Float32x4,2=>Float32x4,3=>Float32x2,4=>Uint32x4,5=>Float32x4];
  let make_pipe=|hdr:bool,format:g::TextureFormat|d.create_render_pipeline(&g::RenderPipelineDescriptor{label:Some("remote body opaque"),layout:Some(&pl),
   vertex:g::VertexState{module:&module,entry_point:Some("vs"),compilation_options:Default::default(),buffers:&[g::VertexBufferLayout{array_stride:std::mem::size_of::<Vert>()as u64,step_mode:g::VertexStepMode::Vertex,attributes:&attrs}]},
   fragment:Some(g::FragmentState{module:&module,entry_point:Some("fs"),compilation_options:Default::default(),targets:&[Some(g::ColorTargetState{format,write_mask:g::ColorWrites::ALL,blend:None})]}),
   primitive:g::PrimitiveState{cull_mode:None,..Default::default()},depth_stencil:Some(g::DepthStencilState{format:g::TextureFormat::Depth32Float,depth_write_enabled:true,depth_compare:if hdr{g::CompareFunction::Greater}else{g::CompareFunction::Less},stencil:Default::default(),bias:Default::default()}),multisample:Default::default(),multiview:None,cache:None});
  let pipe=make_pipe(hdr,if hdr{g::TextureFormat::Rgba16Float}else{gpu.config.format});
  let cctv=gpu.crt.as_ref().filter(|c|c.actor_allowed).map(|c|{
    // Share the same stock textures, original palette/mesh and light rig. The
    // source CCTV has its own projection, eye, depth convention and RT format.
    let mut values=param_values;values.eye_hdr=[c.camera_eye.x,c.camera_eye.y,c.camera_eye.z,0.];
    let camera_params=buf(d,"body suit camera parameters",g::BufferUsages::UNIFORM,bytemuck::bytes_of(&values));
    CameraBody{pipe:make_pipe(false,g::TextureFormat::Rgba8Unorm),material:bind_material(&c.camera_uniform,&camera_params)}
  });
  let verts=body.vertices.iter().zip(&body.uv).zip(&body.tangents).map(|((v,uv),t)|Vert{p:v.p,n:v.n,t:*t,uv:*uv,j:v.joints,w:v.weights}).collect::<Vec<_>>();
  let vb=buf(d,"shared weighted remote body",g::BufferUsages::VERTEX,bytemuck::cast_slice(&verts));
  let ib=buf(d,"stock remote body topology",g::BufferUsages::INDEX,bytemuck::cast_slice(&body.indices_for_renderer()));
  Ok(Self{cctv,body,vb,ib,pipe,material,params,param_values,pal_layout,peers:BTreeMap::new(),last_rev:None,draws:0,uploads:0,allocations:0,hidden_qa:false,local:None})
 }
 pub(super) fn sync(&mut self,d:&g::Device,q:&g::Queue,s:Option<(&Snapshot,u64)>)->R<()>{
  let Some((s,local))=s else{self.peers.clear();self.last_rev=None;self.local=None;return Ok(())};
  if self.last_rev==Some(s.rev)&&self.local==Some(local){return Ok(())}
  self.local=Some(local);
  self.peers.retain(|id,_|*id!=local&&s.crew.contains_key(id)&&s.members.contains(id));
  for (&id,&pose) in &s.crew{
   if id==local||!s.members.contains(&id){continue}
   if self.peers.get(&id).is_some_and(|p|p.pose==pose){continue}
   let clip=if pose.jumping{"sharedassets3.assets:1348"}else if pose.sprinting{"sharedassets3.assets:1364"}else if pose.walking{"sharedassets3.assets:1365"}else{"sharedassets3.assets:1323"};
   let phase=self.peers.get(&id).filter(|p|p.clip==clip).map_or(0.,|p|p.phase+pose.tick.saturating_sub(p.pose.tick)as f32/60.);
   let palette=self.body.palette(pose,clip,phase)?.iter().map(|v|v.to_cols_array()).collect::<Vec<_>>();
   let bytes=bytemuck::cast_slice(&palette);
   if let Some(p)=self.peers.get_mut(&id){q.write_buffer(&p.palette,0,bytes);p.pose=pose;p.clip=clip;p.phase=phase;}
   else{
    let palette=buf(d,"persistent remote palette",g::BufferUsages::UNIFORM|g::BufferUsages::COPY_DST,bytes);
    let binding=d.create_bind_group(&g::BindGroupDescriptor{label:Some("remote peer bone palette"),layout:&self.pal_layout,entries:&[g::BindGroupEntry{binding:0,resource:palette.as_entire_binding()}]});
    self.peers.insert(id,Peer{palette,binding,pose,clip,phase});self.allocations+=1;
   }
   self.uploads+=1;
  }
  self.last_rev=Some(s.rev);
  Ok(())
 }
 pub(super) fn draw(&mut self,p:&mut g::RenderPass<'_>,q:&g::Queue,eye:Vec3)->usize{
  self.draws=0;
  if self.hidden_qa||self.peers.is_empty(){return 0}
  self.param_values.eye_hdr[..3].copy_from_slice(&eye.to_array());q.write_buffer(&self.params,0,bytemuck::bytes_of(&self.param_values));
  p.set_pipeline(&self.pipe);p.set_bind_group(0,&self.material,&[]);p.set_vertex_buffer(0,self.vb.slice(..));p.set_index_buffer(self.ib.slice(..),g::IndexFormat::Uint32);
  for peer in self.peers.values(){p.set_bind_group(1,&peer.binding,&[]);p.draw_indexed(0..self.body.indices.len()as u32,0,0..1);self.draws+=1;}
  self.draws
 }
 pub(super) fn hidden(&mut self,hide:bool){self.hidden_qa=hide}
 pub(super) fn draw_cctv(&self,p:&mut g::RenderPass<'_>)->usize{
  let Some(c)=self.cctv.as_ref().filter(|_|!self.hidden_qa&&!self.peers.is_empty())else{return 0};
  p.set_pipeline(&c.pipe);p.set_bind_group(0,&c.material,&[]);p.set_vertex_buffer(0,self.vb.slice(..));
  p.set_index_buffer(self.ib.slice(..),g::IndexFormat::Uint32);
  for peer in self.peers.values(){
   p.set_bind_group(1,&peer.binding,&[]);p.draw_indexed(0..self.body.indices.len() as u32,0,0..1);
  }
  self.peers.len()
 }
 pub(super) fn report(&self)->Value{
  json!({"source":"sharedassets1.assets:922","material":"sharedassets1.assets:232","vertices":self.body.vertices.len(),"indices":self.body.indices.len(),"joints":JOINTS,
   "textures":["sharedassets1.assets:661","sharedassets1.assets:420","sharedassets1.assets:525"],"local_peer":self.local,"actor_ids":self.peers.keys().collect::<Vec<_>>(),
   "draws":self.draws,"palette_uploads":self.uploads,"palette_allocations":self.allocations,
   "actors":self.peers.iter().map(|(&id,p)|json!({"peer":id,"pose":p.pose,"clip":p.clip,"phase":p.phase})).collect::<Vec<_>>(),
   "scope":"stock LOD0, GPU vertex skin, approximate local direct lighting with authored albedo/normal/mask; locomotion flags select original clips, no full remote blend/IK/shadow casting"})
 }
}
impl Gpu{
 pub fn init_remote_crew(&mut self,root:&Path)->R<()>{if self.remote_crew.is_none(){let c=RemoteCrew::new(root,self)?;self.remote_crew=Some(c);}Ok(())}
 pub fn sync_remote_crew(&mut self,s:Option<(&Snapshot,u64)>)->R<()>{if let Some(c)=&mut self.remote_crew{c.sync(&self.d,&self.q,s)?}Ok(())}
 pub fn qa_crew_cctv(&mut self)->R<Value>{
  let c=self.crt.as_mut().ok_or("CCTV not enabled")?;
  let crew=self.remote_crew.as_mut().ok_or("no remote crew")?;
  let lights=&self.source_rig.as_ref().ok_or("missing actual light rig")?.1;
  let backup=c.backup_frame(&self.d,&self.q);
  let mut frames=Vec::new();let mut draws=Vec::new();
  for hide in [false,true,false]{
   crew.hidden(hide); c.restore_frame(&self.d,&self.q,&backup);
   c.capture(&self.ship,&self.d,&self.q,lights,Some(crew))?;
   frames.push(c.pixels(&self.d,&self.q)?);draws.push(c.remote_draws);
  }
  if frames[0].len()!=40*45*4 || frames[0]!=frames[2] || draws!=[1,0,1]{
   return Err(format!("CCTV same-frame A/B/A failed: {draws:?}"));
  }
  let changed=frames[0].chunks_exact(4).zip(frames[1].chunks_exact(4)).filter(|(a,b)|a!=b).count();
  if changed<4{return Err("replicated actor not visible inside the source camera frustum".into())}
  Ok(json!({"camera":c.evidence["camera"],"rt":c.evidence["source_rt"],"dimensions":[40,45],
    "actual_body_pixels_changed":changed,"exact_restored":true,"body_draws":draws,"snapshot":crew.report(),
    "scope":"real opaque crew mesh in original CCTV texture; exact previous texture before each pass"}))
 }
 pub fn remote_crew_report(&self)->Value{self.remote_crew.as_ref().map_or(Value::Null,RemoteCrew::report)}
 pub fn hide_remote_crew_for_qa(&mut self,b:bool){if let Some(c)=&mut self.remote_crew{c.hidden(b);}}
}
