//! Source mesh inputs, NOT the baked Unity NavMesh. No conversion to a gameplay NavMesh hit.
//! This intentionally ignores controlled renderers/obstacles for a conservative static-geometry diagnostic.
use super::*;
use rapier3d::parry::{query::PointQuery,shape::Triangle};
use std::collections::BTreeMap;
#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub enum BuildSourceKind { SerializedMesh, AuthoredProBuilderFaces }
struct FaceSet{renderer:String, mesh:String, layer:u8,kind:BuildSourceKind,vertices:Vec<[f32;3]>,faces:Vec<[u32;3]>}
pub struct RoomBuildGeometry{pub slot:usize,pub prefab:String,sets:Vec<FaceSet>,pub source_candidates:usize}
#[derive(Clone,Debug)]
pub struct SourceMeshProjection{pub slot:usize,pub renderer:String,pub original_mesh:String,pub layer:u8,pub kind:BuildSourceKind,pub face:usize,pub point:[f32;3],pub distance:f32}
pub struct FactoryNavSource{doc:Value}
impl FactoryNavSource{
 pub(super) fn source_document(&self)->&Value{&self.doc}
 pub fn load(assets:&Path)->F<Self>{
    let doc=read(&assets.join("private-factory-fixtures/factory-nav-collect-sources.json"))?;
    check(doc["schema"]==1&&doc["dungeon_root"]=="level4:323"&&doc["navmask"]==35072&&doc["geometry"]=="RenderMeshes"&&doc["collection"]=="Children"&&doc["project_settings_source"]=="globalgamemanagers:14", "wrong original Factory NavMesh build source")?;
    check(doc["original_project_settings"]["m_Settings"].as_array().is_some_and(|s|s.len()==1&&s[0]["agentTypeID"]==0),"unexpected original agent list")?;
    Ok(Self{doc})
 }
 pub fn source_for_room(&self,assets:&Path,world:&FactoryEcs,owner:Entity)->F<RoomBuildGeometry>{
    self.gather(assets,world,owner,None)
 }
 /// Includes live DunGen-controlled room meshes only if all named controls were resolved.
 /// Native animators, movable agents/obstacles, modifiers and door-template geometry remain separate.
 pub fn source_for_active_room(&self,assets:&Path,world:&FactoryEcs,owner:Entity,activity:&prop_visibility::FloorActivity)->F<RoomBuildGeometry>{
    self.gather(assets,world,owner,Some(activity))
 }
 fn gather(&self,assets:&Path,world:&FactoryEcs,owner:Entity,activity:Option<&prop_visibility::FloorActivity>)->F<RoomBuildGeometry>{
    let t=world.tiles.get(&owner).ok_or("not a materialized Factory room")?;
    let slot=world.source_slot(owner).ok_or("missing source slot")?;
    let meta=&self.doc["templates"][&t.prefab];let rows=vec(meta,"renderers")?;
    let file=full_floor::manifest_for_room(assets,&t.prefab)?;let fixture=read(&file)?;
    let records=vec(&fixture,"instances")?.iter().map(|r|Ok((string(r,"renderer_id")?,r))).collect::<F<BTreeMap<_,_>>>()?;
    let quat=rapier3d::na::UnitQuaternion::new_normalize(rapier3d::na::Quaternion::new(t.local_rotation[3] as f32,t.local_rotation[0] as f32,t.local_rotation[1] as f32,t.local_rotation[2] as f32));
    let mut sets=Vec::new();
    for row in rows{
       let layer=u8::try_from(int(row,"layer")?).map_err(fail)?;
       check(layer<32 && (35072u32 & (1u32<<layer))!=0,"surface layer outside source build mask")?;
       if row["renderer_enabled"]!=true || row["own_agent_or_obstacle"]!=false || row["fixture_mesh"].is_null(){continue;}
       let controls=vec(row,"source_controls")?;
       if let Some(mask)=activity {
           if mask.at(world,owner,string(row,"object")?)?!=prop_visibility::State::Active ||
              !controls.iter().all(|x|x.as_str().is_some_and(|id|mask.resolved_prop_control(slot,id))){continue}
       }else if row["hierarchy_active"]!=true||!controls.is_empty(){continue}
       let id=string(row,"renderer")?;let mesh=string(row,"fixture_mesh")?;
       let r=*records.get(id).ok_or("no local render fixture for a listed build source")?;
       check(r["transform_id"]==row["transform"] && r["instance_id"]==row["object"] && r["mesh_filter_id"]==row["mesh_filter"] && r["geometry"]["source_id"]==mesh && r["mesh_in_world_space"]==false,"misbound source mesh")?;
       let ancestry=if r["tile_relative_ancestry"].is_array(){vec(r,"tile_relative_ancestry")?}else{vec(r,"ancestry")?};
       check(ancestry.first().is_some_and(|n|n["object_id"]==t.prefab) && ancestry.last().is_some_and(|n|n["id"]==r["transform_id"]) && (activity.is_some() || ancestry.iter().all(|n|n["active"]==true)),"unexpected build source hierarchy")?;
       let m=chain(ancestry)?;let g=&r["geometry"];
       let kind=if row["native_mesh"].is_null(){BuildSourceKind::AuthoredProBuilderFaces}else{
         check(row["native_mesh"]==mesh,"serialized mesh disagrees with imported geometry")?;BuildSourceKind::SerializedMesh};
       let (coords,faces)=bounded_obj(file.parent().unwrap(),string(g,"mesh")?,int(g,"vertices")? as usize,int(g,"triangles")? as usize)?;
       let vertices=coords.into_iter().map(|p|{
          let a=point(m,p);let d=quat*Vector::new(a[0] as f32,a[1] as f32,a[2] as f32);
          [t.world_position[0] as f32+d.x,t.world_position[1] as f32+d.y,t.world_position[2] as f32+d.z]
       }).collect();
       sets.push(FaceSet{renderer:id.to_owned(),mesh:mesh.to_owned(),layer,kind,vertices,faces});
    }
    Ok(RoomBuildGeometry{slot,prefab:t.prefab.clone(),sets,source_candidates:rows.len()})
 }
}
impl RoomBuildGeometry{
 /// Private diagnostic bake input: this enumerates original faces and keeps source provenance.
 /// It is not a trusted gameplay navigation surface.
 #[doc(hidden)]
 pub fn diagnostic_sets(&self)->impl Iterator<Item=(&str,&str,u8,BuildSourceKind,&[[f32;3]],&[[u32;3]])> {
    self.sets.iter().map(|s|(s.renderer.as_str(),s.mesh.as_str(),s.layer,s.kind,s.vertices.as_slice(),s.faces.as_slice()))
 }
 pub fn geometry_counts(&self)->(usize,usize){(self.sets.len(),self.sets.iter().map(|s|s.faces.len()).sum())}
 /// Closest geometric point on two-sided, directly authored source triangles, inclusive radius.
 /// NOT a walkability / area / clearance / NavMesh.SamplePosition / connected-island answer.
 pub fn nearest_mesh_point(&self,world:[f32;3],max_distance:f32)->F<Option<SourceMeshProjection>>{
    check(max_distance.is_finite()&&max_distance>=0.&&world.into_iter().all(f32::is_finite),"invalid source surface query")?;
    let p=Point::from(world);let mut best=None;let mut limit=max_distance;
    for s in &self.sets{for(i,f)in s.faces.iter().enumerate(){
       let [a,b,c]=f.map(|j|Point::from(s.vertices[j as usize]));let tri=Triangle::new(a,b,c);
       if tri.normal().is_none(){continue;}
       let hit=tri.project_local_point(&p,false).point;let d=(hit-p).norm();
       if d.is_finite() && (d<limit || (best.is_none()&&d<=limit)){
          limit=d;best=Some(SourceMeshProjection{slot:self.slot,renderer:s.renderer.clone(),original_mesh:s.mesh.clone(),layer:s.layer,kind:s.kind,face:i,point:[hit.x,hit.y,hit.z],distance:d});
       }
    }}
    Ok(best)
 }
}

