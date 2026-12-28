//! Nearest candidate sampling of explicitly diagnostic, source-bound Recast polygons.
//! Actual support/carve/area checks are still required by the *caller*. No Unity result.
use super::*;
impl RecastReference {
 pub fn approximation_candidates(&self,point:[f32;3],radius:f32)->F<Vec<ReferenceSample>>{
    check(radius.is_finite()&&radius>=0.&&point.into_iter().all(f32::is_finite),"invalid reference radius/point")?;
    let src=Point::from(point);let mut out=Vec::new();
    for(i,p) in self.f.iter().enumerate(){let [a,b,c]=p.map(|j|self.v[j]);let h=Triangle::new(a,b,c).project_local_point(&src,false).point;
        let d=(h-src).norm(); if d.is_finite()&&d<=radius{out.push(ReferenceSample{face:i,point:[h.x,h.y,h.z],distance:d})}
    }
    out.sort_by(|a,b|a.distance.total_cmp(&b.distance).then(a.face.cmp(&b.face)));Ok(out)
 }
}
