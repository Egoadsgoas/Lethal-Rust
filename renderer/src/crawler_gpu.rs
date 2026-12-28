//! Crawler v81 native rig probe. No enemy registration, spawn, AI, audio or normal-game hooks.
use crate::{Draw,MaterialFx,obj::{Mesh,Vertex}};
use glam::{Vec3,Vec4,Quat,Mat4,EulerRot};
use serde_json::{Value as J,json};
use std::{path::Path,fs,collections::{BTreeMap,BTreeSet}};
type R<T>=Result<T,String>;
fn ck(v:bool,s:&str)->R<()>{if v{Ok(())}else{Err(s.into())}}
fn js(p:&Path)->R<J>{let m=fs::metadata(p).map_err(|e|e.to_string())?;ck(m.len()<4<<20,"unexpected Crawler manifest size")?;serde_json::from_slice(&fs::read(p).map_err(|e|e.to_string())?).map_err(|e|e.to_string())}
fn st(j:&J)->R<&str>{j.as_str().ok_or("missing source ID/string".into())}
fn arr(j:&J)->R<&Vec<J>>{j.as_array().ok_or("expected source array".into())}
fn num(j:&J)->R<f32>{j.as_f64().filter(|v|v.is_finite()&&v.abs()<1e9).map(|v|v as f32).ok_or("bad scalar".into())}
fn idx(j:&J)->R<usize>{j.as_u64().and_then(|v|usize::try_from(v).ok()).ok_or("bad index".into())}
fn v3(j:&J)->R<Vec3>{Ok(Vec3::new(num(&j["x"])?,num(&j["y"])?,num(&j["z"])?))}
fn ff(b:&[u8],o:usize)->R<f32>{let v=f32::from_bits(u4(b,o)?);ck(v.is_finite(),"nonfinite source word")?;Ok(v)}
fn u4(b:&[u8],o:usize)->R<u32>{let a=b.get(o..o+4).ok_or("oob source word")?;Ok(u32::from_le_bytes(a.try_into().unwrap()))}
fn u2(b:&[u8],o:usize)->R<u16>{let a=b.get(o..o+2).ok_or("oob source short")?;Ok(u16::from_le_bytes(a.try_into().unwrap()))}
fn shell(id:Vec3)->Vec3{id*Vec3::new(-1.,1.,1.)}
#[derive(Clone,Copy)] struct Trs{t:Vec3,r:Quat,s:Vec3}
struct Rig{ids:BTreeMap<String,usize>,parent:Vec<Option<usize>>,rest:Vec<Trs>,root:usize,bones:Vec<usize>,inverse:Vec<Mat4>}
fn mjson(j:&J)->R<Mat4>{let rows=arr(j)?;ck(rows.len()==4,"wrong source mat")?;let mut cols=[0.;16];for r in 0..4{for c in 0..4{cols[c*4+r]=num(&rows[r][c])?}}Ok(Mat4::from_cols_array(&cols))}
impl Rig{
 fn new(j:&J,skin:&[u8])->R<Self>{
 let nodes=j["native_source_hierarchy"].as_object().ok_or("no Crawler hierarchy")?;ck(nodes.len()==54,"wrong source skeleton")?;let ids=nodes.keys().cloned().enumerate().map(|(i,k)|(k,i)).collect::<BTreeMap<_,_>>();
 let index=|k:&J|->R<usize>{ids.get(st(k)?).copied().ok_or("unbound source transform".into())};
 let root=index(&j["source_prefab_root_transform"])?;let mut rest=Vec::new();let mut parent=Vec::new();
 for (k,v) in nodes {ck(st(&v["source_transform"])?==k,"misbound transform")?;
 let p=&v["localRotation"];let q=Quat::from_xyzw(num(&p["x"])?,num(&p["y"])?,num(&p["z"])?,num(&p["w"])?);ck((q.length_squared()-1.).abs()<0.0003,"not a unit transform rotation")?;
 rest.push(Trs{t:v3(&v["localPosition"])?,r:q.normalize(),s:v3(&v["localScale"])?});
 parent.push(if v["source_parent_transform"].is_null(){None}else{Some(index(&v["source_parent_transform"])?)});
 }
 ck(parent[root].is_none()&&parent.iter().filter(|p|p.is_none()).count()==1,"ambiguous prefab root")?;
 let mut bones=vec![];let mut inverse=vec![];let mut refmat=vec![];let off=idx(&j["source_mesh"]["bind_pose_stream"]["byte_offset"])?;
 for(i,b)in arr(&j["native_bones_in_skin_index_order"])?.iter().enumerate(){ck(idx(&b["original_skin_joint_index"])?==i,"wrong joint order")?;bones.push(index(&b["source_transform_id"])?);refmat.push(mjson(&b["prefab_root_relative_matrix_unity"])?);let mut a=[0.;16];for r in 0..4{for c in 0..4{a[c*4+r]=ff(skin,off+i*64+(r*4+c)*4)?;}}inverse.push(Mat4::from_cols_array(&a))}
 ck(bones.len()==24&&off+inverse.len()*64==skin.len(),"expected 24 source inverse bind matrices")?;
 let rig=Self{ids,parent,rest,root,bones,inverse};let mats=rig.global(&rig.rest)?;
 for(i,&joint)in rig.bones.iter().enumerate(){ck((mats[joint]-refmat[i]).to_cols_array().iter().all(|v|v.abs()<0.00006),"hierarchy rest transforms disagree with source matrices")?;}Ok(rig)
 }
 fn global(&self,local:&[Trs])->R<Vec<Mat4>>{
 fn node(i:usize,k:&Rig,local:&[Trs],marks:&mut [u8],out:&mut [Mat4])->R<Mat4>{if marks[i]==2{return Ok(out[i])}ck(marks[i]==0,"cyclic hierarchy")?;marks[i]=1;
 let m=if i==k.root {Mat4::IDENTITY}else{let p=k.parent[i].ok_or("orphaned body bone")?;let a=local[i];node(p,k,local,marks,out)?*Mat4::from_scale_rotation_translation(a.s,a.r,a.t)};ck(m.is_finite(),"invalid posed transform")?;marks[i]=2;out[i]=m;Ok(m)}
 let mut out=vec![Mat4::IDENTITY;local.len()];let mut marks=vec![0;local.len()];for i in 0..out.len(){node(i,self,local,&mut marks,&mut out)?;}Ok(out)
 }
 fn palette(&self,local:&[Trs])->R<Vec<Mat4>>{let m=self.global(local)?;Ok(self.bones.iter().enumerate().map(|(i,&n)|m[n]*self.inverse[i]).collect())}
}
struct Track{initial:f32,keys:Vec<[f32;5]>}
impl Track{fn at(&self,t:f32)->f32{let i=self.keys.partition_point(|k|k[0]<=t);if i==0{return self.initial}let k=self.keys[i-1];if i==self.keys.len(){return k[4]}let s=t-k[0];((k[1]*s+k[2])*s+k[3])*s+k[4]}}
struct Bind{bone:usize,kind:u8,c:[Track;3]}
struct Clip{id:String,name:String,start:f32,end:f32,binds:Vec<Bind>}
impl Clip{fn at(&self,base:&Rig,t:f32)->R<Vec<Trs>>{ck(t.is_finite()&&t>=self.start&&t<=self.end,"time outside source clip")?;let mut p=base.rest.clone();for b in &self.binds{let v=Vec3::new(b.c[0].at(t),b.c[1].at(t),b.c[2].at(t));let o=&mut p[b.bone];match b.kind{0=>o.t=v,1=>o.r=Quat::from_euler(EulerRot::YXZ,v.y.to_radians(),v.x.to_radians(),v.z.to_radians()),2=>o.s=v,_=>unreachable!()}}Ok(p)}}
fn clips(j:&J,rig:&Rig,data:&[u8])->R<(Vec<Clip>,usize,usize)>{
 ck(data.len()==63140&&data.starts_with(b"LREANM01"),"wrong native curve format")?;let m=&j["source_animation"];let mut result=vec![];let mut bytes=8;let mut scalars=0;let mut keys=0;let states=arr(&j["source_controller"]["native_layer_order"][0]["states"])?;
 for c in arr(&m["clips"])?{let mut binds=vec![];let id=st(&c["source_id"])?;let name=st(&c["name"])?;
 let count=idx(&c["scalar_channel_count"])?;let table=idx(&c["descriptor_offset_bytes"])?;let mut key=idx(&c["key_offset_bytes"])?;ck(table==bytes&&table+count*12==key,"discontinuous key descriptor array")?;
 let state=states.iter().find(|state|state["name"]==name).ok_or("clip has no controller state")?;ck(state["blend_trees"][0]["nodes"][0]["clip_pointer"]["ref"]==id&&arr(&state["blend_trees"])?.len()==1&&arr(&state["blend_trees"][0]["nodes"])?.len()==1,"not an unambiguous original state->clip binding")?;
 let mut tracks=vec![];for i in 0..count{let d=table+i*12;let initial=ff(data,d)?;ck(u4(data,d+4)? as usize==key,"invalid native key offset")?;let n=u4(data,d+8)? as usize;ck(n<5000,"invalid key count")?;let mut ks=vec![];for _ in 0..n{let k=[ff(data,key)?,ff(data,key+4)?,ff(data,key+8)?,ff(data,key+12)?,ff(data,key+16)?];ck(ks.last().is_none_or(|z:&[f32;5]|z[0]<k[0]),"nonmonotone native keys")?;ks.push(k);key+=20;}keys+=n;tracks.push(Track{initial,keys:ks})}
 let mut it=tracks.into_iter();for bind in arr(&c["source_binding_order"])?{let target=st(&bind["target_transform_by_actor"]["sharedassets1.assets:7687"])?;let path=st(&bind["source_path"])?;ck(j["native_animator_paths"][path]["transform_id"]==target&&bind["axes"]=="xyz","unbound source transform path")?;let bone=*rig.ids.get(target).ok_or("unbound animated bone")?;
 let kind=match st(&bind["property"])?{"localPosition"=>0,"localEulerAngles"=>1,"localScale"=>2,_=>return Err("unknown generic binding".into())};
 let mut take=||it.next().ok_or_else(||"missing scalar channels".to_string());binds.push(Bind{bone,kind,c:[take()?,take()?,take()?]})}
 ck(it.next().is_none(),"unused curve data")?;scalars+=count;bytes=key;result.push(Clip{id:id.into(),name:name.into(),start:num(&c["start_s"])?,end:num(&c["end_s"])?,binds})}
 ck(result.len()==8&&states.len()==8&&scalars==516&&keys==2847&&bytes==data.len(),"incomplete source clip coverage")?;Ok((result,scalars,keys))
}
#[repr(C)]#[derive(Clone,Copy,bytemuck::Pod,bytemuck::Zeroable)]struct SkinIn{p:[f32;4],n:[f32;4],joints:[u32;4],weights:[f32;4]}
#[repr(C)]#[derive(Clone,Copy,bytemuck::Pod,bytemuck::Zeroable)]struct SkinOut{p:[f32;4],n:[f32;4]}
fn vertices(j:&J,b:&[u8])->R<(Vec<SkinIn>,Vec<[f32;2]>,Vec<u32>)>{let s=&j["source_mesh"];let n=idx(&s["vertex_count"])?;let m=idx(&s["index_count"])?;ck(n==3107&&m==8772&&s["source_mesh_id"]=="sharedassets1.assets:936"&&b.len()==260328,"wrong original mesh")?;
 let mut v=vec![];let mut uv=vec![];let mut ii=vec![];for i in 0..n{let a=i*72;let mut j=[0;4];let mut w=[0.;4];for k in 0..4{j[k]=u2(b,a+48+2*k)? as u32;w[k]=ff(b,a+56+4*k)?;ck(j[k]<24&&w[k]>=0.,"invalid source skin influences")?}ck((w.iter().sum::<f32>()-1.).abs()<1e-5,"bad native skin sum")?;v.push(SkinIn{p:[ff(b,a)?,ff(b,a+4)?,ff(b,a+8)?,1.],n:[ff(b,a+12)?,ff(b,a+16)?,ff(b,a+20)?,0.],joints:j,weights:w});uv.push([ff(b,a+40)?,ff(b,a+44)?])}
 for k in 0..m{let u=u4(b,72*n+4*k)?;ck((u as usize)<n,"index outside source mesh")?;ii.push(u)}for a in ii.chunks_exact_mut(3){a.swap(1,2)}Ok((v,uv,ii))}
