//! Both native skinned arms of the Gordion counter; the pose is the one the authoritative sensors used.
use super::*;
use std::io::{Cursor,Read};
use lre_original_ship_walk::CompanyDeskFrame;
fn get<const N:usize>(r:&mut Cursor<&[u8]>)->R<[u8;N]>{let mut a=[0;N];r.read_exact(&mut a).map_err(|e|e.to_string())?;Ok(a)}
fn f(r:&mut Cursor<&[u8]>)->R<f32>{Ok(f32::from_le_bytes(get(r)?))}
struct Vertex{p:Vec3,n:Vec3,uv:[f32;2],j:[u8;4],weight:[f32;4]}
pub(super) struct Visual{verts:Vec<Vertex>,vstart:usize,base:usize,last:Option<(u64,u64,u16)>}
pub(super) fn texture(root:&Path)->R<(u32,u32,Vec<u8>)>{
 let b=lre_original_ship_walk::prepared_input::read_prepared(root,Path::new("renderer/jeb-data/material18-skin.rgba"),128*21*4+8)?;
 if b.len()!=128*21*4+8||u32::from_le_bytes(b[0..4].try_into().unwrap())!=128||u32::from_le_bytes(b[4..8].try_into().unwrap())!=21{return Err("invalid prepared Company texture dimensions".into())}
 Ok((128,21,b[8..].to_vec()))
}
impl Visual{
 pub(super) fn attach(root:&Path,mesh:&mut obj::Mesh,draws:&mut Vec<crate::Draw>,owners:&mut Vec<String>)->R<Self>{
 let bytes=lre_original_ship_walk::prepared_input::read_prepared(root,Path::new("renderer/jeb-data/mesh60.bin"),524288)?;
 let mut r=Cursor::new(bytes.as_slice());if get::<4>(&mut r)?!=*b"JM60"{return Err("invalid company mesh source".into())}
 let sizes=[u32::from_le_bytes(get(&mut r)?),u32::from_le_bytes(get(&mut r)?),u32::from_le_bytes(get(&mut r)?)];if sizes!=[1061,417,368]{return Err(format!("bad source count {sizes:?}"))}
 let mut v=vec![];for _ in 0..1061{let p=Vec3::new(f(&mut r)?,f(&mut r)?,f(&mut r)?);let n=Vec3::new(f(&mut r)?,f(&mut r)?,f(&mut r)?);let uv=[f(&mut r)?,1.-f(&mut r)?];let j=get(&mut r)?;let w=[f(&mut r)?,f(&mut r)?,f(&mut r)?,f(&mut r)?];if !p.is_finite()||!n.is_finite()||uv.iter().any(|a|!a.is_finite())||j.iter().any(|&a|a>=4)||w.iter().any(|a|!a.is_finite()||*a<0.)||(w.iter().sum::<f32>()-1.).abs()>0.01{return Err("invalid prepared Company skin vertex".into())}v.push(Vertex{p,n,uv,j,weight:w})}
 let mut indices=[vec![],vec![]];for (n,tri) in [417,368].into_iter().enumerate(){for _ in 0..tri*3{indices[n].push(u16::from_le_bytes(get(&mut r)?) as u32)}}
 if r.position()!=bytes.len() as u64||indices.iter().flatten().any(|&i|i>=1061){return Err("invalid prepared Company mesh index/length".into())}
 let base=draws.len();let vstart=mesh.v.len();
 for arm in 0..2{let start=mesh.v.len() as u32;mesh.v.extend(v.iter().map(|x|obj::Vertex{pos:[0.;3],n:[0.,1.,0.],uv:x.uv}));
 for part in 0..2{let a=mesh.i.len() as u32;mesh.i.extend(indices[part].iter().map(|x|start+x));let textured=part==1;let tint=if textured{[0.42352942,0.,0.,1.]}else{[0.3773585,0.1512994,0.21622291,1.]};draws.push(crate::Draw{fx:Default::default(),range:a..mesh.i.len() as u32,tex:textured.then(||std::path::PathBuf::from("local-jeb-texture")),tint,st:if textured{[0.16,1.,0.,0.]}else{[1.,1.,0.,0.]},wh:textured.then_some([128,21]),flat_source:!textured});owners.push(if arm==0{"level7:3210"}else{"level7:3208"}.into())}}
 Ok(Self{verts:v,vstart,base,last:None})
 }
 pub(super) fn sections(&self)->Range<usize>{self.base..self.base+4}
 pub(super) fn sync(&mut self,frame:&CompanyDeskFrame,q:&g::Queue,vb:&g::Buffer,draws:&mut [(Range<u32>,u8,[Vec3;2])],hidden:&mut[bool])->R<()>{
 let Some((serial,tick,pal))=&frame.jeb_pose else{hidden[self.sections()].fill(true);self.last=None;return Ok(())};
 if self.last==Some((frame.visit,*serial,*tick)){return Ok(())}
 let mut work=Vec::with_capacity(self.verts.len()*2);
 for arm in 0..2{
 let mut lo=Vec3::splat(f32::INFINITY);let mut hi=-lo;
 let matrices=pal[arm].map(|a|Mat4::from_cols_array(&[a[0],a[4],a[8],0.,a[1],a[5],a[9],0.,a[2],a[6],a[10],0.,a[3],a[7],a[11],1.]));
 let normals=matrices.map(|m|m.inverse().transpose());
 for v in &self.verts{let mut p=Vec3::ZERO;let mut normal=Vec3::ZERO;for k in 0..4{if v.weight[k]==0.{continue}let j=v.j[k] as usize;p+=matrices[j].transform_point3(v.p)*v.weight[k];normal+=normals[j].transform_vector3(v.n)*v.weight[k];}
 let mirror=Vec3::new(-1.,1.,1.);p*=mirror;normal=(normal*mirror).normalize_or_zero();lo=lo.min(p);hi=hi.max(p);work.push(obj::Vertex{pos:p.to_array(),n:normal.to_array(),uv:v.uv});}
 if !lo.is_finite()||!hi.is_finite(){return Err("nonfinite source desk arm".into())}
 for i in self.base+arm*2..self.base+arm*2+2{draws[i].2=[lo,hi];hidden[i]=false;}
 }
 q.write_buffer(vb,(self.vstart*std::mem::size_of::<obj::Vertex>()) as u64,bytemuck::cast_slice(&work));self.last=Some((frame.visit,*serial,*tick));Ok(())
 }
}