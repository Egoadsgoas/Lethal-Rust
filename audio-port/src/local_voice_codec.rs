//! Opt-in offline Windows adapter for the user's installed Dissonance/Opus library.
//! The binary is never packaged or searched by PATH. No network or microphone APIs.
use crate::voice::{FRAME,RATE};
use std::ffi::{c_void,CStr};use std::fs::OpenOptions;use std::io::Read;use std::os::windows::{ffi::OsStrExt,fs::OpenOptionsExt};use std::path::Path;
type P=*mut c_void;
type CreateE=unsafe extern "C" fn(i32,i32,i32,*mut i32)->P;
type CreateD=unsafe extern "C" fn(i32,i32,*mut i32)->P;
type Destroy=unsafe extern "C" fn(P);
type Enc=unsafe extern "C" fn(P,*const f32,i32,*mut u8,i32)->i32;
type Dec=unsafe extern "C" fn(P,*const u8,i32,*mut f32,i32,i32)->i32;
type Ctl=unsafe extern "C" fn(P,i32,i32)->i32;
#[link(name="kernel32")]
extern "system"{fn LoadLibraryExW(p:*const u16,file:P,flags:u32)->P;fn FreeLibrary(module:P)->i32;fn GetProcAddress(module:P,name:*const u8)->P;}
struct Module(P);
impl Drop for Module{fn drop(&mut self){unsafe{FreeLibrary(self.0);}}}
impl Module{fn sym(&self,n:&'static [u8])->Result<P,String>{let p=unsafe{GetProcAddress(self.0,n.as_ptr())};if p.is_null(){Err(format!("Missing local Opus export {}",String::from_utf8_lossy(n)))}else{Ok(p)}}}
pub enum Quality{OriginalMedium,OriginalHigh}
pub struct Codec{enc:P,dec:P,ed:Destroy,dd:Destroy,encode:Enc,decode:Dec,_module:Module}
impl Drop for Codec{fn drop(&mut self){unsafe{(self.ed)(self.enc);(self.dd)(self.dec);}}}
impl Codec{
 pub fn from_install(root:&Path,quality:Quality)->Result<Self,String>{
 if !root.is_absolute(){return Err("Expected absolute original installation directory".into())}
 let canonical=root.canonicalize().map_err(|e|e.to_string())?;
 let path=canonical.join("Lethal Company_Data/Plugins/x86_64/opus.dll").canonicalize().map_err(|e|e.to_string())?;
 if !path.starts_with(&canonical){return Err("Opus outside installation".into())}
 // Deny writes/deletion while verifying and loading. Only an exact, pinned file is eligible.
 let f=OpenOptions::new().read(true).share_mode(1).open(&path).map_err(|e|e.to_string())?;
 if f.metadata().map_err(|e|e.to_string())?.len()!=359936{return Err("Unsupported installed codec".into())}
 let mut bytes=Vec::new();(&f).take(359937).read_to_end(&mut bytes).map_err(|e|e.to_string())?;
 crate::pcm::validate_wave_export(&bytes,"6D04AC06522189FD0839D45147A0DAA2F6D9F12A70C4D4BBE39647FC29FF068A").map_err(|_|"Unrecognized installed Opus DLL")?;
 let path=path.as_os_str().encode_wide().chain(Some(0)).collect::<Vec<_>>();
 // Restrict imports to System32; absolute file has just been verified.
 let raw=unsafe{LoadLibraryExW(path.as_ptr(),std::ptr::null_mut(),0x800)};if raw.is_null(){return Err(format!("Local Opus load: {}",std::io::Error::last_os_error()))}
 let m=Module(raw);macro_rules! fun{($ty:ty,$n:literal)=>{{let raw=m.sym(concat!($n,"\0").as_bytes())?;unsafe{std::mem::transmute::<P,$ty>(raw)}}}}
 let ce=fun!(CreateE,"opus_encoder_create");let cd=fun!(CreateD,"opus_decoder_create");let ed=fun!(Destroy,"opus_encoder_destroy");let dd=fun!(Destroy,"opus_decoder_destroy");let encode=fun!(Enc,"opus_encode_float");let decode=fun!(Dec,"opus_decode_float");let ctl=fun!(Ctl,"dissonance_opus_encoder_ctl_in");
 let version=fun!(unsafe extern "C" fn()->*const i8,"opus_get_version_string");let v=unsafe{version()};if v.is_null()||!unsafe{CStr::from_ptr(v)}.to_bytes().starts_with(b"libopus "){return Err("Invalid installed Opus version".into())}
 let mut err=0;let enc=unsafe{ce(RATE as i32,1,2048,&mut err)};if enc.is_null()||err!=0{return Err(format!("Opus encoder {err}"))}
 let dec=unsafe{cd(RATE as i32,1,&mut err)};if dec.is_null()||err!=0{unsafe{ed(enc)};return Err(format!("Opus decoder {err}"))}
 let c=Self{enc,dec,ed,dd,encode,decode,_module:m};let br=match quality{Quality::OriginalMedium=>17000,Quality::OriginalHigh=>24000};
 // Opus SET_BITRATE and SET_INBAND_FEC from the installed Dissonance API.
 if unsafe{ctl(c.enc,4002,br)}!=0||unsafe{ctl(c.enc,4012,1)}!=0{return Err("Opus parameter rejected".into())}
 Ok(c)
 }
 pub fn encode(&mut self,mono:&[f32;FRAME],packet:&mut[u8;1275])->Result<usize,String>{
 if mono.iter().any(|s|!s.is_finite()||s.abs()>1.){return Err("Invalid input sample".into())}
 let n=unsafe{(self.encode)(self.enc,mono.as_ptr(),FRAME as i32,packet.as_mut_ptr(),packet.len() as i32)};if !(1..=packet.len() as i32).contains(&n){return Err(format!("Opus encode {n}"))}Ok(n as usize)
 }
 pub fn decode(&mut self,packet:&[u8],mono:&mut[f32;FRAME])->Result<(),String>{mono.fill(0.);
 if packet.is_empty()||packet.len()>1275{return Err("Invalid packet size".into())}
 let n=unsafe{(self.decode)(self.dec,packet.as_ptr(),packet.len() as i32,mono.as_mut_ptr(),FRAME as i32,0)};
 if n!=FRAME as i32||mono.iter().any(|v|!v.is_finite()){mono.fill(0.);return Err(format!("Opus frame {n}"))}Ok(())
 }
}
