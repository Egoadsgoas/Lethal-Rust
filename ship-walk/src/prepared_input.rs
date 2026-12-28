//! Read-only, bounded runtime files from an explicitly prepared per-user cache.
//! No search for original installs or implicit extraction.
use std::{fs,io::Read,path::{Path,Component}};
const PROFILE:&str="v81-local-fingerprint-874a3f9e68a6";
fn regular(m:&fs::Metadata)->bool {
    if m.file_type().is_symlink(){return false}
    #[cfg(windows)] {use std::os::windows::fs::MetadataExt;if m.file_attributes()&0x400!=0{return false}}
    true
}
fn read_raw(root:&Path,rel:&Path,max:usize)->Result<Vec<u8>,String>{
    if max==0||rel.as_os_str().is_empty()||rel.components().any(|c|!matches!(c,Component::Normal(_))){return Err("invalid prepared runtime path".into())}
    if !root.is_absolute(){return Err("absolute prepared cache path required".into())}
    let mut cursor=std::path::PathBuf::new();
    for c in root.components(){ match c{Component::Prefix(_)|Component::RootDir=>cursor.push(c.as_os_str()),Component::Normal(_)=>{cursor.push(c.as_os_str());if !regular(&fs::symlink_metadata(&cursor).map_err(|e|format!("prepared cache: {e}"))?){return Err("prepared cache path contains a link".into())}},_=>return Err("alias in prepared cache path".into())} }
    let base=root.canonicalize().map_err(|e|format!("prepared cache: {e}"))?;
    if !base.is_dir()||!regular(&fs::symlink_metadata(root).map_err(|e|e.to_string())?){return Err("prepared cache root is not an ordinary directory".into())}
    let mut path=base.clone();
    for c in rel.components(){path.push(c.as_os_str());let m=fs::symlink_metadata(&path).map_err(|e|format!("Missing prepared resource {}: {e}",rel.display()))?;if !regular(&m){return Err(format!("linked prepared resource refused: {}",rel.display()))}}
    if path.canonicalize().map_err(|e|e.to_string())?!=path||!path.starts_with(&base){return Err("prepared resource escaped cache".into())}
    let mut options=fs::OpenOptions::new();options.read(true);
    #[cfg(windows)]{use std::os::windows::fs::OpenOptionsExt; options.share_mode(1).custom_flags(0x00200000);}
    let f=options.open(&path).map_err(|e|format!("prepared resource {}: {e}",rel.display()))?;
    let m=f.metadata().map_err(|e|e.to_string())?;if !m.is_file()||!regular(&m)||m.len()>max as u64{return Err(format!("invalid/oversized prepared resource {}",rel.display()))}
    let mut bytes=Vec::with_capacity(m.len() as usize);f.take(max as u64+1).read_to_end(&mut bytes).map_err(|e|e.to_string())?;
    if bytes.len()>max||bytes.len()!=m.len() as usize{return Err("prepared file changed/too large".into())}Ok(bytes)
}
#[cfg(windows)]
fn hash(bytes:&[u8])->Result<String,String>{
    #[link(name="bcrypt")] extern "system"{fn BCryptHash(algorithm:*mut std::ffi::c_void,secret:*const u8,secret_len:u32,input:*const u8,input_len:u32,output:*mut u8,output_len:u32)->i32;}
    let mut digest=[0u8;32];let size=u32::try_from(bytes.len()).map_err(|_|"oversized prepared input")?;
    let result=unsafe{BCryptHash(0x41usize as *mut std::ffi::c_void,std::ptr::null(),0,bytes.as_ptr(),size,digest.as_mut_ptr(),32)};
    if result<0{return Err("OS SHA-256 verification failed".into())}Ok(digest.iter().map(|b|format!("{b:02x}")).collect())
}
#[cfg(not(windows))]fn hash(_:&[u8])->Result<String,String>{Err("This prepared input verifier currently supports Windows x64 only".into())}
fn hex(s:&str,n:usize)->bool{s.len()==n&&s.bytes().all(|c|c.is_ascii_digit()||(b'a'..=b'f').contains(&c))}
fn admitted_path(path:&str)->bool{
    if path.len()>256||!path.contains('/')||path.split('/').any(|p|{
        let stem=p.split('.').next().unwrap_or("").trim_end().to_ascii_uppercase();
        p.is_empty()||p.len()>128||p=="."||p==".."||p.ends_with('.')||p.ends_with(' ')||p.chars().any(|c|c.is_control()||matches!(c,'\\'|':'|'<'|'>'|'?'|'*'|'|'|'"'))||
        matches!(stem.as_str(),"CON"|"PRN"|"NUL"|"AUX"|"CONIN$"|"CONOUT$")||((stem.starts_with("COM")||stem.starts_with("LPT"))&&stem.len()==4&&stem.as_bytes()[3].is_ascii_digit())
    }) {return false}
    let s=path.to_ascii_lowercase();
    let allowed=s=="renderer/terminal-canvas.json"||["assets/","renderer/private-output/","renderer/jeb-data/","ship-walk/private-output/","ship-walk/jeb-data/","ship-walk/weather-data/","menu/private/","atmosphere-source/","terminal/private/","dungeon-port/private/","ladder-port/target/","scrap-port/","audit/private/"].iter().any(|p|s.starts_with(p));
    let kind=matches!(s.rsplit('.').next().unwrap_or(""),"json"|"jsonl"|"obj"|"png"|"ttf"|"bin"|"skin"|"u16le"|"rgba"|"native-bc");
    allowed&&kind&&!s.split('/').any(|p|matches!(p,"audio-port"|"user-media"|"music"|"voice"|"wav"|"ogg"|"plugins"|"managed"|"bepinex"|"steamfix"|"native-slots"|"user-settings"|"saves"|"save"|"mods"))&&!s.ends_with("/runtime-manifest.json")&&!s.ends_with("/prepared.json")
}
fn entries(root:&Path)->Result<std::collections::BTreeMap<String,(u64,String)>,String>{
    use serde_json::Value;
    let marker:Value=serde_json::from_slice(&read_raw(root,Path::new("prepared.json"),16384)?).map_err(|_|"invalid prepared cache marker")?;
    let manifest=read_raw(root,Path::new("runtime-manifest.json"),32*1024*1024)?;
    let profile=marker["source_profile"].as_str().ok_or("missing private source profile")?;
    if marker["schema"]!=1||marker["status"]!="verified-private-import"||profile!=PROFILE||marker["manifest_sha256"]!=hash(&manifest)?{return Err("prepared cache marker/manifest mismatch".into())}
    let v:Value=serde_json::from_slice(&manifest).map_err(|_|"invalid private runtime manifest")?;
    if v["schema"]!=1||v["source_profile"]!=profile{return Err("prepared runtime profile mismatch".into())}
    let rows=v["files"].as_array().ok_or("missing private runtime file table")?;
    if rows.is_empty()||rows.len()>100000||marker["file_count"].as_u64()!=Some(rows.len() as u64){return Err("invalid prepared runtime file count".into())}
    let mut path_map=std::collections::BTreeMap::new();let mut total=0u64;let mut folded=std::collections::BTreeSet::new();
    for r in rows{
        let path=r["path"].as_str().ok_or("invalid private manifest path")?;
        let bytes=r["bytes"].as_u64().ok_or("invalid private manifest size")?;
        let digest=r["sha256"].as_str().filter(|s|hex(s,64)).ok_or("invalid private manifest SHA-256")?;
        if !admitted_path(path)||bytes==0||bytes>512*1024*1024||!folded.insert(path.to_ascii_lowercase())||Path::new(path).components().any(|c|!matches!(c,Component::Normal(_))){return Err("invalid/duplicate private manifest path".into())}
        total=total.checked_add(bytes).ok_or("private manifest size overflow")?;
        if total>=4_000_000_000{return Err("private prepared cache exceeds supported byte budget".into())}
        path_map.insert(path.to_owned(),(bytes,digest.to_owned()));
    }
    if marker["payload_bytes"].as_u64()!=Some(total){return Err("prepared runtime byte count mismatch".into())}
    Ok(path_map)
}
pub fn validate_prepared(root:&Path)->Result<(),String>{
    let index=entries(root)?;
    for name in ["assets/ship-static-fixture/manifest.json","assets/ship-visible-interior-fixture/manifest.json","assets/ship-collision-fixture/manifest.json","assets/original-gameplay-serialized.json","renderer/private-output/source-camera-6903.json","renderer/terminal-canvas.json","ship-walk/private-output/source-interaction.json","menu/private/original-ui.json","menu/private/renderer-contract.json"]{
        let (size,digest)=index.get(name).ok_or_else(||format!("Prepared cache missing required local resource: {name}"))?;
        if *size>128*1024*1024{return Err(format!("oversized base runtime manifest {name}"))}
        let bytes=read_raw(root,Path::new(name),*size as usize)?;
        if bytes.len() as u64!=*size||hash(&bytes)?!=*digest{return Err(format!("Prepared resource integrity mismatch: {name}"))}
    }
    Ok(())
}
pub fn read_prepared(root:&Path,rel:&Path,max:usize)->Result<Vec<u8>,String>{
    let index=entries(root)?;let label=rel.to_str().ok_or("invalid local resource name")?;
    let (size,digest)=index.get(label).ok_or_else(||format!("Prepared manifest does not authorize {label}"))?;
    if *size>max as u64{return Err(format!("Prepared manifest declares oversized {label}"))}
    let bytes=read_raw(root,rel,max)?;
    if bytes.len() as u64!=*size||hash(&bytes)?!=*digest{return Err(format!("Prepared resource integrity mismatch: {label}"))}
    Ok(bytes)
}
