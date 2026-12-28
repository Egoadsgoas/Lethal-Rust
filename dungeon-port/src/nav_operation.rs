//! Source build/area/link observations; no Unity-native carve, bake or traversal is impersonated.
use super::{*,nav_build_inputs::FactoryNavSource};
use rapier3d::na::{Quaternion,UnitQuaternion,Vector3};
#[derive(Clone,Debug)]
pub struct SourceVolume {pub slot:usize,pub component:String,pub kind:String,pub area:Option<u8>,pub center:[f64;3],pub axes:[[f64;3];3],pub half:[f64;3],pub authored_conditionals:usize,pub requires_stationarity:bool}
#[derive(Clone,Debug)]
pub struct SourceLink {pub slot:usize,pub component:String,pub from:[f64;3],pub to:[f64;3],pub bidirectional:bool,pub area:u8,pub cost:f64,pub authored_conditionals:usize}
pub struct RoomNavOperations{pub volumes:Vec<SourceVolume>,pub links:Vec<SourceLink>,pub source_mesh_modifiers:Vec<String>}
impl FactoryNavSource{
 pub fn operations(&self,w:&FactoryEcs,owner:Entity)->F<RoomNavOperations>{
    let tile=w.tiles.get(&owner).ok_or("not a materialized room")?;let slot=w.source_slot(owner).ok_or("missing source slot")?;
    let data=&self.source_document()["templates"][&tile.prefab];
    let q=tile.local_rotation;let r=UnitQuaternion::new_normalize(Quaternion::new(q[3],q[0],q[1],q[2]));let t=Vector3::from(tile.world_position);
    let vecv=|v:&Value|->F<Vector3<f64>>{let p:[f64;3]=serde_json::from_value(v.clone()).map_err(fail)?;check(p.iter().all(|n|n.is_finite()),"invalid source nav point")?;Ok(Vector3::from(p))};
    let pos=|v:&Value|->F<[f64;3]>{Ok((r*vecv(v)?+t).into())};let mut volumes=vec![];let mut links=vec![];let mut modifiers=vec![];
    for part in vec(data,"nav_components")?{let k=string(part,"kind")?;let id=string(part,"component")?;let layer=u8::try_from(int(part,"layer")?).map_err(fail)?;check(layer<32,"bad layer")?;
       let d=&part["fields"];let enabled=d["m_Enabled"]==1||d["m_Enabled"]==true;
       if part["active"]!=true||!enabled{continue;}
       let ctrl=vec(part,"source_controls")?.iter().filter(|v|v.as_str()!=Some(id)).count();
       if matches!(k,"NavMeshModifierVolume"|"NavMeshModifier"){
          if (35072u32&(1<<layer))==0 {continue;}
          let agents=vec(d,"m_AffectedAgents")?;if !(agents.iter().any(|a|*a==0)||agents.first().is_some_and(|a|*a == -1)){continue;}
          if k=="NavMeshModifier"{modifiers.push(id.to_owned());continue;}
       }
       if k=="OffMeshLink"{
          if d["m_AgentTypeID"]!=0 || d["m_Activated"]!=true {continue;}
          let ep=vec(part,"tile_endpoints")?;check(ep.len()==2&&ep.iter().all(Value::is_object),"link has unresolved endpoints")?;
          let l=SourceLink{slot,component:id.to_owned(),from:pos(&ep[0]["tile_position"])?,to:pos(&ep[1]["tile_position"])?,
            area:u8::try_from(int(d,"m_AreaIndex")?).map_err(fail)?,cost:d["m_CostOverride"].as_f64().filter(|v|v.is_finite()).ok_or("invalid link cost")?,bidirectional:d["m_BiDirectional"].as_bool().ok_or("invalid link direction")?,
            authored_conditionals:ctrl+ep.iter().map(|p|vec(p,"source_controls").map(|v|v.len())).collect::<F<Vec<_>>>()?.into_iter().sum::<usize>()};
          links.push(l);continue;
       }
       if !matches!(k,"NavMeshModifierVolume"|"NavMeshObstacle"){continue;}
       if k=="NavMeshObstacle"&&(d["m_Carve"]!=true||d["m_Shape"]!=1){continue;}
       let a=vec(part,"rotation_columns")?;check(a.len()==3 && part["normalized_shear"].as_f64().is_some_and(|v|v<1e-5),"unsupported source box shear")?;
       let axes=[(r*vecv(&a[0])?).into(),(r*vecv(&a[1])?).into(),(r*vecv(&a[2])?).into()];let half:[f64;3]=vecv(&part["world_half_extents"])?.into();
       check(half.into_iter().all(|v|v>0.),"zero nav box")?;
       volumes.push(SourceVolume{slot,component:id.to_owned(),kind:k.to_owned(),area:if k=="NavMeshModifierVolume"{Some(u8::try_from(int(d,"m_Area")?).map_err(fail)?)}else{None},center:pos(&part["tile_center"])?,axes,half,authored_conditionals:ctrl,requires_stationarity:k=="NavMeshObstacle"&&d["m_CarveOnlyStationary"]==true});
    }
    Ok(RoomNavOperations{volumes,links,source_mesh_modifiers:modifiers})
 }
}
impl SourceVolume{
 /// Exact segment vs this authored oriented world box. An intersection with a runtime obstacle
 /// is merely a conditional hazard; it is NOT evidence that a Unity native polygon was carved.
 pub fn intersects_segment(&self,a:[f64;3],b:[f64;3])->F<bool>{
    check(a.into_iter().chain(b).all(f64::is_finite),"nonfinite nav segment")?;
    let da=Vector3::from(a)-Vector3::from(self.center);let dv=Vector3::from(b)-Vector3::from(a);let(mut lo,mut hi)=(0f64,1f64);
    for i in 0..3{let n=Vector3::from(self.axes[i]);let x=da.dot(&n);let y=dv.dot(&n);let half=self.half[i];
       if y.abs()<1e-12 {if x.abs()>half{return Ok(false)}}else{let u=(-half-x)/y;let v=(half-x)/y;lo=lo.max(u.min(v));hi=hi.min(u.max(v));if lo>hi{return Ok(false)}}
    }Ok(true)
 }
 pub fn area_disallowed(&self,mask:u32)->bool {self.area.is_some_and(|a|a==1||a>=32||(mask&(1u32<<a))==0)}
}

