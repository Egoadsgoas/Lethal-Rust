//! A diagnostic fixture drives actual source coroutine frames. No normal-client command can force light on.
use super::{must,R,Value,Path,Gpu,Data};
use lre_original_dungeon::{entry::Factory,Experimentation,placement::{FactoryEcs,entrance::{EntranceScene,EntranceSource,Lifecycle},startroom_power::{StartRoomPower,StartRoomLightingSource,PowerFrame,LampInvalidation}}};
use serde_json::json;
fn oracle(p:&Path)->R<Value>{let s=std::fs::read_to_string(p).map_err(|e|e.to_string())?;let mut result=None;for line in s.lines(){let v:Value=serde_json::from_str(line).map_err(|e|e.to_string())?;if v["mapSeed"]==139{must(result.is_none(),"duplicate oracle row")?;result=Some(v)}}result.ok_or("no seed139 oracle".into())}
pub(super) fn prove(root:&Path,gpu:&mut Gpu,eye:[f32;3],look:[f32;3],lens:[f32;3],ui:&Data)->R<Value>{
 let du=root.join("dungeon-port");let a=root.join("assets");let file=a.join("original-factory-dungen.json");
 let f=Factory::load(&file)?;let e=Experimentation::load(&file,&a.join("original-spawn-serialized.json"))?;let plan=f.first_main_path(&e.first_floor(139,true))?;
 let(prior,layout)=f.checked_final_proxies(&plan,&oracle(&du.join("private/oracle/branch-pass.jsonl"))?,&oracle(&du.join("private/oracle/final-pass.jsonl"))?)?;let _=prior;
 let world=FactoryEcs::from_verified_final_floor(&a,&f,&plan,&layout)?;let source=EntranceSource::load(&du.join("private/entrance-source.json"))?;let mut entrance=EntranceScene::new(&source);must(entrance.apply(Lifecycle::SpawnSyncedProps,&source,&world)?.is_some(),"no spawned source entrance")?;
 let lamp=StartRoomLightingSource::load(&a.join("private-factory-fixtures/seed139-startroom-light-and-camera-layers.json"))?;
 let frame=|n:u64|PowerFrame{frame:n,scaled_begin:n.saturating_sub(1) as f64/60.,scaled_end:n as f64/60.};
 let mut state=StartRoomPower::on_original_start_boundary(&lamp,&layout,&world,&entrance,frame(0))?;must(state.on_animator_sample(0)?==Some(false),"wrong initial lamp")?;
 let capture=|g:&mut Gpu,s:&StartRoomPower|->R<(usize,Vec<[u8;3]>)>{g.apply_validated_start_lamp(s)?;must(g.draw(eye,look,lens[0],lens[1],lens[2],ui,true)?,"no Factory QA frame")?;Ok((g.factory_draw_count(),g.readback_samples.clone()))};
 let (draws,off)=capture(gpu,&state)?;let mut first=None;let mut saw_unknown=false;
 for n in 1..=390{state.advance_frame(frame(n))?;match state.on_animator_sample(n)?{Some(true)=>{first=Some(n);break},None=>saw_unknown=true,_=>{}}}
 must(first.is_some()&&saw_unknown,"source animation never became active")?;let(d1,on)=capture(gpu,&state)?;
 let shadow=gpu.qa_factory_shadow(false)?;let(d_un,unshadowed)=capture(gpu,&state)?;
 gpu.qa_factory_shadow(true)?;let(d_again,again)=capture(gpu,&state)?;
 let luminance=|p:&[u8;3]|54*u32::from(p[0])+183*u32::from(p[1])+19*u32::from(p[2]);
 let darkened=on.iter().zip(&unshadowed).filter(|(a,b)|luminance(a)<luminance(b)).count();
 let lit_up=on.iter().zip(&unshadowed).filter(|(a,b)|luminance(a)>luminance(b)).count();
 let shadow_reversible=on==again;
 must(shadow_reversible&&d_un==d1&&d_again==d1&&darkened>0&&shadow["depth_passes"]==1&&shadow["cast_sections"].as_u64().unwrap_or(0)>0,
      "Factory shadow absent or not reversible")?;
 state.invalidate(LampInvalidation::Flicker);let(d2,reset)=capture(gpu,&state)?;
 let changed=off.iter().zip(&on).filter(|(a,b)|a!=b).count();let reset_error=off.iter().zip(&reset).filter(|(a,b)|a!=b).count();
 must(draws>0&&draws==d1&&d1==d2&&off.len()==on.len()&&on.len()==reset.len()&&changed>0&&reset_error==0,"no reversible direct-spot GPU difference or geometry changed")?;
 Ok(json!({"source":"sharedassets3.assets:32646","default_clip":"sharedassets1.assets:1575","on_clip":"sharedassets1.assets:1576","completed_at_fixture_frame":first,"sampled_pixels":off.len(),"on_vs_off_changed":changed,"flicker_vs_off_changed":reset_error,"draws_unchanged":draws,"normal_live_power_lifecycle":false,"native_static_shadow":shadow,"shadow_on_vs_off_darker":darkened,"shadow_on_vs_off_brighter":lit_up,"shadow_exact_restore":shadow_reversible}))
}
