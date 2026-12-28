//! Match an observed activation census and Unity's actual discovery order against mounted rooms.
//! A complete *mounted* set is not proof that generation itself has finished.
use super::{BoundGeometry,Discovery,Entity,Marker,R};
use std::collections::BTreeMap;

/// Captured at the same SpawnScrapInLevel call as discovery, including inactive clones.
#[derive(Clone,Copy)]
pub struct AtCall<'a> {
    pub owner:Entity,
    pub component:&'a str,
    pub active_in_hierarchy:bool,
    pub component_enabled:bool,
    pub spawn_used:bool,
    pub parent_world:Option<[f32;3]>,
}
impl BoundGeometry<'_> {
    /// Preserve the supplied discovery order exactly; never enumerate BTree/ECS order as Unity order.
    /// Only returns source-bound markers after proving coverage of all *mounted* clone keys and all
    /// observed active objects. A disabled behaviour on an active GameObject remains discoverable.
    pub fn bind_observed_call(&self,states:&[AtCall<'_>],order:&[Discovery<'_>])->R<Vec<Marker>>{
        if states.len()!=self.marker_count(){return Err("incomplete mounted-clone state census".into())}
        let mut index=BTreeMap::new();
        let mut active=0usize;
        for s in states {
            let b=self.resolve(s.owner,s.component)?;
            if index.insert((s.owner,s.component),s).is_some(){return Err("duplicate clone state".into())}
            active+=usize::from(s.active_in_hierarchy);
            match (b.authored.parent_world,s.parent_world){
                (Some(a),Some(p)) if a.into_iter().zip(p).all(|(x,y)|y.is_finite()&&(x-y).abs()<=0.0005)=>{},
                (None,None)=>{},
                _=>return Err("unverified marker parent world transform".into()),
            }
        }
        if order.len()!=active{return Err("missing or extra active discoveries at call".into())}
        self.inspect_discovery(Some(order))?;
        let mut bound=Vec::with_capacity(order.len());
        for d in order {
            let s=index.get(&(d.owner,d.component)).ok_or("discovery absent from clone census")?;
            if !s.active_in_hierarchy{return Err("discovery of an inactive GameObject".into())}
            let mut m=self.resolve(d.owner,d.component)?.authored.clone();
            m.active=s.active_in_hierarchy;
            m.enabled=s.component_enabled;
            m.used=s.spawn_used;
            m.world=d.world;
            m.parent_world=s.parent_world;
            bound.push(m);
        }
        Ok(bound)
    }
}
