//! Level9 terrain uses its original 513² height samples and three source TerrainLayers.
//! Terrain vertices come from the same grid/diagonal as native level9:6759 collision.
//! This is source diffuse splatting, not a claim of HDRP/foliage/normal-map parity.
use super::*;
use std::path::PathBuf;
const SPAN:f32=950.;
fn fixture(root:&Path)->PathBuf{root.join("assets/march-world-fixture")}
fn terrain_meta(root:&Path)->R<Value>{src_read(&fixture(root).join("terrain/manifest.json"))}
pub(super) fn atlas_key(root:&Path)->PathBuf{fixture(root).join("terrain/manifest.json")}
pub(super) fn append(root:&Path, f:&mut scene::Fixture)->R<()>{
 let typed=src_read(&fixture(root).join("manifest.json"))?;
 if typed["typed_selectable_level"]["source_id"]!="sharedassets3.assets:34536" || typed["source_scene"]!="level9"
    || f.records.len()!=178 || f.records.iter().any(|r|!r["renderer_id"].as_str().is_some_and(|k|k.starts_with("level9:"))){return Err("unbound March geometry".into())}
 let t=terrain_meta(root)?;let h=&t["heightfield"];
 if t["source_native_terrain_component"]!="level9:7069" || t["source_native_collider_component"]!="level9:6759"
    || h["resolution_x_z"]!=json!([513,513]) || h["normalization_denominator_proven_against_all_native_patch_ranges"]!=32766
    || h["native_bounds_width_depth_m"]!=json!([950.,950.]) || h["source_hole_arrays"]["m_Holes"]!=0{return Err("wrong level9 terrain layout".into())}
 march_water::bind(root,&typed,&t,f)?;
 let origin:[f32;3]=serde_json::from_value(t["world_origin_unity"].clone()).map_err(err)?;
 let bytes=std::fs::read(fixture(root).join("terrain/heights.u16le")).map_err(err)?;
 if bytes.len()!=513*513*2 || bytes.iter().fold(14695981039346656037u64,|s,b|(s^*b as u64).wrapping_mul(1099511628211))!=0x19b564f82d97bbe0{return Err("invalid March native height rows".into())}
 let height=|x:usize,z:usize|{let i=2*(z*513+x);origin[1]+u16::from_le_bytes([bytes[i],bytes[i+1]]) as f32*600./32766.};
 let step=SPAN/512.;let base=f.mesh.v.len() as u32;f.mesh.v.reserve(513*513);
 for z in 0..513_usize{for x in 0..513_usize{
    let lx=x.saturating_sub(1);let rx=(x+1).min(512);let lz=z.saturating_sub(1);let rz=(z+1).min(512);
    let dx=(height(rx,z)-height(lx,z))/((rx-lx)as f32*step);let dz=(height(x,rz)-height(x,lz))/((rz-lz)as f32*step);
    let pos=Vec3::new(-origin[0]-x as f32*step,height(x,z),origin[2]+z as f32*step);
    f.mesh.bounds[0]=f.mesh.bounds[0].min(pos);f.mesh.bounds[1]=f.mesh.bounds[1].max(pos);
    f.mesh.v.push(obj::Vertex{pos:pos.to_array(),n:Vec3::new(dx,1.,-dz).normalize().to_array(),uv:[x as f32/512.,z as f32/512.]});
 }}
 let first=f.draws.len();f.mesh.i.reserve(512*512*6);let atlas=atlas_key(root);
 // Independent tile ranges allow the camera to reject distant/offscreen geometry.
 for tz in 0..8u32{for tx in 0..8u32{let start=f.mesh.i.len() as u32;
    for z in tz*64..(tz+1)*64{for x in tx*64..(tx+1)*64{let a=base+z*513+x;
      f.mesh.i.extend_from_slice(&[a,a+1,a+513,a+513,a+1,a+514]);}}
    f.draws.push(super::super::Draw{fx:Default::default(),range:start..f.mesh.i.len() as u32,tex:Some(atlas.clone()),wh:Some([2048,2048]),tint:[1.;4],st:[1.,1.,0.,0.],flat_source:false});
 }}
 f.records.push(json!({"gpu_vertex_range":[base as usize,f.mesh.v.len()],"gpu_draw_range":[first,f.draws.len()],"renderer_id":"level9:7069","transform_id":"level9:3979","mesh_id":"sharedassets9.assets:56","name":"MarchTerrainNew","source_vertices":513*513,"source_triangles":512*512*2,"source_heightfield":true}));
 Ok(())
}
pub(super) fn atlas(root:&Path)->R<(u32,u32,Vec<u8>,[f32;3],[f32;3])>{
 let t=terrain_meta(root)?;let layers=t["splat_layers"].as_array().filter(|a|a.len()==3).ok_or("missing March terrain layers")?;
 let mut raw=vec![0u8;2048*2048*4];let mut tile=[0.;3]; let mut tint=[0.;3];let prefix=fixture(root);
 let lut:[u8;256]=std::array::from_fn(|k|{let l=k as f32/255.;let s=if l<=0.0031308{12.92*l}else{1.055*l.powf(1./2.4)-0.055};(s*255.).round() as u8});
 for i in 0..4{let (w,h,b)=if i<3{
   let a=&layers[i];let fld=&a["fields"];let tex=&a["textures"]["m_DiffuseTexture"];
   let rel=tex["png"].as_str().ok_or("missing original March diffuse texture")?;
   if !rel.starts_with("textures/") || !Path::new(rel).components().all(|c|matches!(c,std::path::Component::Normal(_)))
     || a["control_channel_index"]!=i as u64 || fld["m_TileOffset"]["x"]!=0.0 || fld["m_TileOffset"]["y"]!=0.0 || fld["m_TileSize"]["x"]!=fld["m_TileSize"]["y"]
     || fld["m_DiffuseRemapMin"]["x"]!=0.0 || fld["m_DiffuseRemapMax"]["x"]!=fld["m_DiffuseRemapMax"]["y"] || fld["m_DiffuseRemapMax"]["x"]!=fld["m_DiffuseRemapMax"]["z"] {return Err("unsupported March TerrainLayer layout".into());}
   tile[i]=SPAN/fld["m_TileSize"]["x"].as_f64().filter(|v|*v>0.).ok_or("invalid March tile size")? as f32;
   tint[i]=fld["m_DiffuseRemapMax"]["x"].as_f64().ok_or("invalid March diffuse remap")? as f32;
   load_png(&prefix.join(rel))?
 }else{
   let ctrl=std::fs::read(prefix.join("terrain/control-rgba8-mips.bin")).map_err(err)?;
   if ctrl.len()!=1398100 || t["splat_control_maps"].as_array().is_none_or(|a|a.len()!=1) || t["splat_control_maps"][0]["proven_unused_fourth_channel"]!=true{return Err("invalid March control map mips".into())}
   // Native weights are linear, bottom-up. Encode to sRGB for the shared SRGB atlas.
   let mut b=vec![255;512*512*4];for y in 0..512{for x in 0..512{let si=((511-y)*512+x)*4;let di=(y*512+x)*4;for c in 0..3{b[di+c]=lut[ctrl[si+c] as usize];}}}(512,512,b)
 };
 if !matches!(w,512|1024)||h!=w || b.len()!=w as usize*h as usize*4{return Err("unexpected March terrain layer dimensions".into())}
 let ox=(i%2)*1024;let oy=(i/2)*1024;
 for y in 0..1024{for x in 0..1024{let si=((y*h as usize/1024)*w as usize+x*w as usize/1024)*4;let di=((oy+y)*2048+ox+x)*4;raw[di..di+4].copy_from_slice(&b[si..si+4]);}}
 }
 Ok((2048,2048,raw,tile,tint))
}
#[cfg(test)]mod tests{use super::*;#[test]fn original_march_cpu_mesh_and_splat(){
 let p=Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
 let mut f=scene::load_fixture(&fixture(p).join("manifest.json"),Path::new(""),true,false).unwrap();let old=f.mesh.i.len();
 append(p,&mut f).unwrap();assert_eq!(f.records.len(),179);assert_eq!(f.mesh.i.len()-old,512*512*6);
 let (w,h,b,t,c)=atlas(p).unwrap();assert_eq!(b.len(),(w*h*4) as usize);assert_eq!(t[0],950./7.);assert!((c[2]-0.8207547).abs()<1e-6);
}}

