//! Static depth map for the verified Factory StartRoom source spotlight.
//! Exact serialized per-renderer cast/receive flags, with the existing visible
//! static near-LOD and alpha-tested material subset. No dynamic caster emulation.
use super::*;
use glam::{Mat4,Vec3};
use wgpu::util::DeviceExt;

#[repr(C)] #[derive(Clone,Copy,bytemuck::Pod,bytemuck::Zeroable)]
struct Uniform { vp:[f32;16], config:[f32;4], bias:[f32;4] }
pub(in crate::client_graphics) struct FactoryShadow {
    pub reader:g::BindGroup, writer:g::BindGroup, depth:g::TextureView,
    pipe:g::RenderPipeline, vp:Mat4, ub:g::Buffer, pub passes:u64, pub sections:u64,
    pub settings:Value, can_cast:Vec<bool>,
}
fn scalar(v:&Value)->R<f32>{
    v.as_f64().filter(|v|v.is_finite()).map(|v|v as f32).ok_or("missing source spotlight shadow scalar".into())
}
impl FactoryShadow {
 pub(in crate::client_graphics) fn load(root:&Path,d:&g::Device,material:&g::BindGroupLayout,reader_layout:&g::BindGroupLayout,lamp:&StartLamp,world:&World)->R<Option<Self>> {
    // Reuse the native and HD metadata already validated for this exact instance.
    let l=&lamp.native_shadow_params;let hd=&lamp.hd_shadow_params;
    if l["m_Shadows"]["m_Type"]!=1 || hd["m_UseRayTracedShadows"]!=0 || hd["m_UseScreenSpaceShadows"]!=0 {return Ok(None)}
    // The small read-only metadata table came from all unique MeshRenderer records for this floor.
    let flags=super::super::src_read(&root.join("assets/private-factory-fixtures/seed139-static-shadow-flags.json"))?;
    let rows=|key:&str|->R<Vec<u64>> {
        let a=flags[key].as_array().ok_or("missing Factory shadow renderer flags")?;
        let ids=a.iter().map(|x| x.as_u64().filter(|n|*n>0).ok_or("invalid renderer id".to_owned())).collect::<R<Vec<_>>>()?;
        if ids.windows(2).any(|w|w[0]>=w[1]){return Err("non-unique or unsorted renderer shadow flags".into())}; Ok(ids)
    };
    let casters=rows("cast")?;let others=rows("noCast")?;
    if flags["schema"]!=1 || flags["mapSeed"]!=139 || flags["templates"]!=17 || flags["source"]!="sharedassets3.assets"
        || flags["receivers"]!=1429 || casters.len()+others.len()!=1429 || others.iter().any(|n|casters.binary_search(n).is_ok()) {
        return Err("wrong or incomplete source renderer shadow table".into())
    }
    let mut clone_renderers=std::collections::BTreeMap::<String,bool>::new();
    #[cfg(feature="factory-postgen")]
    if lre_original_ship_walk::factory_postgen_requested()?{
        let clones=super::super::src_read(&root.join("assets/private-factory-clone-qa/manifest.json"))?;
        for(key,val)in clones["cast_flags"].as_object().ok_or("no serialized clone shadow flags")?{
            let k=val.as_u64().filter(|n|*n<=1).ok_or("unsupported clone caster flag")?;clone_renderers.insert(key.clone(),k!=0);
        }
    }
    let can_cast=world.draw_owner.iter().map(|s|->R<bool>{
        if let Some(&v)=clone_renderers.get(s){return Ok(v)}
        let id=s.strip_prefix("sharedassets3.assets:").and_then(|n|n.parse::<u64>().ok()).ok_or("unexpected Factory renderer key")?;
        if casters.binary_search(&id).is_ok(){Ok(true)}else if others.binary_search(&id).is_ok(){Ok(false)}else{Err("unverified Factory shadow renderer".into())}
    }).collect::<R<Vec<_>>>()?;
    let denied=can_cast.iter().filter(|&&v|!v).count();
    let source=super::super::src_read(&root.join("assets/original-ship-lighting.json"))?;
    let atlas=&source["hdrp_pipeline"]["shadows"];
    if atlas["punctualLightShadowAtlas"]["shadowAtlasDepthBits"]!=16{return Ok(None)}
    let sr=&hd["m_ShadowResolution"];let size=if sr["m_UseOverride"]==1||sr["m_UseOverride"]==true {sr["m_Override"].as_u64()}
        else {sr["m_Level"].as_u64().filter(|n|*n<4).and_then(|n|atlas["shadowResolutionPunctual"]["m_Values"][n as usize].as_u64())}
        .ok_or("unresolved source shadow quality tier")?;
    if !(64..=2048).contains(&size)||!size.is_power_of_two(){return Err("invalid original Factory spot depth size".into())}
    let size=size as u32;
    let range=scalar(&l["m_Range"])?;let near=scalar(&hd["m_ShadowNearPlane"])?;let angle=scalar(&l["m_SpotAngle"])?;
    let dim=scalar(&hd["m_ShadowDimmer"])?*scalar(&l["m_Shadows"]["m_Strength"])?;
    let norm=scalar(&hd["m_NormalBias"])?;let slope=scalar(&hd["m_SlopeBias"])?;
    if near<=0.||near>=range||!(1.0..179.0).contains(&angle)||!(0.0..=1.0).contains(&dim)||norm<0.||slope<0. {return Err("invalid original Factory shadow camera".into())}
    // Same reflected world basis and position as the registered active lighting rig.
    let b=lamp.lit.data[0];let pos=Vec3::from_slice(&b.pos_range);let dir=Vec3::from_slice(&b.dir_outer);
    let up=if dir.dot(Vec3::Y).abs()>0.98{Vec3::Z}else{Vec3::Y};
    let vp=Mat4::perspective_rh(angle.to_radians(),1.,near,range)*Mat4::look_at_rh(pos,pos+dir,up);
    if !vp.is_finite(){return Err("invalid projected Factory source lamp".into())}
    // Lane 1 is Factory; the ship's existing lane remains 0. See spot_reader.wgsl.
    let data=Uniform{vp:vp.to_cols_array(),config:[1.,0.,dim,1.],bias:[norm,2.*(angle.to_radians()*0.5).tan()/size as f32,0.,0.]};
    let ub=d.create_buffer_init(&g::util::BufferInitDescriptor{label:Some("Factory StartRoom source spot matrix"),contents:bytemuck::bytes_of(&data),usage:g::BufferUsages::UNIFORM|g::BufferUsages::COPY_DST});
    let tex=d.create_texture(&g::TextureDescriptor{
        label:Some("Factory StartRoom independent source shadow depth"),size:g::Extent3d{width:size,height:size,depth_or_array_layers:1},
        mip_level_count:1,sample_count:1,dimension:g::TextureDimension::D2,format:g::TextureFormat::Depth16Unorm,
        usage:g::TextureUsages::TEXTURE_BINDING|g::TextureUsages::RENDER_ATTACHMENT,view_formats:&[],
    });
    let depth=tex.create_view(&Default::default());
    let cmp=d.create_sampler(&g::SamplerDescriptor{label:Some("Factory source hard comparison"),compare:Some(g::CompareFunction::LessEqual),..Default::default()});
    let writer_layout=d.create_bind_group_layout(&g::BindGroupLayoutDescriptor{label:None,entries:&[g::BindGroupLayoutEntry{
        binding:0,visibility:g::ShaderStages::VERTEX_FRAGMENT,
        ty:g::BindingType::Buffer{ty:g::BufferBindingType::Uniform,has_dynamic_offset:false,min_binding_size:None},count:None}]});
    let reader=d.create_bind_group(&g::BindGroupDescriptor{label:None,layout:reader_layout,entries:&[
        g::BindGroupEntry{binding:0,resource:ub.as_entire_binding()},g::BindGroupEntry{binding:1,resource:g::BindingResource::TextureView(&depth)},
        g::BindGroupEntry{binding:2,resource:g::BindingResource::Sampler(&cmp)}]});
    let writer=d.create_bind_group(&g::BindGroupDescriptor{label:None,layout:&writer_layout,entries:&[g::BindGroupEntry{binding:0,resource:ub.as_entire_binding()}]});
    let layout=d.create_pipeline_layout(&g::PipelineLayoutDescriptor{label:None,bind_group_layouts:&[material,&writer_layout],push_constant_ranges:&[]});
    let shader=d.create_shader_module(g::ShaderModuleDescriptor{label:Some("Factory static alpha-test shadow caster"),source:g::ShaderSource::Wgsl(include_str!("spot_depth.wgsl").into())});
    let attrs=g::vertex_attr_array![0=>Float32x3,1=>Float32x3,2=>Float32x2];
    let pipe=d.create_render_pipeline(&g::RenderPipelineDescriptor{
        label:Some("Factory native shadow raster"),layout:Some(&layout),vertex:g::VertexState{module:&shader,entry_point:Some("vs"),compilation_options:Default::default(),buffers:&[g::VertexBufferLayout{array_stride:std::mem::size_of::<crate::obj::Vertex>() as u64,step_mode:g::VertexStepMode::Vertex,attributes:&attrs}]},
        fragment:Some(g::FragmentState{module:&shader,entry_point:Some("fs"),compilation_options:Default::default(),targets:&[]}),
        primitive:g::PrimitiveState{cull_mode:Some(g::Face::Back),..Default::default()},
        depth_stencil:Some(g::DepthStencilState{format:g::TextureFormat::Depth16Unorm,depth_write_enabled:true,depth_compare:g::CompareFunction::Less,stencil:Default::default(),bias:g::DepthBiasState{constant:0,slope_scale:slope,clamp:0.}}),
        multisample:Default::default(),multiview:None,cache:None,
    });
    Ok(Some(Self{reader,writer,depth,pipe,vp,ub,can_cast,passes:0,sections:0,settings:json!({
        "source":"sharedassets3.assets:32646","type":"hard spot","depth_bits":16,"size":size,
        "near":near,"range":range,"angle_deg":angle,"normal_bias":norm,"slope_bias":slope,"dim":dim,
        "caster_policy":"serialized cast/receive flags on admitted static opaque/alpha-tested render sections; no far/shadow-only LOD emulation",
        "serialized_mesh_renderers":1429,"serialized_cast_on":casters.len(),"serialized_cast_off":others.len(),
        "serialized_receive_on":1429,"world_sections_forbidden_to_cast":denied,"static_depth_bytes":2u64*u64::from(size)*u64::from(size),
        "scope":"native static depth approximation; not full HDRP shadow fidelity; no animated actors, moving doors or props as casters"
    })}))
 }
 pub(in crate::client_graphics) fn raster_static(&mut self,enc:&mut g::CommandEncoder,w:&World) {
    // This scene is immutable once admitted. Do not rebuild the shadow map
    // on every player-camera change; unload this object with its floor.
    if self.passes!=0{return}
    let mut r=enc.begin_render_pass(&g::RenderPassDescriptor{
        label:Some("Factory original static meshes: source spotlight shadow map"),
        depth_stencil_attachment:Some(g::RenderPassDepthStencilAttachment{view:&self.depth,depth_ops:Some(g::Operations{load:g::LoadOp::Clear(1.),store:g::StoreOp::Store}),stencil_ops:None}),
        ..Default::default()
    });
    r.set_pipeline(&self.pipe);r.set_vertex_buffer(0,w.vb.slice(..));r.set_index_buffer(w.ib.slice(..),g::IndexFormat::Uint32);r.set_bind_group(1,&self.writer,&[]);
    let mut previous=None;
    for (i,((range,blend,bounds),&group)) in w.draws.iter().zip(&w.groups_for).enumerate() {
        if !self.can_cast[i]||*blend!=0||w.draw_hidden[i]||outside_frustum(self.vp,*bounds){continue}
        if previous!=Some(group){r.set_bind_group(0,&w.groups[group],&[]);previous=Some(group);}
        r.draw_indexed(range.clone(),0,0..1);self.sections+=1;
    }
    self.passes+=1;
 }
 pub(in crate::client_graphics) fn receipt(&self)->Value { json!({"source_projection":self.settings,"depth_passes":self.passes,"cast_sections":self.sections}) }
 #[cfg(feature="factory-source-qa")]
 pub(in crate::client_graphics) fn sample_enabled(&self,q:&g::Queue,enabled:bool){q.write_buffer(&self.ub,64,bytemuck::bytes_of(&f32::from(enabled)))}
}