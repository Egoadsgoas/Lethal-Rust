//! Differential gate for the unpruned branch graph. Compares locally generated original
//! managed-method traces (using System.Numerics adapters); this is NOT a live Unity capture.
use super::{BranchPass, Value};
#[derive(Debug)]
pub struct MatchedProxyRooms {
    sources:Vec<(usize,String)>,
}
impl MatchedProxyRooms {
    pub fn iter(&self)->impl Iterator<Item=(usize,&str)> {
        self.sources.iter().map(|(slot,id)|(*slot,id.as_str()))
    }
}
#[derive(Debug)]
pub struct Difference{pub request:Option<usize>,pub field:String}
fn vector(g:&Value,s:&Value, n:usize,quat:bool)->Option<f64>{
    let(a,b)=(g.as_array()?,s.as_array()?);
    if a.len()!=n || b.len()!=n{return None}
    let mut dot=0.;
    for i in 0..n {dot+=a[i].as_f64()?*b[i].as_f64()?;}
    let sign=if quat && dot<0.{-1.}else{1.};
    let mut delta=0.0f64;
    for i in 0..n{delta=delta.max((a[i].as_f64()? - sign*b[i].as_f64()?).abs())}
    Some(delta)
}
impl BranchPass {
    /// Returns only proxy room identities, never physics/InstanceIDs, object order or loot.
    /// No decision tolerance: queue sizes, attempts, connections and following RNG must match exactly.
    pub fn check_managed_capture(&self,capture:&Value)->Result<MatchedProxyRooms,Difference>{
        let diff=|request,field:&str|Difference{request,field:field.to_owned()};
        let g=serde_json::to_value(self).map_err(|_|diff(None,"serialize replay"))?;
        for key in ["dungeonSeed","mainCount","budgets"] {
            if g.get(key)!=capture.get(key){return Err(diff(None,key))}
        }
        let sr=capture["requests"].as_array().ok_or_else(||diff(None,"requests"))?;
        let gr=g["requests"].as_array().ok_or_else(||diff(None,"replay requests"))?;
        // 50 micrometres per length component, 0.00005 per unit quaternion component.
        const TOL:f64=0.00005;
        for (i,(a,b)) in gr.iter().zip(sr).enumerate(){
            let err=|k|diff(Some(i),k);
            for k in ["mainSlot","branchId","plannedDepth","j","parent","sets","pairs","attempts","draws"]{
                if a.get(k)!=b.get(k){return Err(err(k))}
            }
            if a["normalizedDepth"].as_f64().map(|n|(n as f32).to_bits())!=b["normalizedDepth"].as_f64().map(|n|(n as f32).to_bits()){
                return Err(err("normalizedDepth"))
            }
            let a=a.get("accepted").ok_or_else(||err("accepted"))?;
            let b=b.get("accepted").ok_or_else(||err("accepted"))?;
            if a.is_null()!=b.is_null(){return Err(err("accepted"))}
            if a.is_null(){continue}
            for k in ["slot","prefab","tile","tileSet","previousDoor","incomingDoor","sourceSocket","consumedDraws"]{
                if a.get(k)!=b.get(k){return Err(err(k))}
            }
            for (k,n,q) in [("positionLocalToRoot",3,false),("rotationLocalToRoot",4,true),("worldSocketPointLocalToRoot",3,false)]{
                if !vector(&a[k],&b[k],n,q).is_some_and(|d|d<=TOL){return Err(err(k))}
            }
            for k in ["center","extents"]{
                if !vector(&a["proxyBounds"][k],&b["proxyBounds"][k],3,false).is_some_and(|d|d<=TOL){return Err(err(k))}
            }
        }
        if gr.len()!=sr.len(){return Err(diff(Some(gr.len().min(sr.len())),"request count"))}
        for k in ["totalCount","consumedDraws","nextDrawBits"]{
            if g.get(k)!=capture.get(k){return Err(diff(None,k))}
        }
        let sources:Vec<_>=self.budgets.iter().map(|b|(b.main_slot,b.original_tile.clone()))
            .chain(self.requests.iter().filter_map(|r|r.accepted.as_ref()).map(|r|(r.slot,r.prefab.clone()))).collect();
        if sources.len()!=self.total_count || sources.iter().enumerate().any(|(i,(slot,_))|i!=*slot){
            return Err(diff(None,"non-contiguous original room identities"))
        }
        Ok(MatchedProxyRooms{sources})
    }
}
