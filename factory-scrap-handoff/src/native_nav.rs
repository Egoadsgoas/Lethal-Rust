//! Conservative independent Recast-based native placement approximation for seed 139.
//! The diagnostic flags stay false. Only a source-bound, physically supported nearest
//! candidate becomes this separate native placement kind. No Unity hit/parity or enemy path.
use super::{BoundGeometry,Marker,R,native_round::NativeRound};
use lre_original_dungeon::placement::{FactoryEcs,SurfaceHit,nav_build_inputs::FactoryNavSource,
    nav_operation::SourceVolume,prop_visibility::FloorActivity,recast_reference::{RecastReference,ReferenceSample}};
use lre_original_scrap_port::{Source,Placed,PlacementSource,PreparedDrop,PreparedPose,NavQuery,Position};
use serde::Serialize;
use serde_json::Value;
use std::{path::Path,collections::{BTreeMap,BTreeSet}};

const ACTIVE_INPUT_SUM:u64=0x354701817a891552;
const ACTIVE_REFERENCE_SUM:u64=0x994b480d0ce666fa;
// Deterministic corruption/mixup check; full fresh SHA256 bake evidence is in the QA
// receipt. This is not a security primitive; actual vertices/faces/poses are re-bound below.
fn checksum(b:&[u8])->u64{b.iter().fold(0xcbf29ce484222325,|h,&v|(h^u64::from(v)).wrapping_mul(0x100000001b3))}
fn pinned(path:&Path,limit:usize,tag:u64)->R<Value>{
 let bytes=std::fs::read(path).map_err(|e|format!("{}: {e}",path.display()))?;
 if bytes.len()>limit||checksum(&bytes)!=tag{return Err(format!("wrong local active geometry/bake: {}",path.display()))}
 serde_json::from_slice(&bytes).map_err(|e|e.to_string())
}
fn finite(p:Position)->bool{p.into_iter().all(f32::is_finite)}
fn distance(a:Position,b:Position)->f32{a.into_iter().zip(b).map(|(x,y)|(x-y)*(x-y)).sum::<f32>().sqrt()}
fn same_marker(a:&Marker,b:&Marker)->bool{
 a.id==b.id&&a.enabled==b.enabled&&a.active==b.active&&a.group==b.group&&a.range==b.range&&
 a.copy_position==b.copy_position&&a.used==b.used&&a.world==b.world&&a.parent_world==b.parent_world
}
#[derive(Clone,Debug,Serialize)]
pub struct PlacementWitness {
 pub placement_kind:String,pub item:String,pub marker:String,pub raw_query:Option<Position>,
 pub max_distance:Option<f32>,pub polygon:Option<usize>,pub baked_point:Option<Position>,
 pub support:Position,pub support_collider:String,pub support_slot:usize,pub support_normal:Position,
 pub vertical_offset:f32,pub final_position:Position,pub candidates_checked:usize,
 pub excluded_candidates:BTreeMap<String,usize>,
}
pub struct NativePlacementRound{pub placements:Vec<Placed>,pub witnesses:Vec<PlacementWitness>}
pub struct NativeApprox<'w>{
 world:&'w FactoryEcs, markers:Vec<Marker>, reference:RecastReference,
 volumes:Vec<SourceVolume>, unresolved_modifier_slots:BTreeSet<usize>,
 height:f32,radius:f32,climb:f32,slope:f32,cell_height:f32,
}
impl<'w> NativeApprox<'w>{
 /// Validate BOTH known active meshes and current active physical floor. A static
 /// diagnostic or stale floor, mismatched source pose, disabled prop set, absent
 /// shape set, or different seed cannot produce even one native placement.
 pub fn bind(assets:&Path,g:&BoundGeometry<'w>,activity:&FloorActivity,input_path:&Path,baked_path:&Path)->R<Self>{
    let w=g.world;
    if w.certified_map_seed()!=Some(139)||w.tiles.len()!=71||w.probe_rays().len()!=1948{
       return Err("native approximation requires current seed139 post-generation collision set".into())
    }
    let input=pinned(input_path,20<<20,ACTIVE_INPUT_SUM)?;
    let baked=pinned(baked_path,2<<20,ACTIVE_REFERENCE_SUM)?;
    if input["schema"]!=1||input["mapSeed"]!=139||input["fullBake"]!=false||
       baked["privateDiagnostic"]!=true||baked["actualUnityNavMesh"]!=false||baked["runtimeSpawnAllowed"]!=false||
       baked["unitySamplePositionVerified"]!=false||baked["backend"]["name"]!="Recast"||baked["backend"]["license"]!="Zlib"||
       baked["profile"]!="radius-third-sensitivity"||
       baked["input_triangles"]!=input["input_triangles"]||input["input_triangles"]!=127833
       {return Err("wrong native geometry/bake pair or misleading Unity provenance".into())}
    // Godot normalizes JSON integer tokens and writes floats with slightly fewer digits.
    // Compare serialized source agent semantics; exact input and output bytes are pinned above.
    for key in ["agentRadius","agentHeight","agentClimb","agentSlope","agentTypeID","cellSize","tileSize","manualCellSize","manualTileSize","minRegionArea"]{
       let a=input["agentSettings"][key].as_f64().ok_or("missing input source agent parameter")?;
       let b=baked["source_project_agent"][key].as_f64().ok_or("missing baked source agent parameter")?;
       if (a-b).abs()>1e-10{return Err(format!("source agent parameter changed: {key}"))}
    }
    let source=FactoryNavSource::load(assets)?;
    let rows=input["rooms"].as_array().ok_or("no active-room input")?;
    let mut by_slot=BTreeMap::new();
    for row in rows{let slot=row["slot"].as_u64().ok_or("bad baked room slot")? as usize;if by_slot.insert(slot,row).is_some(){return Err("duplicate baked room".into())}}
    if by_slot.len()!=w.tiles.len(){return Err("incomplete active-room input".into())}
    let slots:BTreeSet<_>=serde_json::from_value::<Vec<usize>>(baked["slots"].clone()).map_err(|e|e.to_string())?.into_iter().collect();
    if slots!=by_slot.keys().copied().collect(){return Err("reference slots disagree with the actual floor".into())}
    let mut total=0usize;let mut volumes=Vec::new();let mut modifiers=BTreeSet::new();
    for (&entity,tile) in &w.tiles{
       let slot=w.source_slot(entity).ok_or("missing actual room slot")?;
       let row=*by_slot.get(&slot).ok_or("actual room absent from bake")?;
       let pos: [f64;3]=serde_json::from_value(row["world_position"].clone()).map_err(|e|e.to_string())?;
       let rot: [f64;4]=serde_json::from_value(row["local_rotation"].clone()).map_err(|e|e.to_string())?;
       if row["prefab"]!=tile.prefab||pos.into_iter().zip(tile.world_position).any(|(a,b)|(a-b).abs()>1e-9)||rot.into_iter().zip(tile.local_rotation).any(|(a,b)|(a-b).abs()>1e-10){return Err(format!("stale room {slot} transform/prefab; {:?} / {:?}, {:?} / {:?}, {:?} / {:?}",row["prefab"],tile.prefab,pos,tile.world_position,rot,tile.local_rotation))}
       let authored=source.source_for_active_room(assets,w,entity,activity)?;
       let actual:Vec<_>=authored.diagnostic_sets().collect();
       let recorded=row["sets"].as_array().ok_or("no input face sets")?;
       if actual.len()!=recorded.len(){return Err(format!("room {slot} active prop mesh set differs"))}
       for ((renderer,mesh,layer,kind,vertices,faces),r) in actual.into_iter().zip(recorded){
          let vv:Vec<[f32;3]>=serde_json::from_value(r["vertices"].clone()).map_err(|e|e.to_string())?;
          let ff:Vec<[u32;3]>=serde_json::from_value(r["faces"].clone()).map_err(|e|e.to_string())?;
          if r["renderer"]!=renderer||r["mesh"]!=mesh||r["layer"]!=layer||r["kind"]!=format!("{kind:?}")||vv!=vertices||ff!=faces{
             return Err(format!("room {slot} exact active mesh data differs for {renderer}"))
          }total+=faces.len();
       }
       let ops=source.operations(w,entity)?;
       // The diagnostic Recast backend has no source-area assignment, dynamic carve or
       // offmesh-link parity. Do not silently include the affected area-13 mesh rooms.
       // For sources with a known disallowed box or conditional carve, reject samples
       // inside its authored volume (conservative false negatives are acceptable).
       if !ops.source_mesh_modifiers.is_empty(){modifiers.insert(slot);}
       volumes.extend(ops.volumes);
    }
    if total!=127833{return Err(format!("active bake input triangle census differed: {total}"))}
    let reference=RecastReference::load(baked_path)?;
    if reference.polygon_count()!=4594{return Err("active native polygon census differs".into())}
    let n=&baked["recast_parameters"];let f=|k:&str|->R<f32>{n[k].as_f64().map(|x|x as f32).filter(|x|x.is_finite()&&*x>0.).ok_or_else(||format!("invalid native bake {k}"))};
    let (height,radius,climb,slope,cell_height)=(f("height")?,f("radius")?,f("climb")?,f("slope")?,f("cell_height")?);
    if height<2.*radius||slope>=89.||cell_height>=climb{return Err("invalid source-scaled nav support envelope".into())}
    let mut active=g.generated_active(activity)?;
    active.sort_by(|a,b|(a.slot,a.component).cmp(&(b.slot,b.component)));
    let markers=active.iter().map(|a|a.initial_marker()).collect();
    Ok(Self{world:w,reference,markers,volumes,unresolved_modifier_slots:modifiers,height,radius,climb,slope,cell_height})
 }
 fn support(&self,p:Position,require_nav_clearance:bool,area_mask:i32)->R<(SurfaceHit,usize)>{
    if !finite(p){return Err("nonfinite candidate".into())}
    let up=if require_nav_clearance{self.cell_height*2.}else{self.cell_height};
    let ray=[p[0],p[1]+up,p[2]];
    let h=self.world.raycast(ray,[0.,-1.,0.],up+self.climb,u32::MAX,None)?
       .ok_or("no active physical ground support")?;
    if h.distance_m<=1e-5||h.normal[1]<self.slope.to_radians().cos(){return Err("initial penetration or nonwalkable floor normal".into())}
    let slot=self.world.source_slot(self.world.collider_components.get(&h.entity).ok_or("unowned support collider")?.owner).ok_or("unknown physical support room")?;
    if require_nav_clearance {
       if self.unresolved_modifier_slots.contains(&slot){return Err("unresolved excluded mesh area in support room".into())}
       let a=p.map(f64::from);let b=h.point.map(f64::from);
       for v in &self.volumes{if (v.area_disallowed(area_mask as u32)||v.requires_stationarity)&&v.intersects_segment(a,b)?{return Err("source modifier/carve hazard".into())}}
       // Agent dimensions and voxel tolerance come from the actual local Recast bake,
       // not chosen to fit a particular item. Reject overlap with active physical model.
       let center=[h.point[0],h.point[1]+self.height*0.5+self.cell_height,h.point[2]];
       if !self.world.overlaps_player_capsule(center,self.radius,self.height,u32::MAX)?.is_empty(){return Err("actual source capsule clearance blocked".into())}
    }
    Ok((h,slot))
 }
 fn nav(&self,q:NavQuery)->R<(ReferenceSample,SurfaceHit,usize,usize,BTreeMap<String,usize>)>{
    if q.area_mask!=-8193||!q.max_distance.is_finite()||q.max_distance<=0.||!finite(q.center_before_random)||!finite(q.query_position){return Err("unsupported stock nav query".into())}
    let candidates=self.reference.approximation_candidates(q.query_position,q.max_distance)?;
    let mut rejected=BTreeMap::<String,usize>::new();
    for (i,s) in candidates.iter().enumerate(){
       match self.support(s.point,true,q.area_mask){
          Ok((hit,slot))=>{
             if distance(hit.point,q.query_position)>q.max_distance+0.0001{*rejected.entry("physical support outside original radius".into()).or_default()+=1;continue}
             return Ok((s.clone(),hit,slot,i+1,rejected))
          },
          Err(e)=>{*rejected.entry(e).or_default()+=1;}
       }
    }
    Err(format!("no physically admitted native nav candidate within original radius {} at {:?}; {} genuine polygons examined: {:?}",q.max_distance,q.query_position,candidates.len(),rejected))
 }
 fn place_one(&self,source:&Source,round:&NativeRound,d:&PreparedDrop)->R<(Placed,PlacementWitness)>{
    let marker=self.markers.get(d.marker_index).ok_or("unbound source marker index")?;
    if marker.id!=d.marker{return Err("prepared marker identity changed".into())}
    let (world,kind,record)=match &d.pose{
       PreparedPose::Direct{world,source:kind}=>{
          let (support,slot)=self.support(*world,false,-8193)?;
          (*world,kind.clone(),PlacementWitness{placement_kind:"OriginalDirectAnchor".into(),item:d.item.clone(),marker:d.marker.clone(),raw_query:None,max_distance:None,polygon:None,baked_point:None,support:support.point,support_collider:support.original_collider,support_slot:slot,support_normal:support.normal,vertical_offset:0.,final_position:*world,candidates_checked:0,excluded_candidates:BTreeMap::new()})
       },
       PreparedPose::Nav{query,vertical_offset}=>{
          if marker.copy_position||!vertical_offset.is_finite(){return Err("wrong source nav offset/marker".into())}
          let (sample,support,slot,n,rejected)=self.nav(*query)?;
          // Native placement chooses the real physical support height. Preserve the
          // source Item vertical offset; this is not the Unity NavMesh hit calculation.
          let p=[support.point[0],support.point[1]+*vertical_offset,support.point[2]];
          if !finite(p){return Err("nonfinite native placement".into())}
          (p,PlacementSource::NativeRecastSupportApprox,PlacementWitness{placement_kind:"NativeRecastSupportApprox".into(),item:d.item.clone(),marker:d.marker.clone(),raw_query:Some(query.query_position),max_distance:Some(query.max_distance),polygon:Some(sample.face),baked_point:Some(sample.point),support:support.point,support_collider:support.original_collider,support_slot:slot,support_normal:support.normal,vertical_offset:*vertical_offset,final_position:p,candidates_checked:n,excluded_candidates:rejected})
       }
    };
    let p=Placed{roster_index:d.roster_index,item:d.item.clone(),prefab:d.prefab.clone(),marker:d.marker.clone(),world,source:kind,individual_initial_scrap_value:d.individual_initial_scrap_value,synchronized_scrap_value:d.synchronized_scrap_value};
    source.bind_drop(round.level_id(),&p)?;
    Ok((p,record))
 }
 fn validate_round(&self,round:&NativeRound)->R<()>{
    if round.map_seed()!=139||round.markers().len()!=self.markers.len()||!round.markers().iter().zip(&self.markers).all(|(a,b)|same_marker(a,b))||round.prepared().missing_markers!=0||round.prepared().null_items!=0{return Err("native loot round not bound to complete active marker order".into())}Ok(())
 }
 /// Diagnose each candidate without admitting or spawning anything. This deliberately
 /// exposes only evidence/errors, not partial actor placements.
 pub fn inspect(&self,source:&Source,round:&NativeRound)->R<Vec<(String,R<PlacementWitness>)>>{
    self.validate_round(round)?;
    Ok(round.prepared().spawned.iter().map(|d|(d.marker.clone(),self.place_one(source,round,d).map(|(_,w)|w))).collect())
 }
 /// Transactional: incomplete query/identity/support means zero admitted placements.
 /// The actor owner must ALSO validate exact item extents/overlap, value, and model, and
 /// stage the complete world mutation; this proves support, not all physical item shapes.
 pub fn resolve_complete(&self,source:&Source,round:&NativeRound)->R<NativePlacementRound>{
    self.validate_round(round)?;
    let mut placements=Vec::new();let mut witnesses=Vec::new();
    for d in &round.prepared().spawned{
       let(p,w)=self.place_one(source,round,d).map_err(|e|format!("{} / {}: {e}",d.item,d.marker))?;
       placements.push(p);witnesses.push(w);
    }
    Ok(NativePlacementRound{placements,witnesses})
 }
}
