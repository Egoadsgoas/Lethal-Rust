//! Native MarchWater profile from the actual ShaderGraph property names.
//! Only the registered shader/material pair is supported. Uses source water/terrain
//! separation as a depth proxy instead of claiming HDRP scene-depth or refraction.
use super::*;
pub(super) const MAT:&str="sharedassets9.assets:14";
const SH:&str="sharedassets3.assets:1244";
pub(super) fn key(root:&Path)->std::path::PathBuf{root.join("assets/march-world-fixture/materials/sharedassets9_assets_14.json")}
pub(super) fn bind(root:&Path,raw:&Value,t:&Value,f:&mut scene::Fixture)->R<()>{
 let origin:[f32;3]=serde_json::from_value(t["world_origin_unity"].clone()).map_err(err)?;
 let mut repaired=0;let materials=raw["instances"].as_array().ok_or("missing March source instances")?;
 for r in &f.records{
  let id=r["renderer_id"].as_str().ok_or("renderer identity missing")?;
  let Some(source)=materials.iter().find(|s|s["renderer_id"]==id) else{continue};
  let Some(ms)=source["materials_by_submesh"].as_array()else{continue};
  let Some(slot)=ms.iter().position(|m|m["material_id"]==MAT)else{continue};
  let m=&ms[slot];
  if m["source_shader_id"]["ref"]!=SH || m["native_render_queue_override"]!=2750 || m["native_material_floats"]["_SurfaceType"]!=1.0 || m["native_material_floats"]["_ZWrite"]!=0.0
     || ms.len()!=1 {return Err("unexpected stock March water shader or slots".into())}
  let (v,s)=span(r)?;let draw=f.draws.get_mut(s.start+slot).ok_or("March water draw missing")?;
  if !draw.fx.premul || draw.fx.additive || draw.tex.is_some() || draw.fx.emission!=[0.;3] || s.len()!=1{return Err("incorrect source March water blending".into())}
  let vs=f.mesh.v.get_mut(v).ok_or("MarchWater source vertices missing")?;
  let plane_y=vs.first().ok_or("no MarchWater surface")?.pos[1];
  if vs.iter().any(|p|(p.pos[1]-plane_y).abs()>0.001){return Err("nonplanar stock March water".into())}
  // The bathymetry sampler uses the same physical x/z and heights used by the
  // Rapier terrain and the original source splats. No data or geometry is repainted.
  for v in vs {v.uv=[(-v.pos[0]-origin[0])/950.,(v.pos[2]-origin[2])/950.];}
  draw.tex=Some(key(root));draw.wh=Some([513,513]);draw.st=[plane_y-origin[1],0.,0.,0.];repaired+=1;
 }
 if repaired!=3{return Err(format!("expected 3 original MarchWater renderers, got {repaired}"))}Ok(())
}
pub(super) struct Surface{pub texture:g::TextureView,pub shallow:[f32;4],pub deep:[f32;4],pub depth:f32}
pub(super) fn profile(root:&Path,d:&g::Device,q:&g::Queue)->R<Surface>{
 let m=src_read(&key(root))?;
 if m["source_id"]!=MAT || m["name"]!="MarchWater"{return Err("MarchWater ID mismatch".into())}
 let props=&m["listed_source_properties"];let property=|group:&str,key:&str|->R<&Value>{props[group].as_array().and_then(|a|a.iter().find(|p|p[0]==key)).map(|p|&p[1]).ok_or("missing stock MarchWater shader property".into())};
 let color=|key:&str|->R<[f32;4]>{let c=property("m_Colors",key)?;let mut v=[0.;4];for (i,k)in ["r","g","b","a"].into_iter().enumerate(){v[i]=c[k].as_f64().filter(|x|(0.0..=1.0).contains(x)).ok_or("bad MarchWater color")? as f32}Ok(v)};
 let shallow=color("Color_6a9a916e2c84442984edc20c082efe79")?;let deep=color("Color_c9a840f2115c4802ba54d713194f761d")?;
 let depth=property("m_Floats","Vector1_6f56a0970372485390c6587863c2374e")?.as_f64().filter(|x|*x<0. && x.is_finite()).ok_or("MarchWater depth coefficient missing")? as f32;
 let raw=std::fs::read(root.join("assets/march-world-fixture/terrain/heights.u16le")).map_err(err)?;
 if raw.len()!=513*513*2{return Err("missing native water floor depth samples".into())}
 let mut rg=Vec::with_capacity(513*513*4);for v in raw.chunks_exact(2){rg.extend_from_slice(&[v[1],v[0],0,255]);}
 let tex=d.create_texture(&g::TextureDescriptor{label:Some("March raw original heightfield for water depth"),size:g::Extent3d{width:513,height:513,depth_or_array_layers:1},
   mip_level_count:1,sample_count:1,dimension:g::TextureDimension::D2,format:g::TextureFormat::Rgba8Unorm,
   usage:g::TextureUsages::TEXTURE_BINDING|g::TextureUsages::COPY_DST,view_formats:&[]});
 q.write_texture(tex.as_image_copy(),&rg,g::TexelCopyBufferLayout{offset:0,bytes_per_row:Some(513*4),rows_per_image:Some(513)},tex.size());
 Ok(Surface{texture:tex.create_view(&Default::default()),shallow,deep,depth})
}
