//! Explicit private import of already-exported data only. No Unity execution or exporter.
//! Never copy executables, DLLs, archives, audio/voice, or user profiles.
use crate::{paths::{self,R},sha,profile};
use serde::{Deserialize,Serialize};
use std::{collections::HashSet,path::{Path,PathBuf},fs::{self,OpenOptions},io::{Read,Write}};
const MAX_PAYLOAD:u64=4_000_000_000;
pub const MANIFEST:&str="runtime-manifest.json";
pub const RECEIPT:&str="prepared.json";
const IMPORT_STATUS:&str="verified-private-import";
const MARKER:&str=".lre-private-cache";
const MAGIC:&str="LethalRust-private-cache-v1";
#[derive(Deserialize,Serialize)]
#[serde(deny_unknown_fields)]
pub struct Manifest{pub schema:u32,pub source_profile:String,pub files:Vec<Entry>}
#[derive(Deserialize,Serialize)]
#[serde(deny_unknown_fields)]
pub struct Entry{pub path:String,pub bytes:u64,pub sha256:String}
#[derive(Deserialize,Serialize)]
#[serde(deny_unknown_fields)]
pub struct Receipt{pub schema:u32,pub source_profile:String,pub manifest_sha256:String,pub file_count:usize,pub payload_bytes:u64,pub status:String}
pub fn parse(input:&[u8])->R<(Manifest,u64)>{
 let m:Manifest=serde_json::from_slice(input).map_err(|e|format!("invalid export manifest format: {e}"))?;
 if m.schema!=1||m.source_profile!=profile::id()?||m.files.is_empty()||m.files.len()>100_000{return Err("export manifest must name the exact admitted local source profile, schema 1".into())}
 let mut seen=HashSet::new();let mut total=0u64;
 for f in &m.files{
  paths::relative(&f.path)?;
  if !seen.insert(f.path.to_ascii_lowercase())||!sha::valid(&f.sha256)||f.bytes==0||f.bytes>512*1024*1024{return Err(format!("duplicate or invalid local data entry: {}",f.path))}
  admit_name(&f.path)?;
  total=total.checked_add(f.bytes).ok_or("byte budget overflow")?;if total>=MAX_PAYLOAD{return Err("local data exceeds 4 GB budget".into())}
 }
 Ok((m,total))
}
fn admit_name(s:&str)->R<()>{
 // This is a private local data import only, never a whole directory copy.
 let s=s.to_ascii_lowercase();
 let ext=s.rsplit('.').next().unwrap_or("");
 let allowed=s=="renderer/terminal-canvas.json"||["assets/","renderer/private-output/","renderer/jeb-data/","ship-walk/private-output/","ship-walk/jeb-data/","ship-walk/weather-data/","menu/private/","atmosphere-source/","terminal/private/","dungeon-port/private/","ladder-port/target/","scrap-port/","audit/private/"].iter().any(|prefix|s.starts_with(prefix));
 let kind=matches!(ext,"json"|"jsonl"|"obj"|"png"|"ttf"|"bin"|"skin"|"u16le"|"rgba"|"native-bc");
 // Refuse media and executable content by path. Optional user-owned audio must be supplied
 // manually by the player into the private media profile; never sourced by this launcher.
 let unsafe_component=s.split('/').any(|p|matches!(p,"audio-port"|"user-media"|"music"|"voice"|"wav"|"ogg"|"plugins"|"managed"|"bepinex"|"steamfix"|"native-slots"|"user-settings"|"saves"|"save"|"mods"));
 if !allowed||!kind||unsafe_component||s.ends_with("/runtime-manifest.json")||s.ends_with("/prepared.json"){return Err(format!("not an admitted private-data path: {s}"))}
 Ok(())
}
fn content(p:&Path,rel:&str)->R<()>{
 let mut f=fs::File::open(p).map_err(|e|e.to_string())?;let mut b=[0u8;32];let n=f.read(&mut b).map_err(|e|e.to_string())?;let b=&b[..n];
 if b.starts_with(b"MZ")||b.starts_with(b"\x7fELF")||b.starts_with(b"PK\x03\x04")||b.starts_with(b"RIFF")||b.starts_with(b"RIFX")||b.starts_with(b"OggS")||b.starts_with(b"fLaC")||b.starts_with(b"ID3")||b.starts_with(b"FSB5")||b.starts_with(b"FSB4"){return Err(format!("executable/archive/audio signature rejected: {rel}"))}
 let rel=rel.to_ascii_lowercase();
 if rel.ends_with(".png")&&!b.starts_with(b"\x89PNG\r\n\x1a\n"){return Err("invalid PNG signature".into())}
 if rel.ends_with(".ttf")&&!b.starts_with(&[0,1,0,0])&&!b.starts_with(b"OTTO")&&!b.starts_with(b"true"){return Err("invalid font signature".into())}
 if rel.ends_with(".json")||rel.ends_with(".jsonl"){let text=b.strip_prefix(&[0xef,0xbb,0xbf]).unwrap_or(b);if !text.iter().copied().find(|c|!c.is_ascii_whitespace()).is_some_and(|c|matches!(c,b'{'|b'[')){return Err("expected JSON data".into())}}
 if rel.ends_with(".obj")&&!b.iter().all(|c|*c==9||*c==10||*c==13||(*c>=32&&*c<127)){return Err("invalid OBJ signature".into())}
 Ok(())
}
fn validate_file(root:&Path,f:&Entry)->R<PathBuf>{
 let p=paths::file(&root.join(paths::relative(&f.path)?))?;
 if !paths::within(&p,root)||fs::metadata(&p).map_err(|e|e.to_string())?.len()!=f.bytes||!sha::file(&p)?.eq_ignore_ascii_case(&f.sha256){return Err(format!("private data missing or hash/size mismatch: {}",f.path))}
 content(&p,&f.path)?;Ok(p)
}
fn write_new(p:&Path,b:&[u8])->R<()>{let mut f=OpenOptions::new().write(true).create_new(true).open(p).map_err(|e|format!("{}: {e}",p.display()))?;f.write_all(b).and_then(|_|f.sync_all()).map_err(|e|e.to_string())}
fn private_cache(p:&Path,create:bool)->R<PathBuf>{
 paths::reject_repo_or_game(p)?;
 let p=if create{paths::ensure_dir(p)?}else{paths::dir(p)?};paths::reject_repo_or_game(&p)?;
 let marker=p.join(MARKER);
 if marker.exists(){if paths::read_limit(&marker,128)?!=MAGIC.as_bytes(){return Err("private cache marker invalid".into())}}
 else if create{
  if fs::read_dir(&p).map_err(|e|e.to_string())?.next().is_some(){return Err("cache directory is not empty or marked as owned by Lethal Rust; pick a new private directory".into())}
  write_new(&marker,MAGIC.as_bytes())?
 }else{return Err("not a prepared private cache; use prepare first".into())}
 Ok(p)
}
fn data_child(cache:&Path)->R<PathBuf>{Ok(cache.join(profile::id()?))}
fn reject_unlisted(root:&Path,m:&Manifest)->R<()>{
 let listed:HashSet<_>=m.files.iter().map(|f|f.path.to_ascii_lowercase()).collect();
 let mut visited=0usize;let mut stack=vec![(root.to_owned(),String::new())];
 while let Some((dir,prefix))=stack.pop(){
  for it in fs::read_dir(&dir).map_err(|e|e.to_string())?{
   let e=it.map_err(|e|e.to_string())?;let name=e.file_name().into_string().map_err(|_|"invalid filename in cache")?;
   if !paths::component(&name){return Err("invalid filename in cache".into())}
   let rel=if prefix.is_empty(){name.clone()}else{format!("{prefix}/{name}")};let key=rel.to_ascii_lowercase();
   visited+=1;if visited>150_000{return Err("private cache directory budget exceeded".into())}
   if prefix.is_empty()&&matches!(key.as_str(),"user-settings"|"native-campaign-slots"|"user-media"){paths::dir(&e.path())?;continue}
   if key=="progress-save/native-slots"{paths::dir(&e.path())?;continue}
   if e.file_type().map_err(|e|e.to_string())?.is_dir(){let p=paths::dir(&e.path())?;if !paths::within(&p,root){return Err("cache directory escape".into())}stack.push((p,rel));continue}
   paths::file(&e.path())?;
   if !listed.contains(&key)&&key!=MANIFEST&&key!=RECEIPT{return Err(format!("unlisted file within immutable private cache: {rel}"))}
  }
 }
 Ok(())
}
pub fn inspect(cache:&Path)->R<(PathBuf,Receipt)>{
 let p=data_child(&private_cache(cache,false)?)?;let p=paths::dir(&p)?;
 let raw=paths::read_limit(&p.join(MANIFEST),32*1024*1024)?;let(m,total)=parse(&raw)?;
 let r:Receipt=serde_json::from_slice(&paths::read_limit(&p.join(RECEIPT),4096)?).map_err(|e|e.to_string())?;
 let digest=sha::bytes(&raw)?;
 if r.schema!=1||r.status!=IMPORT_STATUS||r.source_profile!=m.source_profile||r.manifest_sha256!=digest||r.file_count!=m.files.len()||r.payload_bytes!=total{return Err("private import receipt does not match data manifest".into())}
 for f in &m.files{validate_file(&p,f)?;}
 reject_unlisted(&p,&m)?;
 Ok((p,r))
}
pub fn prepare(game:&Path,export:&Path,manifest:&Path,cache:&Path,confirm:bool)->R<(PathBuf,Receipt)>{
 if !confirm{return Err("explicit --confirm-local required: you authorize import of your already-exported data into private cache; no original game is extracted by this tool".into())}
 let export=paths::dir(export)?;let manifest=paths::file(manifest)?;
 if !paths::within(&manifest,&export){return Err("export manifest must be inside the explicitly selected export root".into())}
 // Never write the installation or source export. Establish path disjointness before creating cache.
 paths::reject_repo_or_game(cache)?;
 let existing=cache.ancestors().find(|p|p.exists()).ok_or("cache path has no existing ancestor")?;
 let canonical=paths::dir(existing)?;
 let suffix=cache.strip_prefix(existing).map_err(|_|"cache ancestor")?;
 let projected=canonical.join(suffix);
 paths::disjoint(&projected,&export)?;paths::disjoint(&projected,game)?;
 profile::verify(game)?;
 let raw=paths::read_limit(&manifest,32*1024*1024)?;let(m,total)=parse(&raw)?;
 let cache=private_cache(cache,true)?;paths::disjoint(&cache,&export)?;paths::disjoint(&cache,game)?;
 let dest=data_child(&cache)?;
 let fingerprint=sha::bytes(&raw)?;
 if dest.exists(){let(p,r)=inspect(&cache)?;if r.manifest_sha256!=fingerprint{return Err("existing prepared cache belongs to another export; choose a different --cache-root; existing saves were not touched".into())}return Ok((p,r))}
 let nonce=std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_err(|e|e.to_string())?.as_nanos();
 let tmp=cache.join(format!(".import-{}-{nonce}",std::process::id()));
 fs::create_dir(&tmp).map_err(|e|e.to_string())?;
 for f in &m.files{
  let src=validate_file(&export,f)?;let dst=tmp.join(paths::relative(&f.path)?);
  paths::ensure_dir(dst.parent().ok_or("import directory")?)?;
  let mut fin=fs::File::open(&src).map_err(|e|e.to_string())?;let mut fout=OpenOptions::new().create_new(true).write(true).open(&dst).map_err(|e|e.to_string())?;
  let n=std::io::copy(&mut (&mut fin).take(f.bytes+1),&mut fout).map_err(|e|e.to_string())?;
  fout.sync_all().map_err(|e|e.to_string())?;drop(fout);
  if n!=f.bytes{ return Err("export file changed while importing; incomplete .import directory retained".into())}
  validate_file(&tmp,f)?;
 }
 let r=Receipt{schema:1,source_profile:m.source_profile,manifest_sha256:fingerprint,file_count:m.files.len(),payload_bytes:total,status:IMPORT_STATUS.into()};
 write_new(&tmp.join(MANIFEST),&raw)?;write_new(&tmp.join(RECEIPT),&serde_json::to_vec_pretty(&r).map_err(|e|e.to_string())?)?;
 if dest.exists(){return Err("cache changed concurrently; incomplete import retained; no overwrite".into())}
 fs::rename(&tmp,&dest).map_err(|e|format!("atomic import commit: {e}"))?;
 inspect(&cache)
}
#[cfg(test)]mod tests{
 use super::*;
 fn m(path:&str,hash:&str)->Vec<u8>{serde_json::to_vec(&serde_json::json!({"schema":1,"source_profile":profile::id().unwrap(),"files":[{"path":path,"bytes":42,"sha256":hash}]})).unwrap()}
 #[test]fn corrupt_payload_and_audio_signature(){
  let base=std::env::temp_dir().join(format!("lre-launcher-manifest-test-{}-{}",std::process::id(),std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
  let root=paths::ensure_dir(&base).unwrap();paths::ensure_dir(&root.join("assets")).unwrap();
  let payload=b"{}";let p=root.join("assets/data.json");fs::write(&p,payload).unwrap();
  let entry=Entry{path:"assets/data.json".into(),bytes:payload.len()as u64,sha256:sha::bytes(payload).unwrap()};
  assert!(validate_file(&root,&entry).is_ok());
  fs::write(&p,b"[]").unwrap();assert!(validate_file(&root,&entry).is_err());
  fs::write(&p,b"RIFFfake").unwrap();assert!(content(&p,"assets/sound.json").is_err());
  let checked=paths::dir(&base).unwrap();assert_eq!(checked,root);assert!(paths::within(&checked,&paths::dir(&std::env::temp_dir()).unwrap()));fs::remove_dir_all(checked).unwrap();
 }
 #[test]fn import_schema(){let h="ab".repeat(32);assert!(parse(&m("assets/ship-visible-interior-fixture/manifest.json",&h)).is_ok());for p in ["assets/../bad.json","user-settings/native-menu-v3.json","audio-port/private/song.wav","assets/song.ogg","assets/host.dll","assets/native-slots/slot.json"]{assert!(parse(&m(p,&h)).is_err(),"{p}")}assert!(parse(&m("assets/ok.json","bad")).is_err());assert!(parse(b"{bad").is_err());}
}
