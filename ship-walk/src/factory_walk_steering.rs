//! Read-only collision planning for opted-in QA. Cannot change the active player.
use super::*;
fn branch(w:&Walk)->Walk{
 assert!(w.indoor.is_some());
 Walk{local_hp:w.local_hp.clone(),carried_extra:w.carried_extra,s:w.s.clone(),collision:w.collision,outdoor:None,indoor:w.indoor.clone(),center:w.center,force:w.force,slope:w.slope,camera_horizontal:w.camera_horizontal,floor_normal:w.floor_normal,floor:w.floor.clone(),wall:w.wall.clone(),wall_normal:w.wall_normal,touched:w.touched.clone(),old_fall:w.old_fall,jump:w.jump,jump_frame:w.jump_frame,jump_ascending:w.jump_ascending,grounded:w.grounded,meters:w.meters,ground_frames:w.ground_frames,sprint_multiplier:w.sprint_multiplier,capsule_y:w.capsule_y,capsule_height:w.capsule_height,crouch_meter:w.crouch_meter,stance_used:w.stance_used,stance_camera:w.stance_camera,pending_stance_writes:w.pending_stance_writes.clone(),gait:w.gait.clone(),gait_writes:w.gait_writes.clone(),accepted_horizontal:w.accepted_horizontal,use_source_step:w.use_source_step,last_step_rise:w.last_step_rise}
}
// Probe ordinary inputs on disposable copies, execute the winning inputs on the unbroken route.
pub(crate) fn corner(w:&Walk, goals:&[Vec3])->Option<(usize,Vec<(Vec3,usize,bool)>)>{
 let goals=&goals[..goals.len().min(7)];let gs=|p:Vec3,i:usize|{let v=sub(p,goals[i]);v[0].hypot(v[2])+(v[1].abs()-0.35).max(0.)*1.6};
 let mut pool=vec![(0f32,branch(w),Vec::<(Vec3,usize,bool)>::new())];
 for depth in 0..4{let mut all=vec![];let mut best=None;
  for (_,s,prefix) in &pool{let here=s.origin();let base=(goals[0][0]-here[0]).atan2(goals[0][2]-here[2]);
   for j in 0..12{let a=base+(j as f32)*std::f32::consts::TAU/12.;let dir=[a.sin(),0.,a.cos()];
    for jumping in [false,true]{if jumping&&(depth>1||s.gait.crouching){continue}let mut t=branch(s);if jumping&&!t.begin_source_jump(){continue}
     let len=if jumping{40}else{17};for k in 1..=len{if t.tick(dir).is_err(){break}
       for i in (0..goals.len()).rev(){if gs(t.origin(),i)<0.15 && (t.origin()[1]-goals[i][1]).abs()<0.45{
        if best.as_ref().is_none_or(|(index,_,_)|i>*index){let mut commands=prefix.clone();commands.push((dir,k,jumping));best=Some((i,commands,k))}break
       }}
       if k==len&&length(sub(t.origin(),here))>0.15{let mut commands=prefix.clone();commands.push((dir,k,jumping));let score=(0..goals.len()).map(|i|gs(t.origin(),i)-0.07*i as f32).fold(f32::INFINITY,f32::min);
        all.push((score,t,commands));break}
     }
    }
   }
  }
  if let Some((i,commands,_))=best{return Some((i,commands))}
  all.sort_by(|a,b|a.0.total_cmp(&b.0));let mut used=std::collections::BTreeSet::new();all.retain(|(_,s,_)|{let p=s.origin();used.insert(p.map(|x|(x*3.).round() as i32))});all.truncate(18);pool=all;
 }
 None
}
