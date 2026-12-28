//! Native client's device-free positional voice adapter. Uses the same collision world as movement.
//! No networking, device capture, device output or files containing voice/audio.
use lre_original_audio::voice::*;
use lre_original_physics::{CollisionFilter,ShipCollision,TriggerPolicy};
pub fn query(world:&ShipCollision,listener:[f32;3],speaker:[f32;3])->Result<Option<String>,String>{
 let dir=std::array::from_fn::<_,3,_>(|i|listener[i]-speaker[i]);let d=dir.iter().map(|x|x*x).sum::<f32>().sqrt();
 if !d.is_finite(){return Err("invalid voice coordinates".into())}if d<1.0e-5{return Ok(None)}
 let filter=CollisionFilter{layer_mask:OCCLUSION_MASK,triggers:TriggerPolicy::Exclude,..Default::default()};
 Ok(world.raycast(speaker,dir,d,filter).map_err(|e|e.to_string())?.map(|h|h.source.collider_id.clone()))
}
/// Used by an eventual decoded remote stream; query errors deliberately mute rather than leaking through a missing world.
pub fn route(world:&ShipCollision,env:&mut Environment,s:TalkState,listener:[f32;3],speaker:[f32;3],right:[f32;3],dt:f32,random:impl FnMut()->f32)->Result<MixParams,String>{
 let d=std::array::from_fn::<_,3,_>(|i|speaker[i]-listener[i]);let len=d.iter().map(|v|v*v).sum::<f32>().sqrt();let r=right.iter().map(|v|v*v).sum::<f32>().sqrt();
 if !len.is_finite()||!r.is_finite()||r<1.0e-5{return Err("invalid listener pose".into())}
 let pan=if len<1.0e-5{0.}else{(d.iter().zip(right).map(|(x,y)|x*y).sum::<f32>()/(len*r)).clamp(-1.,1.)};
 let mut failure=None;let m=env.update(s,len,pan,dt,|_|match query(world,listener,speaker){Ok(hit)=>hit.is_some(),Err(e)=>{failure=Some(e);true}},random);
 if let Some(e)=failure{Err(e)}else{Ok(m)}
}
#[cfg(windows)]
pub fn local_probe(root:&std::path::Path,original:&std::path::Path)->Result<serde_json::Value,String>{
 use lre_original_audio::local_voice_codec::{Codec,Quality};use serde_json::json;
 let w=ShipCollision::load(root.join("assets/ship-collision-fixture/manifest.json")).map_err(|e|e.to_string())?;
 let from=[4.08,1.31,-12.84];let behind=[4.08,-1.69,-12.84];let clear=[4.08,1.31,-13.02];
 let wall=query(&w,behind,from)?.ok_or("expected actual ship solid between the probe poses")?;
 if query(&w,clear,from)?.is_some(){return Err("expected unblocked listener in ship".into())}
 let mut results=vec![];
 for (name,q) in [("stock-medium",Quality::OriginalMedium),("high",Quality::OriginalHigh)]{
 let mut codec=Codec::from_install(original,q)?;let mut env=Environment::default();let mut env_open=Environment::default();
 let(mut acoustics,mut open)=(Speaker::default(),Speaker::default());
 let(mut total,mut count,mut occluded_energy,mut open_energy,mut samples)=(0usize,0usize,0f64,0f64,0usize);
 let mut last=(0.,0.);let mut consent=SessionConsent::default();let prof=MicProfile{enabled:true,..Default::default()};
 let mut tx=[0.;FRAME];let mut block=[0.;FRAME];let mut pkt=[0u8;1275];let mut decoded=[0.;FRAME];let mut out=[[0.;2];FRAME];let mut out2=[[0.;2];FRAME];
 for i in 0..50usize{
 for (j,a) in block.iter_mut().enumerate(){let t=(i*FRAME+j)as f32/RATE as f32;*a=0.16*(std::f32::consts::TAU*(4300.*t+875.*t*t)).sin()+0.09*(std::f32::consts::TAU*370.*t).sin();}
 if i==0{process_input(&prof,&consent,true,&block,&mut tx)?;if tx.iter().any(|a|*a!=0.){return Err("transmitted without consent".into())}consent.allow_meter();let m=process_input(&prof,&consent,true,&block,&mut tx)?;if m.rms<=0.||tx.iter().any(|a|*a!=0.){return Err("local test isolation".into())}consent.allow_transmission();}
 process_input(&prof,&consent,true,&block,&mut tx)?;let n=codec.encode(&tx,&mut pkt)?;codec.decode(&pkt[..n],&mut decoded)?;total+=n;count+=1;samples+=decoded.iter().filter(|x|x.abs()>1.0e-7).count();
 let m=route(&w,&mut env,Default::default(),behind,from,[1.,0.,0.],0.02,||0.5)?;
 let m2=route(&w,&mut env_open,Default::default(),clear,from,[1.,0.,0.],0.02,||0.5)?;
 last=(m.lowpass.unwrap().0,m2.lowpass.unwrap().0);
 acoustics.render(m,&decoded,&mut out)?;open.render(m2,&decoded,&mut out2)?;
 if i>25{occluded_energy+=out.iter().flatten().map(|v|(*v as f64).powi(2)).sum::<f64>();open_energy+=out2.iter().flatten().map(|v|(*v as f64).powi(2)).sum::<f64>()}
 }
 consent.revoke();process_input(&prof,&consent,true,&block,&mut tx)?;if tx.iter().any(|a|*a!=0.)||samples<FRAME||!(occluded_energy>0.&&occluded_energy<open_energy&&last.0<last.1){return Err("voice regression".into())}
 results.push(json!({"quality":name,"packets":count,"encoded_bytes":total,"decoded_nonzero":samples,"blocked_lpf_hz":last.0,"clear_lpf_hz":last.1,"blocked_to_open_power":occluded_energy/open_energy}));
 }
 Ok(json!({"test":"native-client-offline-voice-geometry-v1","microphone_opened":false,"output_opened":false,"network_packets_sent":0,"source_clip":"none: generated mathematical tones","source":"level3:7571 -> sharedassets3:2300 -> sharedassets3:32097","wall_collider":wall,"layer_mask":OCCLUSION_MASK,"clear_hit":false,"sample_rate":RATE,"frame_samples":FRAME,"privacy_gates_pass":true,"runs":results}))
}

