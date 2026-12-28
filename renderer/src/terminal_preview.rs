//! Native terminal catalogue thumbnails, rasterised from the existing local item meshes.
//! Catalogue records without an admitted local model deliberately have no preview.
//! No inventory or shop availability implied by an image.
use glam::{Mat4,Vec2,Vec3};
use serde_json::Value;
use std::{path::{Path,PathBuf,Component},collections::BTreeMap};
const SIDE:usize=256;
const STOCK:&[(&str,&str)]=&[
    ("sharedassets1.assets:17510","assets/flashlight-delivery-fixture/manifest.json"),
    ("sharedassets1.assets:17517","assets/pro-flashlight-fixture/manifest.json"),
    ("sharedassets1.assets:17515","assets/private-factory-fixtures/seed139-apparatus/world.json"),
    ("sharedassets1.assets:17533","assets/gordion-sale-items-fixture/manifest.json"),
    ("sharedassets1.assets:17553","assets/gordion-sale-items-fixture/manifest.json"),
];
type R<T>=Result<T,String>;
pub(crate) struct Catalogue{
    root:PathBuf, cache:BTreeMap<String,Option<Image>>,
    pub(crate) last:Option<(String,usize,usize)>,
    pub(crate) suppress_pixels:bool,
}
struct Image{rgba:Vec<u8>,triangles:usize,visible:usize}
struct Mat{color:Vec3,st:[f32;4],source:Option<(u32,u32,Vec<u8>)>}
#[derive(Clone,Copy)]
struct Vertex{p:Vec3,n:Vec3,uv:Vec2}
struct Part{verts:Vec<Vertex>,indices:Vec<u32>,ranges:Vec<(std::ops::Range<u32>,Mat)>}
fn read(p:&Path)->R<Value>{serde_json::from_slice(&std::fs::read(p).map_err(|e|e.to_string())?).map_err(|e|e.to_string())}
fn checked(base:&Path,v:&Value)->R<PathBuf>{let p=Path::new(v.as_str().ok_or("missing item asset")?);if !p.components().all(|c|matches!(c,Component::Normal(_))){return Err("invalid item asset path".into())}Ok(base.join(p))}
fn num(v:&Value)->R<f32>{v.as_f64().filter(|x|x.is_finite()).map(|x|x as f32).ok_or("missing item number".into())}
fn parts(root:&Path,id:&str)->R<Vec<Part>>{
    let path=root.join(STOCK.iter().find(|x|x.0==id).ok_or("no local model")?.1);
    let base=path.parent().ok_or("item dir")?;
    let src=read(&path)?;
    let instances=if let Some(items)=src["items"].as_object(){
        let i=items.get(id).ok_or("missing source Item")?;
        if i["source_item_id"]!=id {return Err("wrong source Item".into())}
        vec![serde_json::json!({"mesh":i["mesh_geometry"]["mesh"],"worldMatrixUnityRowMajor":i["worldMatrixUnityRowMajor"],"materials_by_submesh":i["source_material_slots"]})]
    }else{
        if src["source_item_id"]!=id{return Err("wrong source Item".into())}
        src["instances"].as_array().ok_or("no item instances")?.clone()
    };
    if instances.len()>16 {return Err("item instance budget".into())}
    let mut parts=vec![]; let mut total=0usize;
    for i in instances{
        let path=checked(base,&i["mesh"])?;
        if path.metadata().map_err(|e|e.to_string())?.len()>16*1024*1024{return Err("item mesh budget".into())}
        let mesh=crate::obj::parse(&std::fs::read_to_string(path).map_err(|e|e.to_string())?)?;
        total+=mesh.i.len()/3;if total>70_000{return Err("item triangle budget".into())}
        let m=&i["worldMatrixUnityRowMajor"]; let mut a=[0.;16];
        for row in 0..4{for col in 0..4{a[col*4+row]=num(&m[row][col])?}}
        let flip=Mat4::from_scale(Vec3::new(-1.,1.,1.));let m=flip*Mat4::from_cols_array(&a)*flip;
        if m.determinant().abs()<1e-14{return Err("item matrix".into())}let nm=m.inverse().transpose();
        let verts=mesh.v.iter().map(|v|Vertex{p:m.transform_point3(Vec3::from_array(v.pos)),n:nm.transform_vector3(Vec3::from_array(v.n)).normalize_or_zero(),uv:Vec2::from_array(v.uv)}).collect();
        let materials=i["materials_by_submesh"].as_array().ok_or("item material slots")?;
        let mut ranges=vec![];
        for (group,range) in mesh.sections{
            let slot=group.strip_prefix("submesh_").and_then(|s|s.parse::<usize>().ok()).ok_or("item section id")?;
            let s=materials.get(slot).ok_or("unbound original material")?;let tint=&s["base_color"];
            let color=Vec3::new(num(&tint["r"])?,num(&tint["g"])?,num(&tint["b"])?);
            let st=[s["uv_scale"]["x"].as_f64().unwrap_or(1.)as f32,s["uv_scale"]["y"].as_f64().unwrap_or(1.)as f32,s["uv_offset"]["x"].as_f64().unwrap_or(0.)as f32,s["uv_offset"]["y"].as_f64().unwrap_or(0.)as f32];
            let source=if s["texture"].is_null(){None}else{
                let p=checked(base,&s["texture"])?;
                let (w,h,pix)=crate::load_png(&p)?;
                if w>2048||h>2048||pix.len()!=w as usize*h as usize*4 {return Err("preview texture budget".into())}
                Some((w,h,pix))
            };
            ranges.push((range,Mat{color,st,source}));
        }
        parts.push(Part{verts,indices:mesh.i,ranges});
    }
    Ok(parts)
}
fn raster(parts:&[Part])->R<Image>{
    // Orthographic inspection camera, using the actual indexed triangles and normals.
    let f=Vec3::new(1.0,0.65,0.85).normalize();let r=Vec3::Y.cross(f).normalize();let u=f.cross(r);
    let view=|p:Vec3|Vec3::new(p.dot(r),p.dot(u),p.dot(f));
    let mut lo=Vec3::splat(f32::INFINITY);let mut hi=-lo;
    for p in parts {for v in &p.verts{let a=view(v.p);lo=lo.min(a);hi=hi.max(a);}}
    let span=(hi-lo).truncate().max_element();if !span.is_finite()||span<1e-6{return Err("empty preview bounds".into())}
    let center=(hi+lo)*0.5;let scale=SIDE as f32*0.81/span;
    let pos=|p:Vec3|{let a=view(p)-center;Vec3::new(SIDE as f32*0.5+a.x*scale,SIDE as f32*0.5-a.y*scale,a.z)};
    let mut rgba=vec![0u8;SIDE*SIDE*4];let mut depth=vec![-f32::INFINITY;SIDE*SIDE];let mut triangles=0;
    for part in parts{let points:Vec<_>=part.verts.iter().map(|v|pos(v.p)).collect();
        for (range,mat) in &part.ranges{
            for t in part.indices[range.start as usize..range.end as usize].chunks_exact(3){
                let a=t[0]as usize;let b=t[1]as usize;let c=t[2]as usize;
                let [p,q,s]=[points[a],points[b],points[c]];
                let [p,q,s]=[p,q,s];
                let e=q.truncate()-p.truncate();let g=s.truncate()-p.truncate();let det=e.perp_dot(g);if det.abs()<1e-5{continue}
                let min=p.min(q).min(s).floor();let max=p.max(q).max(s).ceil();triangles+=1;
                for y in (min.y.max(0.)as usize)..(max.y.min(SIDE as f32)as usize){for x in (min.x.max(0.)as usize)..(max.x.min(SIDE as f32)as usize){
                    let d=Vec2::new(x as f32+0.5,y as f32+0.5)-p.truncate();let k=d.perp_dot(g)/det;let l=e.perp_dot(d)/det;let j=1.-k-l;if k<0.||l<0.||j<0.{continue}
                    let z=p.z*j+q.z*k+s.z*l;let idx=y*SIDE+x;if z<=depth[idx]{continue}
                    let va=part.verts[a];let vb=part.verts[b];let vc=part.verts[c];let n=(va.n*j+vb.n*k+vc.n*l).normalize_or_zero();
                    let light=0.56+0.43*n.dot(Vec3::new(-0.2,0.8,0.9).normalize()).max(0.)+0.12*n.dot(f).max(0.);
                    let mut rgb=mat.color;
                    if let Some((w,h,src))=&mat.source{
                        let uv=va.uv*j+vb.uv*k+vc.uv*l;let tx=((uv.x*mat.st[0]+mat.st[2]).rem_euclid(1.)*(*w as f32))as usize;
                        let ty=((-(uv.y*mat.st[1]+mat.st[3])).rem_euclid(1.)*(*h as f32))as usize;
                        let i=4*(ty.min(*h as usize-1)*(*w as usize)+tx.min(*w as usize-1));rgb*=Vec3::new(src[i]as f32,src[i+1]as f32,src[i+2]as f32)/255.;
                    }
                    let out=(rgb*light).clamp(Vec3::ZERO,Vec3::ONE);
                    depth[idx]=z;let o=idx*4;rgba[o..o+4].copy_from_slice(&[(out.x*255.)as u8,(out.y*255.)as u8,(out.z*255.)as u8,255]);
                }}
            }
        }
    }
    let visible=depth.iter().filter(|x|x.is_finite()).count();
    if visible<40||triangles<2{return Err("no item preview surface".into())}Ok(Image{rgba,triangles,visible})
}
impl Catalogue{
    pub fn new(root:&Path)->Self{Self{root:root.to_owned(),cache:BTreeMap::new(),last:None,suppress_pixels:false}}
    pub fn blit(&mut self,src:Option<&str>,px:&mut [u8],w:usize,h:usize,region:[usize;4])->bool{
        self.last=None;let Some(id)=src.filter(|id|STOCK.iter().any(|a|a.0==*id)) else{return false};
        let image=self.cache.entry(id.to_owned()).or_insert_with(||parts(&self.root,id).and_then(|p|raster(&p)).ok());
        let Some(im)=image else{return false};let [l,t,r,b]=region;
        let size=(r.saturating_sub(l)).min(b.saturating_sub(t));if size<8{return false}
        let l=l+(r-l-size)/2;let t=t+(b-t-size)/2;
        if self.suppress_pixels {self.last=Some((id.to_owned(),im.triangles,im.visible));return true;}
        for y in 0..size {for x in 0..size {let ix=((x*SIDE/size).min(SIDE-1));let iy=((y*SIDE/size).min(SIDE-1));let i=(iy*SIDE+ix)*4;if im.rgba[i+3]==0{continue}
            if l+x<w&&t+y<h {let a=((t+y)*w+l+x)*4;px[a..a+4].copy_from_slice(&im.rgba[i..i+4]);}
        }}
        self.last=Some((id.to_owned(),im.triangles,im.visible));true
    }
}
#[cfg(test)]
mod tests{
    #[test]fn authentic_cached_item_previews(){
        let root=std::path::Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
        for (id,path) in super::STOCK{if !root.join(path).exists(){continue}let im=super::raster(&super::parts(root,id).unwrap()).unwrap();assert!(im.visible>200,"{id}");assert!(im.triangles>10);}
    }
}
