//! Exact known local source fingerprint. This is format compatibility, never a proof of ownership.
use crate::{paths::{self,R},sha};
use serde::Deserialize;
use std::{path::Path,collections::HashSet};
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Profile{schema:u32,id:String,files:Vec<Record>}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Record{relative:String,bytes:u64,sha256:String}
fn load()->R<Profile>{
 let p:Profile=serde_json::from_str(include_str!("v81-fingerprint.json")).map_err(|e|e.to_string())?;
 if p.schema!=1||p.id.is_empty()||p.files.len()!=257{return Err("compiled compatibility profile invalid".into())}
 let mut set=HashSet::new();for r in &p.files{paths::source_rel(&r.relative)?;if r.bytes==0||!sha::valid(&r.sha256)||!set.insert(r.relative.to_ascii_lowercase()){return Err("duplicate or invalid source signature".into())}}Ok(p)
}
pub fn id()->R<String>{Ok(load()?.id)}
pub fn verify(game:&Path)->R<u64>{
 let p=load()?;let data=paths::dir(&game.join("Lethal Company_Data"))?;
 // Check version-critical records first; do not hash every large asset for an unknown Steam version.
 let quick=["Managed/Assembly-CSharp.dll","globalgamemanagers.assets","level3","resources.assets"];
 let verify=|r:&Record|->R<()>{
  let path=paths::file(&data.join(paths::source_rel(&r.relative)?)).map_err(|_|format!("source file missing or unsafe: {}",r.relative))?;
  if std::fs::metadata(&path).map_err(|e|e.to_string())?.len()!=r.bytes||!sha::file(&path)?.eq_ignore_ascii_case(&r.sha256){
   return Err(format!("unsupported source version: {} does not match exact admitted v81 fingerprint; no import or game launch",r.relative))
  }Ok(())
 };
 for name in quick{verify(p.files.iter().find(|r|r.relative==name).ok_or("fingerprint lacks critical path")?)?}
 for r in p.files.iter().filter(|r|!quick.contains(&r.relative.as_str())){verify(r)?}
 Ok(p.files.len()as u64)
}
#[cfg(test)]mod tests{#[test]fn complete_metadata_only_fingerprint(){let p=super::load().unwrap();assert_eq!(p.files.len(),257);assert!(p.files.iter().all(|r|!r.relative.contains(":")&&!r.relative.contains("\\\\")));}}
