//! Conservative per-room broad phase. Every rendered section retains the original fine AABB test.
use super::{outside_frustum,span,Mat4,Range,R,Value,Vec3};
const ROOMS:usize=71;
type Section=(Range<u32>,u8,[Vec3;2]);
pub(super) struct Tiles{bounds:Vec<[Vec3;2]>,slots:Vec<u8>,sizes:Vec<usize>}
pub(super) struct Visible{pub(super) slots:u128,pub(super) rejected_sections:usize}
impl Tiles{
 pub(super) fn from_source(records:&[Value],sections:&[Section])->R<Self>{
    let mut bounds=vec![[Vec3::splat(f32::INFINITY),Vec3::splat(f32::NEG_INFINITY)];ROOMS];
    let mut slots=vec![u8::MAX;sections.len()];let mut sizes=vec![0;ROOMS];
    for rec in records{
      let slot=rec["source_slot"].as_u64().filter(|s|*s<(ROOMS as u64)).ok_or("invalid factory cull slot")? as usize;let(_,range)=span(rec)?;
      for i in range {let dst=slots.get_mut(i).ok_or("room section range escaped mesh")?;if *dst!=u8::MAX{return Err("duplicate room section owner".into())} *dst=slot as u8;let b=sections[i].2;
        if !b[0].is_finite()||!b[1].is_finite()||!b[0].cmple(b[1]).all(){return Err("invalid submesh cull bound".into())}
        bounds[slot][0]=bounds[slot][0].min(b[0]);bounds[slot][1]=bounds[slot][1].max(b[1]);sizes[slot]+=1;
      }
    }
    if slots.contains(&u8::MAX)||sizes.contains(&0){return Err("incomplete Factory culling range cover".into())}
    for b in &mut bounds{let pad=b[0].abs().max(b[1].abs()).max(Vec3::ONE)*0.00002;b[0]-=pad;b[1]+=pad;}
    Ok(Self{bounds,slots,sizes})
 }
 pub(super) fn visibility(&self,vp:Mat4)->Visible{let mut slots=0;let mut rejected_sections=0;for(i,b)in self.bounds.iter().enumerate(){if outside_frustum(vp,*b){rejected_sections+=self.sizes[i]}else{slots|=1u128<<i;}} Visible{slots,rejected_sections}}
 pub(super) fn includes(&self,v:&Visible,section:usize)->bool{v.slots&(1u128<<self.slots[section])!=0}
 pub(super) fn qa(&self,sections:&[Section])->R<Value>{
   use serde_json::json;
   let mut seen=0_u64;let mut removed=0_u64;let mut brute_visible=0_u64;let mut min_reject=usize::MAX;let mut max_reject=0;
   for (k,b) in self.bounds.iter().enumerate(){let pos=(b[0]+b[1])*0.5;
    for sample in 0..4{let a=(sample as f32)*std::f32::consts::FRAC_PI_2+(k as f32)*0.3183099;
      let target=pos+Vec3::new(a.sin(),if sample&1==0{0.12}else{-0.18},a.cos());
      let view=Mat4::look_at_rh(pos,target,Vec3::Y);let rev=(k+sample)%2==0;let(n,f)=if rev{(400.,0.05)}else{(0.05,400.)};
      let vp=Mat4::perspective_rh(66f32.to_radians(),16./9.,n,f)*view;let v=self.visibility(vp);min_reject=min_reject.min(v.rejected_sections);max_reject=max_reject.max(v.rejected_sections);
      for (idx,(_,_,bounds)) in sections.iter().enumerate(){let brute=!outside_frustum(vp,*bounds);let keep=self.includes(&v,idx);seen+=1;if !keep{removed+=1;if brute{return Err(format!("room prepass excluded visible section {idx} in sample {k}:{sample}"))}}if brute{brute_visible+=1}}
    }
   }if removed==0||brute_visible==0{return Err("cull check had no projected geometry or no rejected geometry".into())}
   Ok(json!({"rooms":self.bounds.len(),"tested_views":self.bounds.len()*4,"comparisons":seen,"fine_test_eligible":brute_visible,"skippable_fine_tests":removed,"false_rejections":0,"min_skippable_per_view":min_reject,"max_skippable_per_view":max_reject,"near_far_tested":"ordinary and reversed-Z"}))
 }
}
