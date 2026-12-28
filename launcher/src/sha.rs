//! SHA-256 through Windows CNG. Hash production files in bounded chunks.
use std::{io::Read,ffi::c_void,path::Path,fs::File};
type R<T>=Result<T,String>;
#[cfg(windows)]
mod cng{
 use super::*;
 type H=*mut c_void;
 #[link(name="bcrypt")]
 unsafe extern "system"{
  fn BCryptOpenAlgorithmProvider(h:*mut H,id:*const u16,implementation:*const u16,flags:u32)->i32;
  fn BCryptGetProperty(h:H,id:*const u16,out:*mut u8,len:u32,result:*mut u32,flags:u32)->i32;
  fn BCryptCreateHash(h:H,out:*mut H,obj:*mut u8,len:u32,secret:*const u8,slen:u32,flags:u32)->i32;
  fn BCryptHashData(h:H,data:*const u8,len:u32,flags:u32)->i32;
  fn BCryptFinishHash(h:H,out:*mut u8,len:u32,flags:u32)->i32;
  fn BCryptDestroyHash(h:H)->i32;
  fn BCryptCloseAlgorithmProvider(h:H,flags:u32)->i32;
 }
 fn wide(s:&str)->Vec<u16>{s.encode_utf16().chain([0]).collect()}
 fn ok(r:i32)->R<()> {if r<0{Err(format!("Windows SHA-256 status 0x{:08x}",r as u32))}else{Ok(())}}
 struct Alg(H);impl Drop for Alg{fn drop(&mut self){unsafe{BCryptCloseAlgorithmProvider(self.0,0)};}}
 struct Hash(H);impl Drop for Hash{fn drop(&mut self){unsafe{BCryptDestroyHash(self.0)};}}
 pub fn digest(mut input:impl Read)->R<String>{
  let mut h=std::ptr::null_mut();unsafe{ok(BCryptOpenAlgorithmProvider(&mut h,wide("SHA256").as_ptr(),std::ptr::null(),0))?};
  let a=Alg(h);
  let length=|p:&str|->R<u32>{
   let(mut n,mut got)=(0u32,0);unsafe{ok(BCryptGetProperty(a.0,wide(p).as_ptr(),(&mut n as *mut u32).cast(),4,&mut got,0))?}if got!=4{return Err("unexpected CNG property length".into())}Ok(n)
  };
  let n=length("ObjectLength")?;if n==0||n>1024*1024||length("HashDigestLength")?!=32{return Err("invalid CNG SHA-256 sizing".into())}
  let mut object=vec![0u8;n as usize];let mut h=std::ptr::null_mut();unsafe{ok(BCryptCreateHash(a.0,&mut h,object.as_mut_ptr(),n,std::ptr::null(),0,0))?}
  let hash=Hash(h);let mut buf=[0u8;65536];
  loop{let n=input.read(&mut buf).map_err(|e|e.to_string())?;if n==0{break}unsafe{ok(BCryptHashData(hash.0,buf.as_ptr(),n as u32,0))?}}
  let mut out=[0u8;32];unsafe{ok(BCryptFinishHash(hash.0,out.as_mut_ptr(),32,0))?}
  Ok(out.iter().map(|b|format!("{b:02x}")).collect())
 }
}
pub fn bytes(data:&[u8])->R<String>{#[cfg(windows)] {cng::digest(data)} #[cfg(not(windows))] {let _=data;Err("Windows CNG needed".into())}}
pub fn file(path:&Path)->R<String>{#[cfg(windows)] {cng::digest(File::open(path).map_err(|e|e.to_string())?)} #[cfg(not(windows))] {let _=path;Err("Windows CNG needed".into())}}
pub fn valid(s:&str)->bool{s.len()==64&&s.bytes().all(|b|b.is_ascii_hexdigit())}
#[cfg(test)]mod tests{#[test]fn nist_vector(){assert_eq!(super::bytes(b"abc").unwrap(),"ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad")}}
