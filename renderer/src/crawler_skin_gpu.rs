use super::{SkinIn,SkinOut,R,ck,Mat4};
use wgpu as g;use g::util::DeviceExt;use std::sync::mpsc;
const WG:&str=r#"
struct Source { p:vec4<f32>, n:vec4<f32>, joints:vec4<u32>, weights:vec4<f32> };
struct ResultPose { p:vec4<f32>, n:vec4<f32> };
@group(0) @binding(0) var<storage,read> vertices:array<Source>;
@group(0) @binding(1) var<storage,read> palette:array<mat4x4<f32>>;
@group(0) @binding(2) var<storage,read_write> poses:array<ResultPose>;
@compute @workgroup_size(64)
fn skin(@builtin(global_invocation_id) id:vec3<u32>){
 let i=id.x;if i>=arrayLength(&vertices){return;}
 let v=vertices[i];var pp=vec4<f32>(0.);var nn=vec4<f32>(0.);
 for(var k=0u;k<4u;k=k+1u){let m=palette[v.joints[k]];let w=v.weights[k];pp+=(m*v.p)*w;nn+=(m*v.n)*w;}
 poses[i].p=pp;poses[i].n=nn;
}"#;
pub(super) struct Skinner{pub(super) adapter:String,d:g::Device,q:g::Queue,pipe:g::ComputePipeline,bg:g::BindGroup,pal:g::Buffer,out:g::Buffer,read:g::Buffer,bytes:u64,count:u32,joints:usize}
impl Skinner{
 pub(super) fn new(v:&[SkinIn])->R<Self>{Self::for_bones(v,24)}
 pub(super) fn for_bones(v:&[SkinIn],joints:usize)->R<Self>{ck((1..=256).contains(&joints)&&!v.is_empty(),"unexpected source rig dimensions")?;let inst=g::Instance::new(&g::InstanceDescriptor{backends:g::Backends::VULKAN|g::Backends::DX12,..Default::default()});
 let adapter=pollster::block_on(inst.request_adapter(&g::RequestAdapterOptions::default())).map_err(|e|e.to_string())?;
 let info=adapter.get_info();let(d,q)=pollster::block_on(adapter.request_device(&g::DeviceDescriptor{label:Some("Crawler local GPU skin test"),required_features:g::Features::empty(),required_limits:g::Limits::downlevel_defaults().using_resolution(adapter.limits()),memory_hints:g::MemoryHints::MemoryUsage,trace:g::Trace::Off})).map_err(|e|e.to_string())?;
 let source=d.create_buffer_init(&g::util::BufferInitDescriptor{label:Some("original Crawler skin streams"),contents:bytemuck::cast_slice(v),usage:g::BufferUsages::STORAGE});let b=|label,size,usage|d.create_buffer(&g::BufferDescriptor{label:Some(label),size,usage,mapped_at_creation:false});let bytes=(v.len()*std::mem::size_of::<SkinOut>())as u64;
 let pal=b("source joint palette",joints as u64*64,g::BufferUsages::STORAGE|g::BufferUsages::COPY_DST);let out=b("posed source vertices",bytes,g::BufferUsages::STORAGE|g::BufferUsages::COPY_SRC);let read=b("private QA readback",bytes,g::BufferUsages::MAP_READ|g::BufferUsages::COPY_DST);
 let shader=d.create_shader_module(g::ShaderModuleDescriptor{label:Some("original indexed skin evaluation"),source:g::ShaderSource::Wgsl(WG.into())});
 let pipe=d.create_compute_pipeline(&g::ComputePipelineDescriptor{label:Some("native Crawler four-weight skinning"),layout:None,module:&shader,entry_point:Some("skin"),compilation_options:Default::default(),cache:None});
 let bg=d.create_bind_group(&g::BindGroupDescriptor{label:None,layout:&pipe.get_bind_group_layout(0),entries:&[g::BindGroupEntry{binding:0,resource:source.as_entire_binding()},g::BindGroupEntry{binding:1,resource:pal.as_entire_binding()},g::BindGroupEntry{binding:2,resource:out.as_entire_binding()}]});
 Ok(Self{adapter:format!("{} / {:?}",info.name,info.backend),d,q,pipe,bg,pal,out,read,bytes,count:v.len()as u32,joints})}
 pub(super) fn run(&self,m:&[Mat4],v:&[SkinIn])->R<Vec<SkinOut>>{ck(m.len()==self.joints&&v.len()==self.count as usize,"mismatched source palette")?;let matrices:Vec<_>=m.iter().map(|x|x.to_cols_array()).collect();self.q.write_buffer(&self.pal,0,bytemuck::cast_slice(&matrices));let mut cmd=self.d.create_command_encoder(&Default::default());{let mut p=cmd.begin_compute_pass(&Default::default());p.set_pipeline(&self.pipe);p.set_bind_group(0,&self.bg,&[]);p.dispatch_workgroups(self.count.div_ceil(64),1,1);}cmd.copy_buffer_to_buffer(&self.out,0,&self.read,0,self.bytes);self.q.submit(Some(cmd.finish()));let section=self.read.slice(..);let(tx,rx)=mpsc::channel();section.map_async(g::MapMode::Read,move |x|{let _=tx.send(x);});self.d.poll(g::PollType::Wait).map_err(|e|e.to_string())?;rx.recv().map_err(|e|e.to_string())?.map_err(|e|e.to_string())?;let range=section.get_mapped_range();let o=bytemuck::cast_slice::<u8,SkinOut>(&range).to_vec();drop(range);self.read.unmap();Ok(o)}
}
