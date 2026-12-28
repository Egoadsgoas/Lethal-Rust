//! Stable native room slot / source component order. Each marker is admitted
//! by the real FactoryEcs and its independently matched active census.
//! Missing navigation is explicit; a direct-input-only plan never spawns actors.
use super::{BoundGeometry,Marker,R};
use lre_original_dungeon::placement::prop_visibility::FloorActivity;
use lre_original_scrap_port::{Source, PreparedRound,Placed,PreparedPose,native_order::independent_native_plan};
pub struct NativeRound {
    map_seed:i32,
    level_id:String,
    markers:Vec<Marker>,
    direct_inputs:usize,
    nav_inputs:usize,
    prepared:PreparedRound,
}
impl NativeRound{
    pub fn from_generated_floor(g:&BoundGeometry<'_>,activity:&FloorActivity,source:&Source,level_id:&str)->R<Self>{
        let map_seed=g.world.certified_map_seed().ok_or("unadmitted native Factory")?;
        let mut active=g.generated_active(activity)?;
        active.sort_by(|a,b|(a.slot,a.component).cmp(&(b.slot,b.component)));
        let direct_inputs=active.iter().filter(|a|a.direct_anchor().is_some()).count();
        let nav_inputs=active.len()-direct_inputs;
        let markers:Vec<_>=active.iter().map(|a|a.initial_marker()).collect();
        let prepared=independent_native_plan(source,level_id,map_seed,&markers)?;
        for p in &prepared.spawned{
            if let PreparedPose::Direct{world,..}=&p.pose{
                let a=active.get(p.marker_index).ok_or("native marker index outside admitted floor")?;
                if a.source.id!=p.marker||a.direct_anchor()!=Some(*world){return Err("native direct marker did not retain the actual source anchor".into())}
            }
        }
        Ok(Self{map_seed,level_id:level_id.into(),markers,direct_inputs,nav_inputs,prepared})
    }
    pub fn map_seed(&self)->i32{self.map_seed}
    pub fn level_id(&self)->&str{&self.level_id}
    pub fn markers(&self)->&[Marker]{&self.markers}
    pub fn direct_inputs(&self)->usize{self.direct_inputs}
    pub fn nav_inputs(&self)->usize{self.nav_inputs}
    pub fn prepared(&self)->&PreparedRound{&self.prepared}
    pub fn pending_nav(&self)->usize{
        self.prepared.spawned.iter().filter(|p|matches!(&p.pose,PreparedPose::Nav{..})).count()
    }
    /// Only a complete round with no unresolved nav queries may pass this early gate.
    /// No replacement type or missed placement is synthesized.
    pub fn direct_placements_if_complete(&self,source:&Source)->R<Vec<Placed>>{
        if self.pending_nav()!=0{return Err(format!("{} unresolved actual navigation queries; physical loot admission blocked",self.pending_nav()))}
        if self.prepared.missing_markers!=0{return Err(format!("{} planned drops lack actual marker inputs; physical admission blocked",self.prepared.missing_markers))}
        if self.prepared.null_items!=0{return Err(format!("{} planned entries lack an actual Item; physical admission blocked",self.prepared.null_items))}
        self.prepared.spawned.iter().map(|drop|{
            let p=drop.direct_only().ok_or("unresolved prepared placement")?;
            source.bind_drop(&self.level_id,&p)?;
            Ok(p)
        }).collect()
    }
}
