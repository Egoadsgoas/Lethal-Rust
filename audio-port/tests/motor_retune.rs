use lre_original_audio::{mixer::{Channels,Mixer,OutputSpec,PreparedClips},pcm::Pcm};
#[test] fn stereo_room_blend_at_zero_preserves_channels_and_reposition_does_not_restart_the_wave(){
 let b=PreparedClips::from_pcm(vec![("src".into(),Pcm{rate:48000,channels:2,interleaved:(0..48).map(|i|if i%2==0{10+i*20}else{1000+i*30}).collect()})]).unwrap();
 let mut m=Mixer::new(b.clone(),OutputSpec{rate:48000,channels:Channels::Stereo,voice_limit:4}).unwrap();m.set_master(1.).unwrap();
 let cmd=|gain,pitch,blend,att|b.prepare("src",pitch,gain).unwrap().moving_linear(4453,None,[2.,0.,0.],[1.,0.,0.],15.,50.).unwrap().stereo_blend(blend,att).unwrap().trace_voice(Some(3)).unwrap();
 m.start_loop(4453,cmd(1.,1.,0.,1.),None).unwrap();let mut x=[0.;2];m.render_f32(&mut x).unwrap();assert_eq!(x,[10./32768.,1030./32768.]);
 assert!(m.retune_loop(cmd(0.5,1.,0.,1.)).unwrap());m.render_f32(&mut x).unwrap();assert_eq!(x,[25./32768.,545./32768.]);
 assert!(m.retune_loop(cmd(1.,0.87,1.,0.)).unwrap());let stats=m.render_f32(&mut x).unwrap();assert_eq!(x,[0.;2]);assert_eq!(stats.traced_nonzero[3],0);
 assert!(m.retune_loop(cmd(1.,0.87,0.5,0.8)).unwrap());m.render_f32(&mut x).unwrap();assert!(x[1]>x[0]&&x[0]>0.);
}
