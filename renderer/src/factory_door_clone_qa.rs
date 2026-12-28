//! Verified post-generation visual set from the same source-selected 227 doors.
//! Stage/world matrices verified independently by scene::load_fixture before upload.
use super::*;
#[allow(clippy::too_many_arguments)]
pub(super) fn append(root:&Path,rooms:&[Value],mesh:&mut Mesh,draws:&mut Vec<Draw>,records:&mut Vec<Value>,
 unique:&mut BTreeSet<String>, known:&mut BTreeMap<String,PathBuf>,files:&mut usize, requests:&mut usize)->R<Value>{
 let dir=root.join("assets/private-factory-clone-qa");let man=dir.join("manifest.json");
 let j=read(&man,3<<20)?;must(j["schema"]==1&&j["mapSeed"]==139&&j["selected_roots"]==227,"unsupported source door clones")?;
 let mut fx=scene::load_fixture(&man,Path::new(""),true,false)?;
 let rows=j["instances"].as_array().ok_or("no source clone meshes")?;
 must(rows.len()==168 && fx.records.len()==rows.len()&&fx.source_scene=="Factory/authored-door-clones","incomplete door renders")?;
 let mut keys=BTreeSet::new();let vb=mesh.v.len();let ib=mesh.i.len();let db=draws.len();
 let dbu=u32::try_from(ib).map_err(|_|"Factory index count overflow")?;let vbu=u32::try_from(vb).map_err(|_|"Factory vertex count overflow")?;
 let triangles=fx.mesh.i.len()/3;let section_count=fx.draws.len();let mut kinds=BTreeMap::<String,u64>::new();
 for (r,s) in fx.records.iter_mut().zip(rows){
  let sl=index(&s["clone_slot"])?;must(sl<71&&rooms[sl]["sourceSlot"]==sl,"unbound clone slot")?;
  let doorway=s["clone_doorway"].as_str().ok_or("missing source doorway")?;let pref=s["clone_prefab"].as_str().ok_or("missing source prefab")?;
  let kind=s["clone_kind"].as_str().ok_or("missing source kind")?;
  let renderer=r["renderer_id"].as_str().ok_or("missing original mesh renderer")?;
  must(["connector","blocker"].contains(&kind)&&keys.insert((sl,doorway.to_owned(),renderer.to_owned())),"duplicate/unknown door clone")?;*kinds.entry(kind.into()).or_insert(0)+=1;
  let v0=index(&r["gpu_vertex_range"][0])?;let v1=index(&r["gpu_vertex_range"][1])?;
  let d0=index(&r["gpu_draw_range"][0])?;let d1=index(&r["gpu_draw_range"][1])?;
  must(v0<v1&&v1<=fx.mesh.v.len()&&d0<d1&&d1<=fx.draws.len(),"invalid clone section bounds")?;
  unique.insert(r["mesh_id"].as_str().ok_or("no source mesh")?.into());
  for (row,g) in r["submeshes"].as_array().ok_or("missing clone materials")?.iter().zip(&mut fx.draws[d0..d1]){
   if let Some(ref mut p)=g.tex{
    let id=row["material"]["texture_id"].as_str().ok_or("unbound clone texture")?;
    let old=known.entry(id.into()).or_insert_with(||p.clone());
    if old!=p {must(std::fs::metadata(&*old).map_err(|e|e.to_string())?.len()==std::fs::metadata(&*p).map_err(|e|e.to_string())?.len(),"cloned texture length differs")?;*p=old.clone();}
   }
  }
  r["gpu_vertex_range"]=json!([vb+v0,vb+v1]);r["gpu_draw_range"]=json!([db+d0,db+d1]);r["source_slot"]=sl.into();r["prefab"]=pref.into();r["doorway"]=doorway.into();
 }
 for v in &mut fx.draws{v.range=v.range.start.checked_add(dbu).ok_or("index offset overflow")?..v.range.end.checked_add(dbu).ok_or("index offset overflow")?;}
 for i in &mut fx.mesh.i{*i=i.checked_add(vbu).ok_or("vertex offset overflow")?;}
 mesh.bounds[0]=mesh.bounds[0].min(fx.mesh.bounds[0]); mesh.bounds[1]=mesh.bounds[1].max(fx.mesh.bounds[1]);
 mesh.normal_count+=fx.mesh.normal_count;mesh.tex_count+=fx.mesh.tex_count;mesh.zero+=fx.mesh.zero;mesh.complete_uv&=fx.mesh.complete_uv;
 mesh.v.append(&mut fx.mesh.v);mesh.i.append(&mut fx.mesh.i);draws.append(&mut fx.draws);records.append(&mut fx.records);*files+=fx.material_file_reads;*requests+=fx.material_requests;
 Ok(json!({"source":"seed139-door-prefab-world + post-generation GameObjects; private original renderer meshes, not collision geometry","renderer_instances":keys.len(),"by_kind":kinds,"sections":section_count,"triangles":triangles,"all_door_roots":227}))
}