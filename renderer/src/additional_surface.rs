//! Authentic terrain mesh from original sample grid; native XY amplitudes and three authored splat layers.
//! Absolute positions match the companion Rapier heightfield. No proximity terrain or stand-in surface.
use super::*;
use std::path::PathBuf;
pub(super) fn append(root:&Path,kind:SceneKey,f:&mut scene::Fixture)->R<(PathBuf,[f32;3],u32)>{
 let (n,ct,rt,tr,data,samples,fp,dim,expected)=match kind {
  SceneKey::Vow=>(1025usize,"level6:9509","level6:9998","level6:3026","sharedassets6.assets:110","terrain/level6_9509.u16le",0xcc6e00264e420f91,2048,327),
  SceneKey::Adamance=>(513usize,"level15:7266","level15:7548","level15:3059","sharedassets15.assets:57","terrain/level15_7266.u16le",0x9dd4e8cf409db9a2,4096,421),_=>return Err("not a native grid moon".into())};
 let fpath=root.join(kind.path());let home=fpath.parent().ok_or("missing moon root")?;
 let t=src_read(&home.join("terrain/verified-native.json"))?;
 if f.records.len()!=expected || t["scene"]!=kind.scene()||t["terrain"]!=rt||t["source_tr"]!=tr||t["collider"]!=ct||t["data"]!=data||t["raw_u16_le"]!=samples||t["atlas_file"]!="terrain/source-layer-atlas.png"||t["atlas_native_side"]!=dim||t["resolution"]!=n||t["holes"]!=0||t["denominator"]!=32766||t["raw_layer_count"]!=3{return Err("unmatched original terrain/renderer/atlas data".into())}
 let atlas=home.join("terrain/source-layer-atlas.png");let mut tile=[0.;3];
 for i in 0..3{let l=&t["layers"][i];let w=l["fields"]["m_TileSize"]["x"].as_f64().filter(|x|*x>0.0).ok_or("bad terrain UV pitch")?;if l["slot"]!=i{return Err("incorrect terrain channel order".into())}tile[i]=1000./w as f32;}
 let raw=std::fs::read(home.join(samples)).map_err(err)?;
 if raw.len()!=2*n*n||raw.iter().fold(14695981039346656037u64,|h,v|(h^u64::from(*v)).wrapping_mul(1099511628211))!=fp{return Err("bad source heightfield".into())}
 let org:[f32;3]=serde_json::from_value(t["origin"].clone()).map_err(err)?;let step=1000./(n-1) as f32;let m=n-1;
 let at=|x:usize,z:usize|{let i=2*(z*n+x);org[1]+u16::from_le_bytes([raw[i],raw[i+1]]) as f32*600./32766.};
 let base=f.mesh.v.len() as u32;f.mesh.v.try_reserve_exact(n*n).map_err(err)?;
 for z in 0..n{for x in 0..n{let x0=x.saturating_sub(1);let x1=(x+1).min(m);let z0=z.saturating_sub(1);let z1=(z+1).min(m);
   let dx=(at(x1,z)-at(x0,z))/((x1-x0)as f32*step);let dz=(at(x,z1)-at(x,z0))/((z1-z0)as f32*step);
   let pos=Vec3::new(-org[0]-x as f32*step,at(x,z),org[2]+z as f32*step);
   f.mesh.bounds[0]=f.mesh.bounds[0].min(pos);f.mesh.bounds[1]=f.mesh.bounds[1].max(pos);
   f.mesh.v.push(obj::Vertex{pos:pos.to_array(),n:Vec3::new(dx,1.,-dz).normalize().to_array(),uv:[x as f32/m as f32,z as f32/m as f32]});}}
 let first=f.draws.len();f.mesh.i.try_reserve_exact(m*m*6).map_err(err)?;
 let nn=n as u32;for z0 in (0..m).step_by(64){for x0 in (0..m).step_by(64){let start=f.mesh.i.len() as u32;
 for z in z0..(z0+64).min(m){for x in x0..(x0+64).min(m){let a=base+z as u32*nn+x as u32;f.mesh.i.extend_from_slice(&[a,a+1,a+nn,a+nn,a+1,a+nn+1]);}}
 f.draws.push(super::super::Draw{fx:Default::default(),range:start..f.mesh.i.len() as u32,tex:Some(atlas.clone()),wh:Some([dim,dim]),tint:[1.;4],st:[1.,1.,0.,0.],flat_source:false});}}
 f.records.push(json!({"gpu_vertex_range":[base as usize,f.mesh.v.len()],"gpu_draw_range":[first,f.draws.len()],"renderer_id":rt,"transform_id":tr,"mesh_id":data,"name":t["source_header_name"],"source_vertices":n*n,"source_triangles":m*m*2,"source_heightfield":true}));
 Ok((atlas,tile,dim))
}
