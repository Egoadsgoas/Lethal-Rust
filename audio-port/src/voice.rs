//! Device-free voice contracts. No microphone, persisting audio, sockets or hardware output here.
use serde::{Deserialize,Serialize};
#[path = "voice_mix.rs"]
mod voice_mix;
pub use voice_mix::{DecodedVoice, VoiceMixer, VoiceStats, MAX_SPEAKERS};
pub const RATE:u32=48_000;
pub const FRAME:usize=960; // resources.assets:1031 _frameSize=0 => Dissonance.Small = 20ms
pub const OCCLUSION_MASK:u32=256;
#[derive(Clone,Copy,Debug,Eq,PartialEq,Deserialize,Serialize)]
pub enum Mode { PushToTalk, VoiceActivation }
/// Only preferences may be serialized. A saved preference is never capture/transmit permission.
#[derive(Clone,Debug,Eq,PartialEq,Deserialize,Serialize)]
#[serde(deny_unknown_fields)]
pub struct MicProfile {pub enabled:bool,pub mode:Mode,pub local_device:Option<String>,pub gain_percent:u16,pub threshold_db:i16}
impl Default for MicProfile {fn default()->Self {Self{enabled:false,mode:Mode::PushToTalk,local_device:None,gain_percent:100,threshold_db:-46}}}
impl MicProfile {pub fn valid(&self)->bool {self.gain_percent<=200&&(-75..=-10).contains(&self.threshold_db)&&self.local_device.as_ref().map_or(true,|s|!s.trim().is_empty()&&s.len()<=256&&!s.chars().any(char::is_control))}}
#[derive(Default)]pub struct SessionConsent { meter:bool,transmit:bool }
impl SessionConsent {
 pub fn allow_meter(&mut self){self.meter=true}
 pub fn allow_transmission(&mut self){self.transmit=true}
 pub fn revoke(&mut self){*self=Self::default()}
}
#[derive(Default)]pub struct Meter {pub rms:f32,pub peak:f32}
/// Consume only PCM explicitly supplied by caller; no automatic device default.
pub fn process_input(profile:&MicProfile,session:&SessionConsent,ptt_held:bool,input:&[f32],tx:&mut[f32])->Result<Meter,&'static str>{
 tx.fill(0.);
 if !profile.valid()||input.len()!=FRAME||tx.len()!=FRAME||input.iter().any(|v|!v.is_finite()){return Err("invalid voice frame/profile")}
 if !profile.enabled||(!session.meter&&!session.transmit){return Ok(Meter::default())}
 let g=profile.gain_percent as f32/100.;
 let mut sq=0.;let mut peak=0f32;
 for &s in input{let x=(s*g).clamp(-1.,1.);sq+=x*x;peak=peak.max(x.abs());}
 let rms=(sq/FRAME as f32).sqrt();
 let open=match profile.mode{Mode::PushToTalk=>ptt_held,Mode::VoiceActivation=>rms>=10f32.powf(profile.threshold_db as f32/20.)};
 if session.transmit&&open{for (dest,&s) in tx.iter_mut().zip(input){*dest=(s*g).clamp(-1.,1.);}}
 Ok(if session.meter{Meter{rms,peak}}else{Meter::default()})
}
// Source: level3:7571 -> sharedassets3:2300 -> AudioSource :32097 (custom rolloff,
// MinDistance 6; MaxDistance 50; four unweighted AnimationCurve keys).
pub fn distance_gain(distance:f32)->f32{
 if !distance.is_finite()||distance<0.{return 0.}
 let t=(distance/50.).clamp(0.,1.);let keys:[(f32,f32,f32);4]=[(0.15789473,1.,0.),(0.39042088,0.81336546,-1.8420166),(0.6216507,0.19900563,-1.1875),(1.,0.,-0.21433946)];
 if t<=keys[0].0{return 1.}
 for pair in keys.windows(2){let (t0,y0,m0)=pair[0];let(t1,y1,m1)=pair[1];if t<=t1{let h=t1-t0;let x=(t-t0)/h;let x2=x*x;let x3=x2*x;return ((2.*x3-3.*x2+1.)*y0+(x3-2.*x2+x)*h*m0+(-2.*x3+3.*x2)*y1+(x3-x2)*h*m1).clamp(0.,1.);}}
 0.
}
#[derive(Clone,Copy,Debug,Default)]pub struct TalkState{pub local_dead:bool,pub remote_dead:bool,pub local_holds_radio:bool,pub remote_on_radio:bool,pub underwater_muffle:bool}
#[derive(Clone,Copy,Debug,Eq,PartialEq)]pub enum Route{Silent,World,Radio,Spectators}
#[derive(Clone,Copy,Debug)]pub struct MixParams{pub route:Route,pub volume:f32,pub pan:f32,pub lowpass:Option<(f32,f32)>,pub highpass:Option<(f32,f32)>}
pub struct Environment {cutoff:f32,blocked:bool,clock:f32,initial:bool}
impl Default for Environment{fn default()->Self{Self{cutoff:10000.,blocked:false,clock:0.,initial:true}}}
impl Environment{
 /// Distances in Unity metres. ray must reject triggers, only mask 256; world supplies the original data.
 /// Random API supplies original interval jitter in [0,1) without duplicating Unity's global RNG.
 pub fn update(&mut self,s:TalkState,d:f32,pan:f32,dt:f32,mut ray:impl FnMut(u32)->bool,mut random01:impl FnMut()->f32)->MixParams{
 let mute=MixParams{route:Route::Silent,volume:0.,pan:0.,lowpass:None,highpass:None};
 if !d.is_finite()||d<0.||!pan.is_finite()||!dt.is_finite()||dt<0.{*self=Self::default();return mute;}
 if s.remote_dead{*self=Self::default();return if s.local_dead{MixParams{route:Route::Spectators,volume:1.,..mute}}else{mute}}
 let radio=s.local_holds_radio&&s.remote_on_radio;
 if self.initial {let jitter=random01();if !jitter.is_finite(){return mute}self.blocked=ray(OCCLUSION_MASK);self.clock=jitter.clamp(0.,1.)*0.4;self.initial=false}
 let target=if self.blocked{(2500./(d/25.)).clamp(900.,4000.)}else{10000.};
 self.cutoff=if radio{4000.}else if s.underwater_muffle{600.}else{self.cutoff+(target-self.cutoff)*(8.*dt).clamp(0.,1.)};
 if self.clock>=0.5{let jitter=random01();if !jitter.is_finite(){*self=Self::default();return mute}self.clock=jitter.clamp(0.,1.)*0.04;if d<50.{self.blocked=ray(OCCLUSION_MASK);}}else{self.clock+=dt;}
 let vol=if s.local_dead{0.8}else{1.};
 MixParams{route:if radio{Route::Radio}else{Route::World},volume:vol*if radio{1.}else{distance_gain(d)},pan:if radio{if s.local_dead{0.}else{0.4}}else{pan.clamp(-1.,1.)},lowpass:Some((self.cutoff,if radio{3.}else{1.})),highpass:if radio{Some((1131.,7.))}else{None}}
 }
}
#[derive(Default)]struct Section{z1:f32,z2:f32}
impl Section{fn step(&mut self,x:f32,(b0,b1,b2,a1,a2):(f32,f32,f32,f32,f32))->f32{let y=x*b0+self.z1;self.z1=x*b1-y*a1+self.z2;self.z2=x*b2-y*a2;y}}
fn coeff((hz,q):(f32,f32),high:bool)->(f32,f32,f32,f32,f32){let x=std::f32::consts::TAU*hz.clamp(20.,RATE as f32*0.49)/RATE as f32;let(s,c)=x.sin_cos();let alpha=s/(2.*q.clamp(0.1,10.));let a0=1.+alpha;let b=if high{(1.+c)*0.5}else{(1.-c)*0.5};(b/a0,(if high{-2.*b}else{2.*b})/a0,b/a0,-2.*c/a0,(1.-alpha)/a0)}
#[derive(Default)]pub struct Speaker {lp:Section,hp:Section,last_route:Option<Route>}
impl Speaker{
 /// A new Speaker per remote stream. Local stereo approximation, not a Unity DSP parity claim.
 pub fn render(&mut self,m:MixParams,mono:&[f32],out:&mut[[f32;2]])->Result<(),&'static str>{
 out.fill([0.;2]);
 let valid_filter=|(hz,q):(f32,f32)|hz.is_finite()&&hz>0.&&q.is_finite()&&q>0.;
 if out.len()!=mono.len()||mono.len()>RATE as usize||mono.iter().any(|x|!x.is_finite())
    || !m.pan.is_finite()||!m.volume.is_finite()||!m.lowpass.is_none_or(valid_filter)||!m.highpass.is_none_or(valid_filter){
     *self=Self::default();
     return Err("invalid decoded frame or voice parameters")
 }
 if self.last_route!=Some(m.route){self.lp=Section::default();self.hp=Section::default();self.last_route=Some(m.route)}
 if m.route==Route::Silent||m.volume<=0.{self.lp=Section::default();self.hp=Section::default();return Ok(())}
 let lp=m.lowpass.map(|v|coeff(v,false));let hp=m.highpass.map(|v|coeff(v,true));
 if lp.is_none(){self.lp=Section::default()}
 if hp.is_none(){self.hp=Section::default()}
 let theta=(m.pan.clamp(-1.,1.)+1.)*std::f32::consts::FRAC_PI_4;let (r,l)=theta.sin_cos();
 for (&x,y) in mono.iter().zip(out.iter_mut()){
     let mut v=x.clamp(-1.,1.);
     if let Some(c)=hp{v=self.hp.step(v,c)}
     if let Some(c)=lp{v=self.lp.step(v,c)}
     v*=m.volume;
     if !v.is_finite(){*self=Self::default();out.fill([0.;2]);return Err("voice filter overflow")}
     y[0]=(v*l).clamp(-1.,1.);y[1]=(v*r).clamp(-1.,1.);
 }
 Ok(())}
}

