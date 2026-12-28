//! Stateful stock DampedTransform for explicitly joined, enabled RigBuilder layers.
//! Runs before sampled GPU snapshots in source transform order. No invented constraint
//! data for unsupported types (e.g. MultiAim) and no imitation of time from frame index.
use super::*;
#[derive(Clone,Copy)] struct Pose {p:Vec3,q:Quat}
#[derive(Clone)] struct Job {id:String,driven:usize,source:usize,bind:Pose,prev:Pose,axis:Vec3,dpos:f32,drot:f32,weight:f32,rig_weight:f32}
#[derive(Default)] pub(super) struct Stack {jobs:Vec<Job>,pub(super) unsupported:Vec<String>,pub(super) steps:usize,pub(super) resets:usize,pub(super) max_delta:f32,pub(super) authored_weights:BTreeMap<String,[f32;2]>}
fn qworld(r:&Rig,p:&[Trs],i:usize)->Quat {if i==r.root {Quat::IDENTITY}else{(qworld(r,p,r.parent[i].expect("validated hierarchy"))*p[i].r).normalize()}}
fn mat(r:&Rig,p:&[Trs],i:usize)->Mat4{if i==r.root{Mat4::from_scale(p[i].s)}else{let t=p[i];mat(r,p,r.parent[i].expect("validated hierarchy"))*Mat4::from_scale_rotation_translation(t.s,t.r,t.t)}}
fn get(r:&Rig,p:&[Trs],i:usize)->Pose{Pose{p:mat(r,p,i).w_axis.truncate(),q:qworld(r,p,i)}}
fn set(r:&Rig,p:&mut[Trs],i:usize,g:Pose)->R<()> {let parent=r.parent[i].ok_or("cannot constrain prefab root")?;let m=mat(r,p,parent);ck(m.determinant().abs()>1e-14,"singular driven parent")?;p[i].t=m.inverse().transform_point3(g.p);p[i].r=(qworld(r,p,parent).conjugate()*g.q).normalize();Ok(())}
fn nlerp(a:Quat,b:Quat,t:f32)->Quat{a.lerp(b,t.clamp(0.,1.)).normalize()}
fn up(v:Vec3)->Vec3 {let m=v.length();if m>1e-5{v/m}else{Vec3::ZERO}}
fn aim(a:Vec3,b:Vec3)->Quat {let den=(a.length_squared()*b.length_squared()).sqrt();if den<1e-15{return Quat::IDENTITY}let axis=up(a.cross(b));if axis==Vec3::ZERO{return Quat::IDENTITY}Quat::from_axis_angle(axis,(a.dot(b)/den).clamp(-1.,1.).acos())}
impl Stack {
 pub(super) fn load(j:&J,r:&Rig)->R<Self>{
 let all=&j["rig_components"];if all.is_null(){return Ok(Self::default())}let ordered=arr(&j["rig_component_order"])?;let mut stack=Self::default();let mut emitted=BTreeSet::new();
 for k in ordered {let b=&all[st(k)?];if b["type"]!="RigBuilder"||b["enabled"]!=true||b["active"]!=true{continue}
 for layer in arr(&b["layers"])? {if layer["m_Active"]!=1{continue}let rid=st(&layer["m_Rig"]["ref"])?;let group=&all[rid];if group["type"]!="Rig"||group["enabled"]!=true||group["active"]!=true{continue}let prefix=st(&group["path"])?.to_owned()+"/";let rw=num(&group["weight"])?;
 for id in ordered {let c=&all[st(id)?];if !st(&c["path"])?.starts_with(&prefix)||c["enabled"]!=true||c["active"]!=true{continue}if c["type"]!="DampedTransform"{if c["type"]!="Rig"{stack.unsupported.push(st(&c["type"])?.into())}continue}
 let id=st(id)?;ck(emitted.insert(id.to_string()),"constraint appears on two active rigs")?;let f=&c["fields"];let h=|k:&str|->R<usize>{r.ids.get(st(&f[k]["ref"])?).copied().ok_or("unbound source DampedTransform handle".into())};let driven=h("m_ConstrainedObject")?;let source=h("m_Source")?;
 let d=get(r,&r.rest,driven);let s=get(r,&r.rest,source);let bind=Pose{p:s.q.conjugate()*(d.p-s.p),q:(s.q.conjugate()*d.q).normalize()};
 let axis=if f["m_MaintainAim"]==1 && d.p.distance_squared(s.p)>0.{d.q.conjugate()*up(s.p-d.p)}else{Vec3::ZERO};let weight=num(&c["weight"])?;let dpos=num(&f["m_DampPosition"])?;let drot=num(&f["m_DampRotation"])?;
 ck([dpos,drot,rw,weight].iter().all(|v|(0.0..=1.0).contains(v)),"out-of-range authored constraint weight")?;
 stack.jobs.push(Job{id:id.to_owned(),driven,source,bind,prev:d,axis,dpos,drot,weight,rig_weight:rw});}}} Ok(stack)
 }
 pub(super) fn tick(&mut self,r:&Rig,p:&mut[Trs],weights:&BTreeMap<String,f32>,dt:f32)->R<()> {
 ck(dt.is_finite()&&dt.abs()<=0.251,"uncertified simulation interval")?;
 for job in &mut self.jobs {
 let w=weights.get(&job.id).copied().unwrap_or(job.weight)*job.rig_weight;
 if weights.contains_key(&job.id) {let range=self.authored_weights.entry(job.id.clone()).or_insert([w,w]);range[0]=range[0].min(w);range[1]=range[1].max(w);}
 let own=get(r,p,job.driven);let src=get(r,p,job.source);if w<=0.||dt==0.{job.prev=own;self.resets+=1;continue}
 let target=Pose{p:own.p.lerp(src.p+src.q*job.bind.p,w.clamp(0.,1.)),q:nlerp(own.q,src.q*job.bind.q,w)};
 let mut rem=dt.abs();while rem>0.{let gain=40.*rem.min(0.01667);let rp=(1.-job.dpos)*(1.-job.dpos)*gain;let rq=(1.-job.drot)*(1.-job.drot)*gain;
 job.prev.p+=(target.p-job.prev.p)*rp;job.prev.q=(job.prev.q*nlerp(Quat::IDENTITY,job.prev.q.conjugate()*target.q,rq)).normalize();
 if job.axis.length_squared()>0.{job.prev.q=(aim(job.prev.q*job.axis,src.p-job.prev.p)*job.prev.q).normalize();}
 rem-=0.01667;self.steps+=1;}
 self.max_delta=self.max_delta.max(own.p.distance(job.prev.p));set(r,p,job.driven,job.prev)?;}
 Ok(())
 }
 pub(super) fn count(&self)->usize{self.jobs.len()}
}