//! Reusable native generic-rig player: verify source links, allow only backed bindings,
//! keep unresolved clips in the receipt. No new actor, nav or collision is introduced.
use super::*;
#[path="enemy_damped_transform.rs"]mod damping;
fn dirfile(base:&Path,name:&str)->R<std::path::PathBuf>{let p=Path::new(name);ck(!p.is_absolute()&&p.components().all(|v|matches!(v,std::path::Component::Normal(_))),"asset path escape")?;let bp=base.canonicalize().map_err(|e|e.to_string())?;let res=bp.join(p).canonicalize().map_err(|e|e.to_string())?;ck(res.starts_with(bp),"private rig symlink escape")?;Ok(res)}
fn unit(j:&J)->R<Quat>{let q=Quat::from_xyzw(num(&j["x"])?,num(&j["y"])?,num(&j["z"])?,num(&j["w"])?);ck((q.length_squared()-1.).abs()<0.0004,"non-unit authored quaternion")?;Ok(q.normalize())}
fn rig(j:&J)->R<Rig>{
 let nodes=j["nodes"].as_object().ok_or("no source hierarchy")?;ck(!nodes.is_empty()&&nodes.len()<=4096,"invalid source transform count")?;
 let ids:BTreeMap<String,usize>=nodes.keys().cloned().enumerate().map(|(i,k)|(k,i)).collect();let root=*ids.get(st(&j["root"])?).ok_or("unbound source root")?;
 let mut rest=Vec::new();let mut parent=Vec::new();for(key,n)in nodes{ck(n["source_transform"]==key.as_str(),"transform swap")?;
   rest.push(Trs{t:v3(&n["localPosition"])?,r:unit(&n["localRotation"])?,s:v3(&n["localScale"])?});
   parent.push(match n["source_parent_transform"].as_str(){None=>None,Some(k)=>Some(*ids.get(k).ok_or("unbound source parent")?)});}
 ck(parent[root].is_none()&&parent.iter().filter(|x|x.is_none()).count()==1,"ambiguous hierarchy root")?;
 let r=Rig{ids,parent,rest,root,bones:vec![],inverse:vec![]};r.global(&r.rest)?;Ok(r)
}
struct Body{renderer:String,mesh:String,vertices:Vec<SkinIn>,uv:Vec<[f32;2]>,index:Vec<u32>,draws:Vec<Draw>,bones:Vec<usize>,inverse:Vec<Mat4>,gpu:compute::Skinner}
fn body(base:&Path,j:&J,b:&J,r:&Rig)->R<Body>{
 let m=&b["mesh"];let bones=arr(&b["bones"])?.iter().map(|s|r.ids.get(st(s)?).copied().ok_or("unknown skin joint".into())).collect::<R<Vec<_>>>()?;
 let n=idx(&m["vertex_count"])?;let c=idx(&m["index_count"])?;ck((1..=500000).contains(&n)&&c>0&&c<=3_000_000&&c%3==0&&!bones.is_empty()&&bones.len()<=256,"skin limits exceeded")?;
 let f=dirfile(base,st(&m["file"])?)?;let data=fs::read(f).map_err(|e|e.to_string())?;let off=idx(&m["bind_pose_stream"]["byte_offset"])?;ck(idx(&m["first_index"])?==n*72 && off==n*72+c*4 && data.len()==off+bones.len()*64,"mesh stream layout mismatch")?;
 let mut vertices=vec![];let mut uv=vec![];
 for i in 0..n{let a=i*72;let mut joints=[0;4];let mut weights=[0.;4];for k in 0..4{joints[k]=u2(&data,a+48+2*k)? as u32;weights[k]=ff(&data,a+56+4*k)?;ck((joints[k] as usize)<bones.len()&&weights[k]>=0.,"invalid source skin influences")?}ck((weights.iter().sum::<f32>()-1.).abs()<1e-4,"incorrect skin influence sum")?;
 vertices.push(SkinIn{p:[ff(&data,a)?,ff(&data,a+4)?,ff(&data,a+8)?,1.],n:[ff(&data,a+12)?,ff(&data,a+16)?,ff(&data,a+20)?,0.],joints,weights});uv.push([ff(&data,a+40)?,ff(&data,a+44)?])}
 let mut index=Vec::new();for i in 0..c{let a=u4(&data,n*72+i*4)?;ck((a as usize)<n,"index outside source mesh")?;index.push(a)}for t in index.chunks_exact_mut(3){t.swap(1,2)}
 let mut inverse=vec![];for i in 0..bones.len(){let mut cols=[0.;16];for rr in 0..4{for cc in 0..4{cols[4*cc+rr]=ff(&data,off+i*64+(4*rr+cc)*4)?;}}inverse.push(Mat4::from_cols_array(&cols))}
 let mut draws=vec![];let mut covered=0;for section in arr(&m["sections"])?{let i=idx(&section["slot"])?;let start=idx(&section["first"])?;let count=idx(&section["count"])?;ck(i==draws.len()&&start==covered&&start+count<=c,"submesh ranges overlap")?;covered+=count;
 let material=&j["materials"][st(&b["materials"][i])?];let slots=&material["slots"];let (key,tint)=if slots["_BaseColorMap"].is_object(){("_BaseColorMap","_BaseColor")}else{("_MainTex","_Color")};let s=&slots[key];let t=&material["tints"][tint];ck(s.is_object()&&t.is_object(),"missing original albedo or tint for material")?;
 draws.push(Draw{fx:MaterialFx::default(),range:start as u32..(start+count)as u32,tex:Some(dirfile(base,st(&s["path"])?)?),tint:[num(&t["r"])?,num(&t["g"])?,num(&t["b"])?,num(&t["a"])?],st:[num(&s["scale"]["x"])?,num(&s["scale"]["y"])?,num(&s["offset"]["x"])?,num(&s["offset"]["y"])?],wh:Some([idx(&s["width"])? as u32,idx(&s["height"])? as u32]),flat_source:false});}ck(covered==c,"uncovered submesh indices")?;
 let gpu=compute::Skinner::for_bones(&vertices,bones.len())?;Ok(Body{renderer:st(&b["renderer"])?.into(),mesh:st(&m["id"])?.into(),vertices,uv,index,draws,bones,inverse,gpu})
}
struct Binding{handle:usize,kind:String,tracks:Vec<Track>,component:Option<String>}
struct Sample{id:String,name:String,start:f32,end:f32,binds:Vec<Binding>}
impl Sample{
 fn pose(&self,r:&Rig,t:f32)->R<(Vec<Trs>,BTreeMap<String,f32>)>{let mut p=r.rest.clone();let mut weights=BTreeMap::new();for b in &self.binds{if let Some(component)=&b.component {ck(weights.insert(component.clone(),b.tracks[0].at(t)).is_none(),"duplicated animated weight")?;continue}let v=b.tracks.iter().map(|x|x.at(t)).collect::<Vec<_>>();let val=Vec3::new(v[0],v[1],v[2]);match b.kind.as_str(){
 "localEulerAngles"=>p[b.handle].r=Quat::from_euler(EulerRot::YXZ,val.y.to_radians(),val.x.to_radians(),val.z.to_radians()),
 "localRotation"=>{let q=Quat::from_xyzw(v[0],v[1],v[2],v[3]);ck(q.length_squared()>0.01,"degenerate native quaternion channel")?;p[b.handle].r=q.normalize()},
 "localPosition"=>p[b.handle].t=val,"localScale"=>p[b.handle].s=val,_=>return Err("unknown generic channel".into())}}Ok((p,weights))}
}
fn read_clips(j:&J,r:&Rig,data:&[u8])->R<Vec<Sample>>{
 ck(data.starts_with(b"LREANM01")&&data.len()==idx(&j["curve_bytes"])?&&data.len()<32*1024*1024,"unknown curve storage")?;
 let mut out=vec![];let mut end=8;let graph=&j["graph"];ck(graph["source_id"]==j["controller"],"controller ID disagreement")?;let actor=st(&j["prefab"])?;
 for c in arr(&j["clips"])?{let n=idx(&c["scalar_channel_count"])?;let off=idx(&c["descriptor_offset_bytes"])?;let mut next=idx(&c["key_offset_bytes"])?;ck(n<=32768&&off==end&&next==off+n*12,"bad clip descriptor")?;
 let id=st(&c["source_id"])?;ck(arr(&graph["all_native_clip_slots_in_order"])?.iter().any(|e|e["ref"]==id),"clip not declared by source controller")?;
 let mut index=0;let mut binds=vec![];
 for b in arr(&c["source_binding_order"])?{let path=st(&b["source_path"])?;let hid=st(&b["target_transform_by_actor"][actor])?;ck(j["paths"][path]["transform_id"]==hid,"clip path doesn't bind to prefab")?;let handle=*r.ids.get(hid).ok_or("orphaned clip handle")?;
 let kind=st(&b["property"])?;let axes=st(&b["axes"])?;ck(matches!((kind,axes),("localRotation","xyzw")|("localPosition","xyz")|("localEulerAngles","xyz")|("localScale","xyz")|("DampedTransform.m_Weight","w")),"unsupported clip axis binding")?;
 let component=if kind=="DampedTransform.m_Weight"{let id=st(&b["component"])?;let c=&j["rig_components"][id];ck(c["transform"]==hid&&c["type"]=="DampedTransform"&&c["script"]==b["script"]&&b["attribute"]==1257374345u64,"invalid animated rig-field join")?;Some(id.to_owned())}else{None};
 let mut tracks=vec![];for _ in 0..axes.len(){ck(index<n,"too many bound axes")?;let d=off+12*index;index+=1;let initial=ff(data,d)?;let count=u4(data,d+8)? as usize;ck(count<=100000&&u4(data,d+4)? as usize==next,"invalid key range")?;let mut keys=vec![];for _ in 0..count{let values=[ff(data,next)?,ff(data,next+4)?,ff(data,next+8)?,ff(data,next+12)?,ff(data,next+16)?];ck(keys.last().is_none_or(|x:&[f32;5]|x[0]<values[0]),"nonmonotone clip keys")?;keys.push(values);next+=20}tracks.push(Track{initial,keys});}
 binds.push(Binding{handle,kind:kind.into(),tracks,component});}
 ck(index==n,"unbound source channels")?;out.push(Sample{id:id.into(),name:st(&c["name"])?.into(),start:num(&c["start_s"])?,end:num(&c["end_s"])?,binds});end=next;}
 ck(end==data.len()&&!out.is_empty(),"dangling keys or zero native clips")?;Ok(out)
}
pub(super) fn exercise(root:&Path,src:&str,out:&Path)->R<J>{
 ck(!out.exists()&&src.len()<96&&src.chars().all(|c|c.is_ascii_alphanumeric()||".:_".contains(c)),"invalid ID or existing audit folder")?;
 let repo=root.join("assets/private-enemy-rigs");let catalog=js(&repo.join("inventory.json"))?;let row=arr(&catalog["rows"])?.iter().find(|r|r["enemy_type"]==src).ok_or("uncatalogued actor")?;
 let base=dirfile(&repo,&src.replace(':',"_"))?;let j=js(&base.join("manifest.json"))?;
 let direct=arr(&row["direct_active_pairs"])?.iter().any(|q|q["ai"]==j["ai"]&&q["animator"]==j["animator"]&&q["controller"]==j["controller"]);let alt=&j["source_binding"];let fallback=alt["mode"]=="EnemyAI.Start GetComponentInChildren<Animator> fallback"&&alt["child_native_source"]==j["animator"]&&alt["only_active_animator"]==true&&alt["direct_creatureAnimator_was_null"]==true&&arr(&row["animators"])?.iter().any(|x|*x==j["animator"]);ck(j["enemy"]==src&&j["prefab"]==row["prefab"]&&(direct||fallback),"inventory/source chain mismatch")?;
 let r=rig(&j)?;let mut bodies=vec![];for b in arr(&j["bodies"])?{if b["enabled"]==true&&b["active"]==true&&b["camera"]==true{bodies.push(body(&base,&j,b,&r)?);}}ck(!bodies.is_empty(),"no verified visible skinned original body")?;
 let clips=read_clips(&j,&r,&fs::read(base.join("curves.bin")).map_err(|e|e.to_string())?)?;let mut rows=vec![];let mut maxerr=0f32;
 let mut best:Option<(String,usize,Vec<Vec<SkinOut>>)>=None;
 for sample in &clips{let mut changed=BTreeSet::new();let mut start=vec![];let mut stack=damping::Stack::load(&j,&r)?;let mut time=sample.start;for fraction in [0.,0.19,0.51,0.83]{let t=sample.start+(sample.end-sample.start)*fraction;
 let mut last=None;while time < t {let next=(time+1./60.).min(t);ck(next>time,"nonadvancing rig clock")?;let (mut p,w)=sample.pose(&r,next)?;stack.tick(&r,&mut p,&w,next-time)?;time=next;last=Some(p);}let locals=if let Some(p)=last{p}else{let(mut p,w)=sample.pose(&r,t)?;stack.tick(&r,&mut p,&w,0.)?;p};let mut world=r.global(&locals)?;let prefab_scale=Mat4::from_scale(locals[r.root].s);for w in &mut world{*w=prefab_scale * *w;}
 let mut streams=vec![];for (i,b) in bodies.iter().enumerate(){let palette=b.bones.iter().zip(&b.inverse).map(|(&k,inv)|world[k]* *inv).collect::<Vec<_>>();let s=b.gpu.run(&palette,&b.vertices)?;for(k,sv)in b.vertices.iter().enumerate(){let mut cpu=Vec4::ZERO;for n in 0..4{cpu+=(palette[sv.joints[n]as usize]*Vec4::from_array(sv.p))*sv.weights[n];}let actual=Vec4::from_array(s[k].p);maxerr=maxerr.max((cpu-actual).abs().max_element());if fraction!=0.{let a:&Vec<Vec<SkinOut>>=&start;if (actual-Vec4::from_array(a[i][k].p)).length()>0.0001{changed.insert((i,k));}}}streams.push(s);}
 if fraction==0.{start=streams}else if fraction==0.51&&best.as_ref().is_none_or(|(_,count,_)|changed.len()>*count) {best=Some((sample.name.clone(),changed.len(),streams));}}
 rows.push(json!({"clip":sample.id,"name":sample.name,"changed_body_vertices":changed.len(),"samples":4,"real_damped_jobs":stack.count(),"history_substeps":stack.steps,"history_resets":stack.resets,"maximum_damp_translation_m":stack.max_delta,"sampled_component_weight_ranges":stack.authored_weights,"other_constraints_not_evaluated":stack.unsupported}));}
 ck(maxerr<0.0002,"failed CPU/GPU skin comparison")?;let(name,moved,streams)=best.ok_or("no selected visual pose")?;ck(moved>0,"source animation produced zero motion")?;
 let mut vv=vec![];let mut ii=vec![];let mut draws=vec![];let mut lo=Vec3::splat(f32::INFINITY);let mut hi=-lo;
 for (b,stream) in bodies.iter_mut().zip(streams){let offset=ii.len()as u32;let start=vv.len()as u32;for(v,uv)in stream.iter().zip(&b.uv){let p=Vec4::from_array(v.p).truncate();lo=lo.min(p);hi=hi.max(p);vv.push(Vertex{pos:shell(p).to_array(),n:shell(Vec4::from_array(v.n).truncate()).normalize_or_zero().to_array(),uv:*uv})}ii.extend(b.index.iter().map(|v|*v+start));for mut draw in b.draws.drain(..){draw.range=(draw.range.start+offset)..(draw.range.end+offset);draws.push(draw);}}
 let n=vv.len();let tri=ii.len()/3;let mesh=Mesh{v:vv,i:ii,bounds:[shell(lo).min(shell(hi)),shell(lo).max(shell(hi))],pos:n,normal_count:n,tex_count:n,zero:0,complete_uv:true,sections:vec![],groups:BTreeSet::new(),materials:BTreeSet::new()};
 let center=(lo+hi)*0.5;let eye=center+(hi-lo).length()*0.95*Vec3::new(0.6,0.27,0.92).normalize();let view=crate::camera::from_factory_pose(&root.join("renderer/private-output/source-camera-6903.json"),eye.to_array(),(center-eye).normalize().to_array())?;
 fs::create_dir(out).map_err(|e|e.to_string())?;let g=crate::render(&mesh,&draws,&out.join("private-rig.png"),768,512,0.,Some(&view),None)?;
 ck(g["submitted_triangles"].as_u64()==Some(tri as u64)&&g["coverage_pixels"].as_u64().unwrap_or(0)>1000,"missing native GPU render geometry")?;
 let result=json!({"passed":true,"actor":src,"name":j["name"],"prefab":j["prefab"],"ai":j["ai"],"source_binding":j["source_binding"],"animator":j["animator"],"controller":j["controller"],"nodes":r.ids.len(),
 "bodies":bodies.iter().map(|b|json!({"renderer":b.renderer,"source_mesh":b.mesh,"vertices":b.vertices.len(),"skin_bones":b.bones.len()})).collect::<Vec<_>>(),
 "gpu_frames":clips.len()*4,"measured_clips":rows,"native_controller_slots":j["all_controller_clips"],"blocked":j["blocked"],"sampled_pose":name,"covered_pixels":g["coverage_pixels"],"submitted_triangles":tri,"original_albedo_uploads":g["unique_asset_texture_uploads"],"gpu":bodies[0].gpu.adapter,"max_cpu_gpu_component_error":maxerr,"live_spawn":false,"live_ai":false,"all_layers_and_constraints_recreated":false,"source_root_scale_applied":r.rest[r.root].s.to_array()});
 fs::write(out.join("receipt.json"),serde_json::to_vec_pretty(&result).map_err(|e|e.to_string())?).map_err(|e|e.to_string())?;Ok(result)
}