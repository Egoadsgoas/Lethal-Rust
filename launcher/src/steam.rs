//! Read-only Steam discovery via the normal Windows registry and KeyValues files.
use crate::paths::{self,R};
use std::{collections::BTreeMap,path::{Path,PathBuf}};
#[derive(Debug,Clone)]
enum V{Text(String),Obj(BTreeMap<String,V>)}
impl V{fn field(&self,k:&str)->Option<&V>{if let V::Obj(a)=self{a.get(&k.to_ascii_lowercase())}else{None}}fn text(&self)->Option<&str>{if let V::Text(s)=self{Some(s)}else{None}}}
#[derive(Debug,PartialEq,Eq)]
enum T{Word(String),Open,Close}
fn tokens(src:&str)->R<Vec<T>>{
 let mut iter=src.trim_start_matches('\u{feff}').chars().peekable();let mut out=vec![];
 while let Some(c)=iter.next(){match c{
  x if x.is_whitespace()=>{},
  '/' if iter.peek()==Some(&'/')=>{for x in iter.by_ref(){if x=='\n'{break}}},
  '{'=>out.push(T::Open),'}'=>out.push(T::Close),
  '"'=>{let mut s=String::new();let mut finished=false;while let Some(x)=iter.next(){if x=='"'{finished=true;break}if x=='\\'{match iter.peek().copied(){Some('\\'|'"')=>s.push(iter.next().unwrap()),_=>s.push('\\')}}else{s.push(x)}if s.len()>16*1024{return Err("oversized VDF string".into())}}if !finished{return Err("unterminated VDF quote".into())}out.push(T::Word(s));},
  x=>{let mut s=String::from(x);while iter.peek().is_some_and(|x|!x.is_whitespace()&&!matches!(x,'{'|'}'|'"')){s.push(iter.next().unwrap())}if s.len()>16*1024{return Err("oversized token".into())}out.push(T::Word(s))}
 }if out.len()>150_000{return Err("VDF token limit".into())}}
 Ok(out)
}
fn parse(src:&str)->R<V>{
 fn object(ts:&[T],i:&mut usize,depth:u32,nested:bool)->R<V>{
  if depth>32{return Err("VDF nesting limit".into())}let mut m=BTreeMap::new();while *i<ts.len(){
   let key=match &ts[*i]{T::Word(s)=>s.to_ascii_lowercase(),T::Close if nested=>{*i+=1;return Ok(V::Obj(m))},_=>return Err("unexpected VDF key".into())};*i+=1;
   let v=match ts.get(*i){Some(T::Word(s))=>{*i+=1;V::Text(s.clone())},Some(T::Open)=>{*i+=1;object(ts,i,depth+1,true)?},_=>return Err("missing VDF value".into())};if m.insert(key,v).is_some(){return Err("duplicate VDF key".into())}
  }if nested{Err("unterminated VDF object".into())}else{Ok(V::Obj(m))}
 }
 object(&tokens(src)?,&mut 0,0,false)
}
fn read_vdf(p:&Path)->R<V>{let b=paths::read_limit(p,4*1024*1024)?;let s=std::str::from_utf8(&b).map_err(|_|"not UTF-8 KeyValues")?;parse(s)}
fn library_paths(v:&V)->R<Vec<PathBuf>>{
 let Some(V::Obj(lib))=v.field("libraryfolders") else{return Err("missing libraryfolders".into())};
 let mut out=vec![];for(k,x)in lib{if k.parse::<u32>().is_err(){continue}
  let path=x.text().or_else(||x.field("path")?.text()).ok_or("missing numeric library path")?;
  let p=PathBuf::from(path);if !p.is_absolute(){return Err("relative Steam library path".into())}out.push(p);
 }if out.len()>256{return Err("Steam library limit".into())}Ok(out)
}
fn app_dir(v:&V)->R<(String,String)>{
 let app=v.field("appstate").ok_or("missing Steam AppState")?;
 if app.field("appid").and_then(V::text)!=Some("1966720"){return Err("wrong Steam application id".into())}
 if app.field("stateflags").and_then(V::text).and_then(|v|v.parse::<u32>().ok())!=Some(4){return Err("Steam installation not in complete Installed state".into())}
 let dir=app.field("installdir").and_then(V::text).filter(|s|paths::component(s)).ok_or("unsafe Steam installdir")?;
 let build=app.field("buildid").and_then(V::text).filter(|s|!s.is_empty()&&s.bytes().all(|b|b.is_ascii_digit())).ok_or("missing Steam build id")?;
 Ok((dir.into(),build.into()))
}
#[cfg(windows)]
fn reg(key:&str,name:&str,machine:bool,view:u32)->Option<PathBuf>{
 use std::ffi::c_void;
 #[link(name="advapi32")]unsafe extern "system"{
 fn RegGetValueW(h:*mut c_void,sub:*const u16,value:*const u16,flags:u32,ty:*mut u32,data:*mut c_void,bytes:*mut u32)->i32;
 }
 let h=(if machine{0x80000002u32}else{0x80000001u32})as i32 as isize as *mut c_void;
 let w=|s:&str|s.encode_utf16().chain([0]).collect::<Vec<u16>>();let (k,n)=(w(key),w(name));let mut size=0u32;
 let flags=2|view;
 if unsafe{RegGetValueW(h,k.as_ptr(),n.as_ptr(),flags,std::ptr::null_mut(),std::ptr::null_mut(),&mut size)}!=0||size<2||size>32768||size%2!=0{return None}
 let mut v=vec![0u16;size as usize/2];
 if unsafe{RegGetValueW(h,k.as_ptr(),n.as_ptr(),flags,std::ptr::null_mut(),v.as_mut_ptr().cast(),&mut size)}!=0{return None}
 let end=v.iter().position(|x|*x==0)?;let s=String::from_utf16(&v[..end]).ok()?;let p=PathBuf::from(s);p.is_absolute().then_some(p)
}
fn registry_roots()->Vec<PathBuf>{
 let mut out=vec![];
 #[cfg(windows)] {
  for (m,views) in [(false,vec![0]),(true,vec![0x10000,0x20000])]{for view in views{for k in ["SteamPath","InstallPath"]{if let Some(p)=reg("Software\\Valve\\Steam",k,m,view){out.push(p)}}}}
 }
 for e in ["ProgramFiles(x86)","ProgramFiles"]{if let Some(p)=std::env::var_os(e){out.push(PathBuf::from(p).join("Steam"))}}
 out
}
#[derive(serde::Serialize,Debug)]
pub struct Candidate{pub path:PathBuf,pub source:String,pub steam_build:Option<String>}
pub fn manual(p:&Path)->R<Candidate>{let p=paths::dir(p)?;paths::file(&p.join("Lethal Company.exe"))?;paths::dir(&p.join("Lethal Company_Data"))?;Ok(Candidate{path:p,source:"manual local install (not a license attestation)".into(),steam_build:None})}
pub fn find(explicit:Option<&Path>)->(Vec<Candidate>,Vec<String>){
 let roots=explicit.map(|p|vec![p.to_owned()]).unwrap_or_else(registry_roots);
 let mut seen=Vec::<PathBuf>::new();let mut games=Vec::<Candidate>::new();let mut issues=vec![];
 for r in roots{let Ok(r)=paths::dir(&r)else{continue};if seen.iter().any(|p|paths::within(p,&r)&&paths::within(&r,p)){continue}seen.push(r.clone());
  let mut libraries=vec![r.clone()];let v=r.join("steamapps/libraryfolders.vdf");
  match read_vdf(&v).and_then(|v|library_paths(&v)){Ok(v)=>libraries.extend(v),Err(e)=>issues.push(format!("Steam library index unavailable: {e}"))}
  let mut seen_lib=Vec::<PathBuf>::new();
  for l in libraries{let Ok(l)=paths::dir(&l)else{continue};if seen_lib.iter().any(|p|paths::within(p,&l)&&paths::within(&l,p)){continue}seen_lib.push(l.clone());let acf=l.join("steamapps/appmanifest_1966720.acf");if !acf.is_file(){continue}
   match read_vdf(&acf).and_then(|v|app_dir(&v)).and_then(|(d,b)|{let mut c=manual(&l.join("steamapps/common").join(d))?;c.source="Steam library appmanifest 1966720".into();c.steam_build=Some(b);Ok(c)}){
    Ok(c)if !games.iter().any(|x|paths::within(&x.path,&c.path)&&paths::within(&c.path,&x.path))=>games.push(c),Ok(_)=>{},Err(e)=>issues.push(format!("Steam application manifest rejected: {e}"))
   }
  }
 }
 (games,issues)
}
#[cfg(test)]mod tests{
 use super::*;
 #[test]fn modern_legacy_vdf(){let v=parse(r#"// comment
 "libraryfolders" {"0" {"path" "C:\\Program Files (x86)\\Steam" "apps" {"1966720" "123"}} "1" "D:\\Steam Lib" }"#).unwrap();
 let a=library_paths(&v).unwrap();assert_eq!(a.len(),2);assert_eq!(a[1].to_string_lossy(),r"D:\Steam Lib");}
 #[test]fn escaped_quote(){let v=parse(r#""root" {"path" "D:\\a\"b"}"#).unwrap();assert_eq!(v.field("root").unwrap().field("path").unwrap().text(),Some("D:\\a\"b"));}
 #[test]fn corrupt_app(){for x in [r#""AppState" {"appid" "123" "stateflags" "4" "installdir" "Lethal Company" "buildid" "1"}"#,r#""AppState" {"appid" "1966720" "stateflags" "4" "installdir" ".." "buildid" "1"}"#,r#""AppState" {"appid" "1966720" "stateflags" "2" "installdir" "Lethal Company" "buildid" "1"}"#]{assert!(app_dir(&parse(x).unwrap()).is_err());}assert!(parse(r#""libraryfolders" {"0" "D:\\x" "0" "D:\\y"}"#).is_err());assert!(parse(r#""libraryfolders" {"0" "bad"#).is_err());}
}
