//! Consumes ordered NavMesh.SamplePosition observations; never substitutes a generated hit/miss.
//! The caller supplies the generation's validated marker enumeration and observed pre-call RNG.
//! This validates a capture, not its origin or parity of a native navmesh.
use super::{run,Context,Item,Level,Marker,NativeNavResult,NavQuery,Outcome,Position,R,SeededRandom};
use serde::{Deserialize,Serialize};
use std::cell::{Cell,RefCell};

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(tag="kind",content="world",rename_all="snake_case",deny_unknown_fields)]
pub enum Answer { Hit(Position), Miss }

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Observation {
    /// Bound per-room component key, not a shared prefab id or a fresh network id.
    pub marker: String,
    pub center: Position,
    pub query: Position,
    pub max_distance: f32,
    pub area_mask: i32,
    pub result: Answer,
}
impl Observation {
    fn resolve(&self,marker:&Marker,q:NavQuery)->R<NativeNavResult>{
        if self.marker!=marker.id || self.center!=q.center_before_random || self.query!=q.query_position ||
            self.max_distance!=q.max_distance || self.area_mask!=q.area_mask ||
            !self.max_distance.is_finite() || self.max_distance<0. ||
            !self.query.into_iter().chain(self.center).all(f32::is_finite){
            return Err("recorded marker, query coordinates, radius or area mask differ".into());
        }
        match self.result {
            Answer::Miss=>Ok(NativeNavResult::ObservedMiss),
            Answer::Hit(p)=>{
                if !p.into_iter().all(f32::is_finite){return Err("nonfinite recorded NavMesh hit".into());}
                let distance=p.into_iter().zip(self.query).map(|(a,b)|(f64::from(a)-f64::from(b)).powi(2)).sum::<f64>().sqrt();
                if distance>f64::from(self.max_distance)+0.0005 {return Err("recorded hit outside the requested radius".into());}
                Ok(NativeNavResult::ObservedHit(p))
            }
        }
    }
}

/// Validates every callback in order. Missing, mismatched and *surplus* records all roll back
/// the value/selection RNG and expose no placements. An actual recorded miss is distinct.
pub fn run_captured(rng:&mut SeededRandom,level:&Level,items:&[Item],context:Context,
                    ordered_markers:&[Marker],records:&[Observation])->R<Outcome>{
    let mut staged=rng.clone();
    let index=Cell::new(0_usize);
    let bad=RefCell::new(None);
    let result=run(&mut staged,level,items,context,ordered_markers,|m,q|{
        let i=index.get();
        let answer=records.get(i).ok_or_else(||"missing recorded callback".to_string()).and_then(|row|row.resolve(m,q));
        match answer{
            Ok(v)=>{index.set(i+1);v},
            Err(why)=>{*bad.borrow_mut()=Some(format!("NavMesh callback {i}: {why}")); NativeNavResult::NotObserved}
        }
    });
    if let Some(reason)=bad.into_inner(){return Err(reason)}
    let out=result?;
    if index.get()!=records.len(){return Err(format!("{} surplus NavMesh callbacks",records.len()-index.get()));}
    *rng=staged;
    Ok(out)
}
