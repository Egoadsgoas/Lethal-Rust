//! Windows-path admission: don't follow links, aliases, or arbitrary export paths.
use std::{fs,path::{Path,PathBuf,Component},io::Read};
pub type R<T>=Result<T,String>;
fn info(p:&Path)->R<fs::Metadata>{let m=fs::symlink_metadata(p).map_err(|e|format!("{}: {e}",p.display()))?;if m.file_type().is_symlink(){return Err(format!("link rejected: {}",p.display()))}#[cfg(windows)]{use std::os::windows::fs::MetadataExt;if m.file_attributes()&0x400!=0{return Err(format!("reparse point rejected: {}",p.display()))}}Ok(m)}
pub fn existing(p:&Path)->R<PathBuf>{
 if !p.is_absolute(){return Err(format!("absolute path required: {}",p.display()))}
 let mut cur=PathBuf::new();
 for c in p.components(){match c{Component::Prefix(_) | Component::RootDir=>cur.push(c.as_os_str()),Component::Normal(_)=>{cur.push(c.as_os_str());info(&cur)?;},_=>return Err("dot or parent component rejected".into())}}
 let q=fs::canonicalize(p).map_err(|e|format!("{}: {e}",p.display()))?;
 Ok(q)
}
pub fn dir(p:&Path)->R<PathBuf>{let p=existing(p)?;if !info(&p)?.is_dir(){return Err(format!("directory expected: {}",p.display()))}Ok(p)}
pub fn file(p:&Path)->R<PathBuf>{let p=existing(p)?;if !info(&p)?.is_file(){return Err(format!("ordinary file expected: {}",p.display()))}Ok(p)}
pub fn ensure_dir(p:&Path)->R<PathBuf>{
 if !p.is_absolute(){return Err("absolute output path required".into())}
 let mut cur=PathBuf::new();
 for c in p.components(){match c{Component::Prefix(_) | Component::RootDir=>cur.push(c.as_os_str()),Component::Normal(_)=>{cur.push(c.as_os_str());match fs::symlink_metadata(&cur){Ok(_)=>{if !info(&cur)?.is_dir(){return Err("non-directory in output path".into())}},Err(e)if e.kind()==std::io::ErrorKind::NotFound=>{fs::create_dir(&cur).map_err(|e|format!("create directory {}: {e}",cur.display()))?;info(&cur)?;},Err(e)=>return Err(e.to_string())}},_=>return Err("output path alias".into())}}dir(p)
}
fn fold(p:&Path)->String{p.to_string_lossy().trim_end_matches(['\\','/']).replace('/',"\\").to_ascii_lowercase()}
pub fn within(a:&Path,b:&Path)->bool{let a=fold(a);let b=fold(b);a==b||a.starts_with(&(b+"\\"))}
pub fn disjoint(a:&Path,b:&Path)->R<()>{if within(a,b)||within(b,a){Err(format!("overlapping input/output roots: {} / {}",a.display(),b.display()))}else{Ok(())}}
pub fn component(s:&str)->bool{
 if s.is_empty()||s.len()>128||s=="."||s==".."||s.ends_with(['.',' '])||s.chars().any(|c|c.is_control()||matches!(c,'\\'|'/'|':'|'<'|'>'|'?'|'*'|'|'|'"')){return false}
 let stem=s.split('.').next().unwrap_or("").trim_end().to_ascii_uppercase();
 !matches!(stem.as_str(),"CON"|"PRN"|"NUL"|"AUX"|"COM1"|"COM2"|"COM3"|"COM4"|"COM5"|"COM6"|"COM7"|"COM8"|"COM9"|"LPT1"|"LPT2"|"LPT3"|"LPT4"|"LPT5"|"LPT6"|"LPT7"|"LPT8"|"LPT9"|"CONIN$"|"CONOUT$") && !stem.starts_with("COM¹")&&!stem.starts_with("COM²")&&!stem.starts_with("COM³")&&!stem.starts_with("LPT¹")&&!stem.starts_with("LPT²")&&!stem.starts_with("LPT³")
}
pub fn relative(s:&str)->R<PathBuf>{if s.len()>256||!s.contains('/')||!s.split('/').all(component){return Err(format!("unsafe relative export file: {s}"))}Ok(s.split('/').collect())}
pub fn source_rel(s:&str)->R<PathBuf>{if s.len()>256||!s.split('/').all(component){return Err(format!("unsafe source record {s}"))}Ok(s.split('/').collect())}
pub fn read_limit(p:&Path,max:u64)->R<Vec<u8>>{let p=file(p)?;let mut f=fs::File::open(&p).map_err(|e|e.to_string())?;if f.metadata().map_err(|e|e.to_string())?.len()>max{return Err(format!("file over budget: {}",p.display()))}let mut b=vec![];(&mut f).take(max+1).read_to_end(&mut b).map_err(|e|e.to_string())?;if b.len() as u64>max{return Err("file grew during read".into())}Ok(b)}
pub fn reject_repo_or_game(p:&Path)->R<()>{
 for a in p.ancestors(){if a.join("SOURCE-MANIFEST.json").is_file()||a.join(".git").exists()||a.join("Lethal Company_Data").exists()||a.file_name().and_then(|x|x.to_str()).is_some_and(|x|x.eq_ignore_ascii_case("steamapps")||x.eq_ignore_ascii_case("original-port")){return Err("private cache may not be under a source repository, game install or Steam library".into())}}Ok(())
}
#[cfg(test)]mod tests{use super::*;#[test]fn aliases(){for p in ["assets/../x","assets/x:stream","assets/a/COM1.png","assets/x. ","assets/./x","assets//x","/assets/x","assets/x\\evil"]{assert!(relative(p).is_err(),"{p}")}assert!(relative("assets/real model.png").is_ok());}}