pub(super) fn atlas_pbr(root:&Path)->R<(u32,u32,Vec<u8>,[f32;3],[f32;3])>{
 let t=terrain_meta(root)?;let ls=t["splat_layers"].as_array().filter(|l|l.len()==3).ok_or("missing source TerrainLayers")?;
 let base=fixture(root);let mut image=vec![255u8;2048*2048*4];let(mut tile,mut tint)=([0.;3],[0.;3]);
 let srgb:[u8;256]=std::array::from_fn(|k|{let l=k as f32/255.;let s=if l<=0.0031308{12.92*l}else{1.055*l.powf(1./2.4)-0.055};(s*255.).round()as u8});
 let mut put=|ox:usize,oy:usize,w:usize,b:&[u8]|{for y in 0..w{let a=4*((y+oy)*2048+ox);image[a..a+4*w].copy_from_slice(&b[y*4*w..(y+1)*4*w]);}};
 let offs=[(0,0),(1024,0),(1536,0)];let norm=[(1536,512),(0,1024),(512,1024)];let gids=["sharedassets9.assets:24","sharedassets9.assets:26","sharedassets9.assets:17"];let nids=["sharedassets1.assets:558","sharedassets1.assets:757","sharedassets5.assets:5"];
 let texture=|v:&Value,id:&str,size:u32|->R<Vec<u8>>{if v["source_pointer"]["ref"]!=id{return Err(format!("wrong source terrain map {id}"))};let p=v["png"].as_str().ok_or("missing terrain file")?;
 if !p.starts_with("textures/")||Path::new(p).components().any(|x|!matches!(x,std::path::Component::Normal(_))){return Err("invalid terrain texture path".into());}
 let(w,h,buf)=load_png(&base.join(p))?;if (w,h)!=(size,size){return Err("source terrain size differs".into())}Ok(buf)};
 for i in 0..3{
  let props=&ls[i]["fields"];let tx=&ls[i]["textures"];let expected=[1.52,3.76,2.];let n=props["m_NormalScale"].as_f64().ok_or("normal scale")? as f32;
  if(n-expected[i]).abs()>0.0001||tx["m_NormalMapTexture"]["texture_format_enum"]!=12||tx["m_NormalMapTexture"]["native_color_space_enum"]!=0{return Err("unverified AG tangent normal".into())}
  let v=if i==0{1024u32}else{512};let b=texture(&tx["m_DiffuseTexture"],gids[i],v)?;put(offs[i].0,offs[i].1,v as usize,&b);
  let mut b=texture(&tx["m_NormalMapTexture"],nids[i],512)?;for a in b.chunks_exact_mut(4){let x=a[3];let y=a[1];a.copy_from_slice(&[srgb[x as usize],srgb[y as usize],255,255]);}put(norm[i].0,norm[i].1,512,&b);
  tile[i]=950./props["m_TileSize"]["x"].as_f64().ok_or("source tile")? as f32;tint[i]=props["m_DiffuseRemapMax"]["x"].as_f64().ok_or("source tint")? as f32;
 }
 let mut mask=texture(&ls[2]["textures"]["m_MaskMapTexture"],"sharedassets5.assets:7",512)?;
 for a in mask.chunks_exact_mut(4){let smooth=a[3];a.copy_from_slice(&[srgb[smooth as usize],255,255,255]);}put(0,1536,512,&mask);
 let ctrl=std::fs::read(base.join("terrain/control-rgba8-mips.bin")).map_err(err)?;if ctrl.len()!=1398100{return Err("invalid March control data".into())}
 let mut c=vec![255u8;512*512*4];for y in 0..512usize{for x in 0..512usize{let j=4*(512*y+x);let k=4*(512*(511-y)+x);for ch in 0..3{c[j+ch]=srgb[ctrl[k+ch]as usize];}}}put(1024,512,512,&c);
 // 16 azimuthal horizon sectors evaluated against the native terrain triangles on a
 // 128x128 grid. Precomputed in arrival worker once; two linearly interpolated texture
 // samples per frame in the BRDF, rather than 96+ height loads per terrain pixel.
 let heights=std::fs::read(base.join("terrain/heights.u16le")).map_err(err)?;if heights.len()!=513*513*2{return Err("source heightfield length".into())}
 let hs:Vec<f32>=heights.chunks_exact(2).map(|b|u16::from_le_bytes([b[0],b[1]])as f32*600./32766.).collect();
 let height=|x:f32,z:f32|->f32{let i=(x.floor()as usize).min(511);let j=(z.floor()as usize).min(511);let(u,v)=(x-i as f32,z-j as f32);let idx=j*513+i;let(b,c)=(hs[idx+1],hs[idx+513]);if u+v<=1.{let a=hs[idx];a+u*(b-a)+v*(c-a)}else{let d=hs[idx+514];d+(1.-u)*(c-d)+(1.-v)*(b-d)}};
 let distances=[1.,2.,3.,4.,6.,8.,10.,12.,16.,20.,24.,32.,44.,60.,80.,104.,144.,192.,256.,328.,410.,512.];
 for k in 0..16{let phi=k as f32*std::f32::consts::TAU/16.;let (vz,vx)=phi.sin_cos();let mut a=vec![255u8;128*128*4];
  for j in 0..128{for i in 0..128{let(x,z)=(i as f32*512./127.,j as f32*512./127.);let y=height(x,z);let mut slope=0f32;
   for step in distances{let(xx,zz)=(x+vx*step,z+vz*step);if !(0.0..=512.).contains(&xx)||!(0.0..=512.).contains(&zz){break}
    slope=slope.max((height(xx,zz)-y)/(step*1.85546875));}
   let sine=slope/(1.+slope*slope).sqrt();let level=(sine.clamp(0.,1.)*255.).round()as usize;let q=(j*128+i)*4;a[q]=srgb[level];a[q+1]=srgb[level];a[q+2]=srgb[level];
  }}put(1024+128*(k%4),1024+128*(k/4),128,&a);
 }
 Ok((2048,2048,image,tile,tint))
}
