use lre_original_audio::{mixer::{Channels,Mixer,OutputSpec,PreparedClips},pcm::Pcm};
#[test]
fn moving_source_keeps_loop_phase_and_updates_both_one_shots_and_loops(){
 let b=PreparedClips::from_pcm(vec![("a".into(),Pcm{rate:48000,channels:1,interleaved:(0..32).map(|i|128*(i+1)).collect()})]).unwrap();
 let mut m=Mixer::new(b.clone(),OutputSpec{rate:48000,channels:Channels::Stereo,voice_limit:4}).unwrap();m.set_master(1.).unwrap();
 let cmd=|off:f32,l:usize|b.prepare("a",1.,1.).unwrap().moving_linear(4808,Some(l),[off,0.,0.],[1.,0.,0.],20.,50.).unwrap();
 m.start_loop(4808,cmd(-10.,0),None).unwrap();
 let mut out=[0f32;4];let s=m.render_f32(&mut out).unwrap();assert_eq!(s.traced_nonzero,[2,0,0,0,0,0,0,0]);assert!(out[2]>out[0]&&out[1]==0.&&out[3]==0.);
 m.push(cmd(-10.,1),None).unwrap();assert_eq!(m.move_emitter(cmd(10.,0)).unwrap(),2);
 let mut out=[0f32;2];let s=m.render_f32(&mut out).unwrap();assert_eq!(s.traced_nonzero,[1,1,0,0,0,0,0,0]);assert_eq!(out[0],0.);assert_eq!(out[1],(128.*3.+128.)/32768.);
 m.move_emitter(cmd(51.,0)).unwrap();let s=m.render_f32(&mut out).unwrap();assert_eq!(s.traced_nonzero,[0;8]);assert_eq!(out,[0.;2]);
 m.move_emitter(cmd(0.,0)).unwrap();assert!(m.render_f32(&mut out).unwrap().traced_nonzero[0]>0);assert_eq!(m.stop_emitter(4808),2);assert!(!m.has_emitter(4808));assert_eq!(m.stop_emitter(4808),0);
 m.render_f32(&mut out).unwrap();assert_eq!(out,[0.;2]);
}

