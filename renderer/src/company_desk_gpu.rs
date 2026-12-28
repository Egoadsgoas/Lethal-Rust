//! Only actually bound v81 :3155 panel/hook meshes. No fake particle, door movement or collision.
use super::*;
use lre_original_ship_walk::CompanyDeskFrame;
fn xyz(v:&Value)->R<Vec3>{let f=|k:&str|v[k].as_f64().filter(|x|x.is_finite()).map(|x|x as f32).ok_or("missing source vector".to_owned());Ok(Vec3::new(f("x")?,f("y")?,f("z")?))}
#[derive(Debug)]struct Curve{before:f32,keys:Vec<(f32,[f32;4])>}
impl Curve{fn sample(&self,t:f32)->f32{if let Some((at,[a,b,c,d]))=self.keys.iter().rev().find(|(at,_)|*at<=t){let u=t-at;((a*u+b)*u+c)*u+d}else{self.before}}}
struct Animated{part:DynamicPart,local:Vec3,parent:Mat4,tracks:[Vec<Curve>;3],local_trs:Mat4,last:Option<Mat4>}
pub(super) struct CompanyVisual{nodes:Vec<Animated>,updates:u64,panel_delta:Vec3}
impl CompanyVisual{
pub(super) fn load(root:&Path,records:&[Value],vtx:&[obj::Vertex])->R<Self>{
let raw=src_read(&root.join("assets/gordion-world-fixture/manifest.json"))?;
let j=src_read(&root.join("assets/original-gordion-deposit.json"))?;
let animator=&j["desk"]["window_hook_animator"];if animator["source_animator_id"]!="level7:3155"||animator["animator_fields"]["m_Controller"]["ref"]!="sharedassets7.assets:114"{return Err("unexpected company desk controller".into())}
let mut nodes=vec![];for (tid,rid,mid) in [("level7:1468","level7:2075","sharedassets7.assets:67"),("level7:1500","level7:2130","sharedassets7.assets:61")]{
let r=records.iter().find(|r|r["transform_id"]==tid&&r["renderer_id"]==rid&&r["mesh_id"]==mid).ok_or("Gordion animation renderer not resident")?;let p=DynamicPart::load(r,vtx,None)?;
let rec=raw["instances"].as_array().and_then(|v|v.iter().find(|r|r["transform_id"]==tid&&r["renderer_id"]==rid)).ok_or("no original Gordion transform")?;
let ancestry=rec["sourceAncestry"].as_array().ok_or("missing source ancestry")?;let leaf=ancestry.last().ok_or("missing original animated object")?;
let local=xyz(&leaf["localPosition"])?;let sc=xyz(&leaf["localScale"])?;let q=&leaf["localRotation"];let xyzq=xyz(q)?;let rot=glam::Quat::from_xyzw(xyzq.x,xyzq.y,xyzq.z,q["w"].as_f64().ok_or("source quaternion")? as f32);
let local_trs=Mat4::from_scale_rotation_translation(sc,rot,local);let flip=Mat4::from_scale(Vec3::new(-1.,1.,1.));let parent=flip*p.base.inverse()*flip*local_trs.inverse();if !parent.is_finite(){return Err("invalid original door matrices".into())}
let mut tracks:[Vec<Curve>;3]=[vec![],vec![],vec![]];
for (i,clip) in ["sharedassets7.assets:80","sharedassets7.assets:81","sharedassets7.assets:82"].iter().enumerate(){let c=&animator["clips"][clip];let mut bindings=vec![("localPosition","x"),("localPosition","y"),("localPosition","z")];
if i==2&&tid=="level7:1500"{bindings.extend([("localRotation","x"),("localRotation","y"),("localRotation","z"),("localRotation","w"),("localScale","x"),("localScale","y"),("localScale","z")])}
for (property,axis) in bindings{
let t=c["tracks"].as_array().and_then(|v|v.iter().find(|t|t["transform_id"]==tid&&t["source_component_id"]==tid&&t["property"]==property&&t["axis"]==axis)).ok_or("unresolved original clip position binding")?;
if !t["exact_colliders_on_target_go"].as_array().is_some_and(Vec::is_empty){return Err("potential moving-desk collision requires source update".into())}
let before=t["source_before_first_key_value"].as_f64().ok_or("source prior")? as f32;let mut keys=vec![];
for k in t["keys"].as_array().ok_or("no source curve keys")?{let at=k["time"].as_f64().ok_or("source key time")? as f32;
let vals:[f32;4]=serde_json::from_value(k["coefficients"].clone()).map_err(|e|e.to_string())?;if !at.is_finite()||vals.iter().any(|x|!x.is_finite()){return Err("invalid clip key".into())}keys.push((at,vals))}
tracks[i].push(Curve{before,keys});
}}
nodes.push(Animated{part:p,local,parent,tracks,local_trs,last:None});}
Ok(Self{nodes,updates:0,panel_delta:Vec3::ZERO})}
pub(super) fn apply(&mut self,frame:&CompanyDeskFrame,q:&g::Queue,vb:&g::Buffer,draws:&mut [(Range<u32>,u8,[Vec3;2])])->R<()>{
let ix=match frame.clip{"sharedassets7.assets:80"=>0,"sharedassets7.assets:81"=>1,"sharedassets7.assets:82"=>2,_=>return Err("unbound source Gordion animator clip".into())};
if !frame.seconds.is_finite(){return Err("Gordion sample time invalid".into())}
for (n,row) in self.nodes.iter_mut().enumerate(){
let t=&row.tracks[ix];let v=Vec3::new(t[0].sample(frame.seconds),t[1].sample(frame.seconds),t[2].sample(frame.seconds));
let delta=row.parent.transform_vector3(v-row.local)*Vec3::new(-1.,1.,1.);
let change=if t.len()==10{
 let k=|i:usize|t[i].sample(frame.seconds);let q=glam::Quat::from_xyzw(k(3),k(4),k(5),k(6));
 if !q.is_finite()||q.length_squared()<1e-8{return Err("invalid source hook rotation".into())}
 let m=Mat4::from_scale_rotation_translation(Vec3::new(k(7),k(8),k(9)),q.normalize(),v);let mirror=Mat4::from_scale(Vec3::new(-1.,1.,1.));
 mirror*row.parent*m*row.local_trs.inverse()*row.parent.inverse()*mirror
}else{Mat4::from_translation(delta)};
if row.last==Some(change){continue}let p=&mut row.part;
let b=set_matrix(&mut p.work,&p.source,change)?;
q.write_buffer(vb,(p.start*std::mem::size_of::<obj::Vertex>()) as u64,bytemuck::cast_slice(&p.work));
for j in p.sections.clone(){draws[j].2=b}if n==0{self.panel_delta=delta;}
row.last=Some(change);self.updates+=1;
} Ok(())}
pub(super) fn audit(&self)->Value{json!({"animator":"level7:3155","controller":"sharedassets7.assets:114","panel":"level7:2075","hook":"level7:2130","vbo_updates":self.updates,"panel_obj_delta":self.panel_delta.to_array(),"mesh_count":self.nodes.len(),"limits":"Source panel translation and hook translation/quaternion/scale in :80/:81/:82; no claim of exact Unity blend weighting, DoorFog or desk enemy attack."})}
}
impl Gpu{
pub fn sync_company_window(&mut self,frame:Option<&CompanyDeskFrame>)->R<()>{
if let (Some(f),Some(w))=(frame,self.exterior.as_mut()){if let Some(j)=w.jeb.as_mut(){j.sync(f,&self.q,&w.vb,&mut w.draws,&mut w.draw_hidden)?;}if let Some(c)=w.company.as_mut(){c.apply(f,&self.q,&w.vb,&mut w.draws)?}}
Ok(())}
pub fn qa_mask_gordion_actor(&mut self,mask:bool)->R<()>{let w=self.exterior.as_mut().ok_or("missing Gordion world")?;let j=w.jeb.as_ref().ok_or("no loaded Gordion arms")?;w.draw_hidden[j.sections()].fill(mask);Ok(())}
pub fn company_monster_model_ready(&self)->bool{self.exterior.as_ref().is_some_and(|w|w.jeb.is_some())}
pub fn company_window_audit(&self)->Option<Value>{Some(self.exterior.as_ref()?.company.as_ref()?.audit())}
}