#[path="crawler_skin_gpu.rs"]mod compute;
#[path="enemy_generic_rig.rs"]mod generic_rig;
pub fn inspect_enemy(root:&Path,src:&str,out:&Path)->R<J>{generic_rig::exercise(root,src,out)}
#[path="crawler_two_bone.rs"]mod two_bone;
#[cfg(feature="crawler-source-qa")]
#[path="crawler_authority_graph.rs"]mod authority_graph;
pub fn inspect(root:&Path,out:&Path)->R<J>{
 ck(!out.exists(),"new diagnostic directory is required")?;let base=root.join("assets/crawler-visual-fixture");let j=js(&base.join("manifest.json"))?;
 ck(j["source_enemy_type"]=="sharedassets1.assets:17481"&&j["source_prefab"]=="sharedassets1.assets:7687"&&j["source_ai_component"]=="sharedassets1.assets:19016"&&j["source_animator_id"]=="sharedassets1.assets:16682"&&j["source_controller"]["source_id"]=="sharedassets1.assets:2500","wrong source actor chain")?;
 let skin=fs::read(base.join("crawler.skin")).map_err(|e|e.to_string())?;let cir=fs::read(base.join("curves.bin")).map_err(|e|e.to_string())?;let rig=Rig::new(&j,&skin)?;let chains=two_bone::load(&j,&rig)?;let mut ik_receipts=vec![];let (clips,scalars,keys)=clips(&j,&rig,&cir)?;let(v,uv,indices)=vertices(&j,&skin)?;
 let gpu=compute::Skinner::new(&v)?;let rest=gpu.run(&rig.palette(&rig.rest)?,&v)?;
 let bnd=|v:&[SkinOut]|v.iter().fold([Vec3::splat(f32::INFINITY),Vec3::splat(f32::NEG_INFINITY)],|bb,p|{let v=Vec4::from_array(p.p).truncate();[bb[0].min(v),bb[1].max(v)]});
 let bounds=bnd(&rest);let qa=js(&root.join("assets/original-crawler-visual-qa.json"))?;for a in 0..2{for b in 0..3{ck((bounds[a][b]-num(&qa["root_relative_serialized_lbs_bounds_unmirrored"][a][b])?).abs()<0.0002,"rest mesh failed independent frozen-pose reference")?}}
 let mut coverage=vec![];let mut shot=vec![];let mut cpu_max=0.0f32;let mut globalv=BTreeSet::new();
 for c in &clips{let mut first=None::<Vec<SkinOut>>;let mut moved=BTreeSet::new();let mut max_displacement=0.0f32;for fraction in [0.,0.17,0.41,0.69,0.93,1.] {
 let t=c.start+(c.end-c.start)*fraction;let mut locals=c.at(&rig,t)?;for (side,chain) in chains.iter().enumerate(){let fields=chain.apply(&rig,&mut locals)?;ik_receipts.push(json!({"clip":c.name,"t":t,"side":side,"frame":fields}));}let palette=rig.palette(&locals)?;let stream=gpu.run(&palette,&v)?;for (i,src) in v.iter().enumerate(){let mut p=Vec4::ZERO;for k in 0..4{p+=(palette[src.joints[k] as usize]*Vec4::from_array(src.p))*src.weights[k]}let a=Vec4::from_array(stream[i].p);cpu_max=cpu_max.max((a-p).abs().max_element());if let Some(prev)=&first{let d=(a-Vec4::from_array(prev[i].p)).length();max_displacement=max_displacement.max(d);if d>1e-4{moved.insert(i);globalv.insert(i);}}}if first.is_none(){first=Some(stream.clone())}
 if (c.name=="Attack"&&fraction==0.41)||(c.name=="CrawlSlow"&&fraction==0.69){shot.push((c.name.clone(),t,stream))}}
 ck(!moved.is_empty(),"source motion produced no changed vertex")?;coverage.push(json!({"state":c.name,"source_id":c.id,"native_length_s":c.end-c.start,"changed_vertices":moved.len(),"max_motion_m_vs_first_frame":max_displacement,"samples":6}));}
 ck(cpu_max<0.0002&&shot.len()==2,"CPU/GPU LBS mismatch")?;
 let mat=&j["native_material"];let slot=&mat["bound_texture_slots"]["_BaseColorMap"];ck(mat["native_source"]=="sharedassets1.assets:34"&&slot["m_Texture"]["ref"]=="sharedassets1.assets:531"&&slot["file"]=="textures/sharedassets1_assets_531.png","wrong body material/albedo")?;
 let tex=&mat["unique_images"]["sharedassets1.assets:531"];let colors=arr(&mat["source_saved_properties"]["m_Colors"])?.iter().find(|v|v[0]=="_BaseColor").ok_or("missing body tint")?;let color=&colors[1];let draw=Draw{fx:MaterialFx::default(),range:0..indices.len()as u32,tex:Some(base.join(st(&slot["file"])?)),tint:[num(&color["r"])?,num(&color["g"])?,num(&color["b"])?,num(&color["a"])?],st:[num(&slot["m_Scale"]["x"])?,num(&slot["m_Scale"]["y"])?,num(&slot["m_Offset"]["x"])?,num(&slot["m_Offset"]["y"])?],wh:Some([idx(&tex["source_width"])? as u32,idx(&tex["source_height"])? as u32]),flat_source:false};
 let boxes=shot.iter().map(|(_,_,s)|bnd(s)).collect::<Vec<_>>();let center=(boxes[0][0].min(boxes[1][0])+boxes[0][1].max(boxes[1][1]))*0.5;
 let eye=center+Vec3::new(4.4,1.1,5.7);let dir=(center-eye).normalize();let view=crate::camera::from_factory_pose(&root.join("renderer/private-output/source-camera-6903.json"),eye.to_array(),dir.to_array())?;
 fs::create_dir(out).map_err(|e|e.to_string())?;let mut frames=vec![];for(name,t,stream)in shot{let b=bnd(&stream);let mesh=Mesh{v:stream.iter().zip(&uv).map(|(v,uv)|Vertex{pos:shell(Vec4::from_array(v.p).truncate()).to_array(),n:shell(Vec4::from_array(v.n).truncate()).normalize_or_zero().to_array(),uv:*uv}).collect(),i:indices.clone(),bounds:[shell(b[0]).min(shell(b[1])),shell(b[0]).max(shell(b[1]))],pos:v.len(),normal_count:v.len(),tex_count:v.len(),zero:0,complete_uv:true,sections:vec![],groups:BTreeSet::new(),materials:BTreeSet::new()};let f=out.join(format!("{name}.png"));let g=crate::render(&mesh,std::slice::from_ref(&draw),&f,768,512,0.,Some(&view),None)?;ck(g["submitted_triangles"]==2924&&g["unique_asset_texture_uploads"]==1&&g["coverage_pixels"].as_u64().unwrap_or(0)>3000,"missing submitted source body pixels")?;frames.push(json!({"state":name,"t":t,"coverage_pixels":g["coverage_pixels"],"submitted_triangles":g["submitted_triangles"],"albedo_uploads":g["unique_asset_texture_uploads"]}));}
 #[cfg(feature="crawler-source-qa")] let state_graph=authority_graph::check(root,&clips,&rig,&chains,&gpu,&v)?;
 #[cfg(not(feature="crawler-source-qa"))] let state_graph=J::Null;
 let r=json!({"passed":true,"authority_graph":state_graph,"method":"GPU four-influence skinning of locally provided original mesh/weights, sampled source scalar curves; offscreen fixed studio camera only","adapter":gpu.adapter,"actor":j["source_prefab"],"controller":j["source_controller"]["source_id"],"body_mesh":j["source_mesh"]["source_mesh_id"],"joints":24,"nodes":54,"scalar_channels":scalars,"keys":keys,"gpu_pose_samples":clips.len()*6,"changed_vertices_across_clips":globalv.len(),"cpu_gpu_max_error":cpu_max,"clips":coverage,"frames":frames,"live_spawn":false,"live_ai":false,"constraint_evaluation":true,"two_bone_passes":ik_receipts.len(),"limits":"Source two-bone jobs evaluated per clip sample. Direct source states, not crossfades, native power, colliders, combat or a human playthrough. Actual albedo only; no claimed shared HDRP lighting or normal-map match."});
 fs::write(out.join("two-bone-traces.json"),serde_json::to_vec(&ik_receipts).map_err(|e|e.to_string())?).map_err(|e|e.to_string())?;fs::write(out.join("crawler-gpu.json"),serde_json::to_vec_pretty(&r).map_err(|e|e.to_string())?).map_err(|e|e.to_string())?;Ok(r)}
