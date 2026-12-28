//! One original non-blocking tree sensor only. A sheared Unity primitive cannot be assumed a regular capsule.
//! The bound below concerns the explicitly transformed serialized capsule, not equivalence to Unity PhysX.
use super::*;
use std::f32::consts::{FRAC_PI_2,TAU};
pub(super) fn native_tree_sensor(row:&SourceCollider)->Result<(ColliderBuilder,Representation),CollisionError>{
 let bad=||CollisionError::new("invalid authored Adamance tree sensor");
 if row.collider_id!="level15:7176"||row.game_object_id!="level15:1560"||row.name!="BreakTreeTrigger (1)"||row.kind!="CapsuleCollider"||row.layer!=25||!row.fields.trigger||!row.fields.enabled||row.fields.direction!=Some(1){return Err(bad())}
 let r=row.fields.radius.ok_or_else(bad)?;let h=row.fields.height.ok_or_else(bad)?;let ctr=row.fields.center.ok_or_else(bad)?.vector();
 if !((r-0.5).abs()<1e-5 && (h-5.09).abs()<1e-5){return Err(bad())}
 let axis=(h*0.5-r).max(0.);let basis=linear(&row.unity_world);let center=transform(&row.unity_world,ctr);
 const U:usize=96;const V:usize=32;
 // The nearest sampled direction on a cap has error <= r*(1-cos(dLat/2)*cos(dLon/2)).
 // ||A||_F upper-bounds the spectral norm of the native affine 3x3.
 let max_error=r*basis.norm()*(1.0-(FRAC_PI_2/(2*V)as f32).cos()*(TAU/(2*U)as f32).cos());
 if !max_error.is_finite()||max_error>0.001{return Err(bad())}
 let mut pts=vec![Point::from(basis*Vector::new(0.,-axis-r,0.))];let mut tri=Vec::<[u32;3]>::new();
 let mut add_ring=|a:f32,offset:f32|{for i in 0..U{let b=TAU*i as f32/U as f32;pts.push(Point::from(basis*Vector::new(r*a.cos()*b.cos(),offset+r*a.sin(),r*a.cos()*b.sin())));}};
 for j in 1..=V{add_ring(-FRAC_PI_2+FRAC_PI_2*j as f32/V as f32,-axis);}
 for j in 0..V{add_ring(FRAC_PI_2*j as f32/V as f32,axis);}
 let tip=pts.len()as u32;pts.push(Point::from(basis*Vector::new(0.,axis+r,0.)));
 let idx=|k:usize,i:usize|(1+k*U+i%U) as u32;for i in 0..U{tri.push([0,idx(0,i+1),idx(0,i)]);for k in 0..2*V-1{tri.push([idx(k,i),idx(k,i+1),idx(k+1,i)]);tri.push([idx(k,i+1),idx(k+1,i+1),idx(k+1,i)]);}tri.push([tip,idx(2*V-1,i),idx(2*V-1,i+1)]);}
 for t in &mut tri{let a=pts[t[0]as usize];let b=pts[t[1]as usize];let c=pts[t[2]as usize];if (b-a).cross(&(c-a)).dot(&a.coords)<0.{t.swap(1,2);}}
 let shape=SharedShape::convex_mesh(pts,&tri).ok_or_else(bad)?;
 Ok((ColliderBuilder::new(shape).translation(center.coords),Representation::AffineCapsuleTriggerApprox))
}
