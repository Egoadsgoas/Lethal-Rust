//! Offline checks for a locally baked Recast diagnostic. Not authentic Unity navigation or spawn evidence.
use super::*;
use rapier3d::parry::{shape::Triangle,query::PointQuery};
use std::collections::{BTreeMap,VecDeque};
#[derive(Clone,Debug)]
pub struct ReferenceSample {pub face:usize,pub point:[f32;3],pub distance:f32}
pub struct RecastReference {v:Vec<Point<f32>>,f:Vec<[usize;3]>,edges:Vec<Vec<(usize,[usize;2])>>}
impl RecastReference {
 pub fn load(path:&Path)->F<Self>{
    check(std::fs::metadata(path).map_err(fail)?.len()<=20_000_000,"oversized diagnostic data")?;let d=read(path)?;
    check(d["schema"]==1 && d["privateDiagnostic"]==true && d["actualUnityNavMesh"]==false && d["runtimeSpawnAllowed"]==false && d["mapSeed"]==139 && d["backend"]["name"]=="Recast" && d["backend"]["license"]=="Zlib","not a local nav reference")?;
    let points:Vec<[f32;3]>=serde_json::from_value(d["vertices"].clone()).map_err(fail)?;let f:Vec<[usize;3]>=serde_json::from_value(d["polygons"].clone()).map_err(fail)?;
    check(points.len()>=3 && !f.is_empty() && points.iter().flatten().all(|v|v.is_finite()&&v.abs()<1e6),"invalid nav reference vertices")?;
    let v:Vec<_>=points.into_iter().map(Point::from).collect();let mut owners:BTreeMap<[usize;2],Vec<usize>>=BTreeMap::new();
    for(i,face)in f.iter().enumerate(){check(face.iter().all(|&x|x<v.len()),"invalid nav index")?;let [a,b,c]=face.map(|j|v[j]);check(Triangle::new(a,b,c).normal().is_some(),"degenerate nav face")?;
       for j in 0..3{let(a,b)=(face[j],face[(j+1)%3]);owners.entry([a.min(b),a.max(b)]).or_default().push(i);}
    }
    let mut edges=vec![vec![];f.len()];for(e,m)in owners{check(m.len()<=2,"ambiguous nonmanifold navigation portal")?;if m.len()==2{edges[m[0]].push((m[1],e));edges[m[1]].push((m[0],e));}}
    Ok(Self{v,f,edges})
 }
 /// Nearest polygon of this particular diagnostic. Never yields gameplay NativeNavResult.
 pub fn nearest(&self,point:[f32;3],radius:f32)->F<Option<ReferenceSample>>{
    check(radius.is_finite()&&radius>=0.&&point.into_iter().all(f32::is_finite),"invalid reference radius/point")?;
    let src=Point::from(point);let mut best=None;let mut limit=radius;
    for (i,p) in self.f.iter().enumerate(){let [a,b,c]=p.map(|j|self.v[j]);let h=Triangle::new(a,b,c).project_local_point(&src,false).point;
       let d=(h-src).norm(); if d.is_finite() && (d<limit || (best.is_none()&&d<=limit)){limit=d;best=Some(ReferenceSample{face:i,point:[h.x,h.y,h.z],distance:d});}
    }Ok(best)
 }
 /// Reachability across genuine shared edges. A corridor is connected, not an optimal/funnel path.
 /// No links are inferred for adjacent different IDs, and no movement character is inserted.
 pub fn corridor(&self,from:[f32;3],to:[f32;3],max_snap:f32)->F<Option<(Vec<usize>,Vec<[f32;3]>)>>{
    let (Some(a),Some(b))=(self.nearest(from,max_snap)?,self.nearest(to,max_snap)?) else{return Ok(None)};
    let mut q=VecDeque::from([a.face]);let mut prev=BTreeMap::from([(a.face,None)]);
    while let Some(i)=q.pop_front(){if i==b.face{break}for &(j,p)in &self.edges[i]{if let std::collections::btree_map::Entry::Vacant(k)=prev.entry(j){k.insert(Some((i,p)));q.push_back(j);}}}
    if !prev.contains_key(&b.face){return Ok(None)}
    let mut portals=vec![];let mut polys=vec![b.face];let mut k=b.face;
    while let Some((j,p))=prev[&k]{let m=(self.v[p[0]].coords+self.v[p[1]].coords)*0.5;portals.push([m.x,m.y,m.z]);polys.push(j);k=j;}
    polys.reverse();portals.reverse();let mut out=vec![a.point];out.extend(portals);out.push(b.point);Ok(Some((polys,out)))
 }
 pub fn polygon_count(&self)->usize{self.f.len()}
}


#[path="recast_approx_candidates.rs"] mod recast_approx_candidates;
