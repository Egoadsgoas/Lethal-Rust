//! Isolated, source-typed event→graph→clip→IK→GPU diagnostic. No scene entity created.
use super::*;
use lre_original_player_animator::{crawler::{event_writes,speed_writes,CrawlerGraph,CrawlerEvent},graph::{Param,Parameters,SourceState},Write};
use lre_original_spawn::{crawler_combat::CrawlerCombat,crawler_brain::{Brain,accepted_contact}};
fn apply(p:&mut Parameters, e:CrawlerEvent)->R<()> {
 let mut result=Ok(());event_writes(e,|w|if result.is_ok(){result=p.apply(w)});result
}
pub(super) fn check(root:&Path, clips:&[Clip], rig:&Rig, chains:&[two_bone::Chain],gpu:&compute::Skinner,verts:&[SkinIn])->R<J>{
 let graph=CrawlerGraph::load(root.join("assets/original-crawler-animator.json"))?;
 let g=|p:&Parameters,current:u32,previous:f32,now:f32|->R<Option<&SourceState>> {Ok(graph.select(p,current,|e|previous < e.native.exit_time && now>=e.native.exit_time)?.map(|s|s.destination))};
 let mut rows=vec![];
 let mut sample=|s:&SourceState,p:&Parameters,reason:&str|->R<()> {
   let selected=s.clips(p)?;ck(selected.len()==1 && selected[0].1==1.,"not an unambiguous single Crawler clip")?;
   let c=clips.iter().find(|c|c.id==selected[0].0).ok_or("selected clip is not in source bank")?;
   let t=c.start+0.37*(c.end-c.start);let mut pose=c.at(rig,t)?;for ch in chains{ch.apply(rig,&mut pose)?;}
   let stream=gpu.run(&rig.palette(&pose)?,verts)?;ck(stream.len()==3107,"incomplete graph-driven mesh")?;
   let bounds=stream.iter().fold([Vec3::splat(f32::INFINITY),Vec3::splat(f32::NEG_INFINITY)],|v,x|{let a=Vec4::from_array(x.p).truncate();[v[0].min(a),v[1].max(a)]});
   rows.push(json!({"condition":reason,"state":s.full_path,"clip":c.id,"t":t,"sample_mode":"destination clip only (not active transition blending)","bounds":bounds.map(|v|v.to_array()),"skin_vertices":stream.len()}));Ok(())
 };
 let mut p=graph.parameters()?;let exit=graph.default_state();sample(exit,&p,"source default")?;
 ck(g(&p,exit.full_path_hash_u32,0.,0.82)?.is_none(),"premature vent exit")?;
 let slow=g(&p,exit.full_path_hash_u32,0.82,0.84)?.ok_or("missing source vent completion")?;
 sample(slow,&p,"source exit marker crossed")?;let cur=slow.full_path_hash_u32;
 // Inject a received chase acknowledgement only; it requests movement/screech, not SetBool(chasing).
 let mut brain=Brain::default();ck(!brain.confirm_begin_chase(7).is_empty() && brain.target==Some(7),"invalid accepted chase")?;
 ck(p.param("chasing")==Some(Param::Bool(false)) && g(&p,cur,0.,0.)?.is_none(),"fabricated chase animation")?;
 let mut stm=Ok(());speed_writes(0.,2.5,|w|if stm.is_ok(){stm=p.apply(w)});stm?;
 sample(g(&p,cur,0.,0.)?.ok_or("missing normalised-zero stun")?,&p,"zero stun timer")?;
 p.apply(Write::Bool("stunned",false))?;
 let mut elapsed=0.64;ck(accepted_contact(&mut elapsed,Some(7)).is_none(),"premature collision")?;
 elapsed=0.65;ck(accepted_contact(&mut elapsed,None).is_none(),"nonexistent contact")?;
 let contact=accepted_contact(&mut elapsed,Some(7)).ok_or("expected accepted test contact")?;
 ck(contact.damage==40 && g(&p,cur,0.,0.)?.is_none(),"request prematurely triggered animation")?;
 apply(&mut p,CrawlerEvent::HitPlayer{in_special:true})?;ck(g(&p,cur,0.,0.)?.is_none(),"special animation guard broken")?;
 apply(&mut p,CrawlerEvent::HitPlayer{in_special:false})?;
 sample(g(&p,cur,0.,0.)?.ok_or("no accepted contact callback selection")?,&p,"confirmed HitPlayer client callback in controlled replay")?;
 p.apply(Write::Reset("HitPlayer"))?;
 let mut combat=CrawlerCombat::from_observed_movement(3.,1.,0.,2.);let hit=combat.hit(1,true,Some(-2.2),Some(2.))?.ok_or("missing accepted hit outcome")?;
 ck(hit.hurt_animation && !hit.request_owner_kill,"bad observed hurt")?;
 apply(&mut p,CrawlerEvent::Damaged{already_dead:combat.is_dead,in_special:combat.in_special_animation})?;
 sample(g(&p,cur,0.,0.)?.ok_or("missing damage trigger")?,&p,"accepted nonlethal hit emits hurt")?;p.apply(Write::Reset("HurtEnemy"))?;
 apply(&mut p,CrawlerEvent::EatPlayerAccepted)?;sample(g(&p,cur,0.,0.)?.ok_or("missing body-eat trigger")?,&p,"accepted eat-body callback in controlled replay")?;p.apply(Write::Reset("EatPlayer"))?;
 let fatal=combat.hit(3,true,Some(-2.2),Some(8.))?.ok_or("missing lethal hit outcome")?;
 ck(fatal.request_owner_kill && !combat.is_dead && p.param("Dead")==Some(Param::Bool(false)),"invalid death authority")?;
 ck(combat.confirm_authoritative_death(),"missing actual kill acknowledgement")?;apply(&mut p,CrawlerEvent::DeadAccepted)?;
 sample(g(&p,cur,0.,0.)?.ok_or("missing death trigger")?,&p,"owner death confirmed, not merely requested")?;
 ck(rows.len()==7,"incomplete source selections")?;
 Ok(json!({"passed":true,"events":rows,"synthetic_test_observations":true,"actual_game_collision":false,"live_spawn":false,"observed_accepted_chase_does_not_set_animator_chasing":true,"actual_interruption_and_blending":false}))
}