//! Two-bone pass for the verified Crawler prefab only. Full weight/zero-offset constraints.
//! Handle rotations follow quaternion ancestry, while positions follow scaled affine matrices.
use super::*;
#[derive(Clone, Copy)]
pub(super) struct Chain { idx:[usize;5] }
pub(super) fn load(manifest:&J,rig:&Rig)->R<Vec<Chain>> {
    let c=arr(&manifest["original_rig_builder_and_constraints"])?;
    ck(c.len()==4 && c[0]["native_fields"]["m_RigLayers"][0]["m_Active"]==1 && c[0]["native_fields"]["m_RigLayers"][0]["m_Rig"]["ref"]==c[1]["source_id"] && c[1]["native_fields"]["m_Weight"]==1.0 && c.iter().all(|n|n["source_component_enabled"]==true),"unexpected/inactive RigBuilder→Rig")?;
    let mut chains=vec![];
    for (n,expected,bindings) in [(&c[2],"sharedassets1.assets:19013",[10762,7886,12974,12829,12833]),(&c[3],"sharedassets1.assets:19018",[10673,11969,9116,12830,12831])] {
        let f=&n["native_fields"]; let d=&f["m_Data"];
        ck(n["source_id"]==expected && n["script"]["class"]=="TwoBoneIKConstraint" && f["m_Weight"]==1.0 &&
           ["m_TargetPositionWeight","m_TargetRotationWeight","m_HintWeight"].iter().all(|k|d[k]==1.0) &&
           ["m_MaintainTargetPositionOffset","m_MaintainTargetRotationOffset"].iter().all(|k|d[k]==0),"unsupported Crawler job weights/offsets")?;
        let mut ix=[0;5]; for (i,k) in ["m_Root","m_Mid","m_Tip","m_Target","m_Hint"].iter().enumerate(){
            let key=format!("sharedassets1.assets:{}",bindings[i]); ck(d[k]["ref"]==key,"source Crawler binding changed")?;
            ix[i]=*rig.ids.get(&key).ok_or("orphaned IK handle")?;
        }
        ck(rig.parent[ix[1]]==Some(ix[0])&&rig.parent[ix[2]]==Some(ix[1]),"unsupported intermediate IK hierarchy")?;
        chains.push(Chain{idx:ix});
    }
    Ok(chains)
}
fn global_q(r:&Rig,p:&[Trs],i:usize)->Quat {
    if i==r.root { return Quat::IDENTITY }
    (global_q(r,p,r.parent[i].expect("validated hierarchy"))*p[i].r).normalize()
}
fn set_q(r:&Rig,p:&mut[Trs],i:usize,q:Quat) {
    p[i].r=(global_q(r,p,r.parent[i].expect("nonroot IK handle")).conjugate()*q).normalize();
}
fn normalize(v:Vec3)->Vec3 { let m=v.length(); if m>1e-5 {v/m} else {Vec3::ZERO} }
fn between(a:Vec3,b:Vec3)->Quat {
    let dot=normalize(a).dot(normalize(b)); if dot>=1. {return Quat::IDENTITY}
    let (rad,axis)=if dot<= -1. {let mut orth=a.cross(Vec3::X);if orth.length_squared()==0.{orth=a.cross(Vec3::Y)}(std::f32::consts::PI,normalize(orth))}
        else {((dot.acos()*57.29578)*0.0174532924,normalize(a.cross(b)))};
    if axis==Vec3::ZERO{Quat::IDENTITY}else{Quat::from_axis_angle(normalize(axis),rad)}
}
fn angle(distance:f32,a:f32,b:f32)->f32 { ((a*a+b*b-distance*distance)/(a*b)/2.).clamp(-1.,1.).acos() }
fn at(m:&[Mat4],i:usize)->Vec3{m[i].w_axis.truncate()}
impl Chain {
  pub(super) fn apply(&self,r:&Rig,p:&mut[Trs])->R<J> {
    let [base,elbow,tip,target,hint]=self.idx;
    let m=r.global(p)?;let root=at(&m,base);let mut a=at(&m,elbow)-root;let b=at(&m,tip)-at(&m,elbow);
    let initial=at(&m,tip)-root;let goal=at(&m,target);let to=goal-root;let hintpos=at(&m,hint);let la=a.length();let lb=b.length();
    ck(la>1e-5&&lb>1e-5,"degenerate authored two-bone chain")?;
    let goal_q=global_q(r,p,target);let parent=r.parent[base].ok_or("root binding cannot be prefab root")?;
    let rows=m[parent].transpose().to_cols_array_2d();
    let input=json!({"parent_world":rows,"parent_q":global_q(r,p,parent).to_array(),"locals":([base,elbow,tip].map(|i|json!({"p":p[i].t.to_array(),"q":p[i].r.to_array(),"s":p[i].s.to_array()}))),
      "hint":hintpos.to_array(),"goal":goal.to_array(),"goal_q":goal_q.to_array()});
    let mut axis=a.cross(b);for fallback in [(hintpos-root).cross(b),to.cross(b),Vec3::Y] {if axis.length_squared()<1e-8{axis=fallback}}
    let half=(angle(initial.length(),la,lb)-angle(to.length(),la,lb))*0.5;
    let axis=normalize(axis)*half.sin();let delta=Quat::from_xyzw(axis.x,axis.y,axis.z,half.cos());
    set_q(r,p,elbow,delta*global_q(r,p,elbow));
    let pre=at(&r.global(p)?,tip)-root;set_q(r,p,base,between(pre,to)*global_q(r,p,base));
    if pre.length_squared()>0. {
        let post=r.global(p)?; a=at(&post,elbow)-root;
        // The source uses length BEFORE the root correction, for its axis division.
        let axis=(at(&post,tip)-root)/pre.length_squared().sqrt();
        let h=at(&post,hint)-root;let arm=a-axis*a.dot(axis);let projected=h-axis*h.dot(axis);
        if arm.length_squared()>(la+lb)*(la+lb)*0.001 && projected.length_squared()>0. {
            set_q(r,p,base,between(arm,projected).normalize()*global_q(r,p,base))
        }
    }
    set_q(r,p,tip,goal_q);let after=r.global(p)?;let err=at(&after,tip).distance(goal);
    Ok(json!({"stream":input,"positions":([base,elbow,tip].map(|i|at(&after,i).to_array())),"rotations":([base,elbow,tip].map(|i|global_q(r,p,i).to_array())),"target_distance_before":(initial-to).length(),"target_distance_after":err}))
  }
}