//! Source-backed solid colour HDRP materials with AG normals and packed M/AO on the drawworld worker.
use super::*;use std::path::PathBuf;
pub(super) struct Rock{pub key:PathBuf, n:PathBuf, m:PathBuf,pub values:[f32;6],pub sections:usize}
impl Rock {
 pub(super) fn admit(base:&Path, raw:&Value, f:&mut scene::Fixture)->R<Option<Self>> {
  let mut rock=None;let src=raw["instances"].as_array().ok_or("no source renderers")?;
  let by_id:std::collections::BTreeMap<_,_>=src.iter().filter_map(|p|Some((p["renderer_id"].as_str()?,p))).collect();
  for rec in &f.records {
   let Some(draw_slots)=rec["submeshes"].as_array() else{continue};
   let has=rec["renderer_id"].as_str().and_then(|id|by_id.get(id)).and_then(|z|z["materials_by_submesh"].as_array());
   let Some(slots)=has else{continue};let begin=rec["gpu_draw_range"][0].as_u64().ok_or("invalid material span")? as usize;
   for (i,rr) in draw_slots.iter().enumerate(){let ix=rr["slot"].as_u64().ok_or("bad original submesh slot")? as usize;let Some(mat)=slots.get(ix)else{continue};
    if mat["material_id"]!="sharedassets5.assets:4"{continue}
    // This verified group is HDRP/Lit, opaque/dielectric, no diffuse map, common UV0.
    let fs=&mat["native_material_floats"];let maps=&mat["source_maps_by_original_property"];
    if mat["source_shader_id"]["ref"]!="globalgamemanagers.assets:156" || mat["texture_id"]!=Value::Null || fs["_UVBase"].as_f64()!=Some(0.)||fs["_SurfaceType"].as_f64()!=Some(0.)||fs["_NormalMapSpace"].as_f64()!=Some(0.) {continue}
    let num=|k:&str|fs[k].as_f64().filter(|v|v.is_finite()).map(|v|v as f32).ok_or("missing stock Lit scalar");
    let path=|k:&str,src:&str,file:&str|->R<PathBuf>{let v=&maps[k];
       if v["source"]["source_id"]!=src || v["source"]["png"]!=file || v["source"]["native_width"]!=512 || v["source"]["native_height"]!=512
        || v["source_uv_scale"]["x"].as_f64()!=Some(1.) || v["source_uv_scale"]["y"].as_f64()!=Some(1.)
        || v["source_uv_offset"]["x"].as_f64()!=Some(0.) || v["source_uv_offset"]["y"].as_f64()!=Some(0.){return Err("normal/mask source binding changed".into())}
       Ok(base.join(file))};
    if rock.is_none(){let n=path("_NormalMap","sharedassets3.assets:598","textures/sharedassets3_assets_598.png")?;
     let m=path("_MaskMap","sharedassets5.assets:8","textures/sharedassets5_assets_8.png")?;
     let values=[num("_NormalScale")?,num("_MetallicRemapMin")?,num("_MetallicRemapMax")?,num("_AORemapMin")?,num("_AORemapMax")?,num("_SmoothnessRemapMax")?];
     rock=Some(Rock{key:base.join("materials/sharedassets5_assets_4.json"),n,m,values,sections:0});}
    let k=rock.as_mut().unwrap();let draw=f.draws.get_mut(begin+i).ok_or("material span exceeds draw list")?;
    if draw.tex.is_some(){return Err("untextured original unexpectedly has base texture".into())}
    draw.tex=Some(k.key.clone());k.sections+=1;
   }
  }Ok(rock)
 }
 pub(super) fn surface(&self)->R<(u32,u32,Vec<u8>)>{
  let (wn,hn,n)=load_png(&self.n)?;let(wm,hm,m)=load_png(&self.m)?;
  if (wn,hn,wm,hm)!=(512,512,512,512){return Err("native normal/mask changed size".into())}
  let gamma:[u8;256]=std::array::from_fn(|i|{let a=i as f32/255.;let c=if a<=0.0031308{12.92*a}else{1.055*a.powf(1./2.4)-0.055};(c*255.).round().clamp(0.,255.)as u8});
  let mut pix=Vec::with_capacity(n.len());
  for (np,mp) in n.chunks_exact(4).zip(m.chunks_exact(4)){
   if np[0]!=255 || mp[3]!=255{return Err("expected DXT5 AG normal and opaque alpha smoothness mask".into())}
   pix.extend_from_slice(&[gamma[np[3]as usize],gamma[np[1]as usize],gamma[mp[0]as usize],mp[1]]);
  }Ok((wn,hn,pix))
 }
}
