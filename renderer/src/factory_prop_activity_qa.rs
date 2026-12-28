//! Seed-bound post-generation filter used by ordinary Factory rendering.
//! Reuse the same verified DunGen replay table and ECS slot identity as physics.
use super::{R,Path,Value,read,must};
use lre_original_dungeon::{entry::Factory,Experimentation,placement::{FactoryEcs,prop_visibility::FloorActivity}};
fn oracle(p:&Path)->R<Value>{
 let text=std::fs::read_to_string(p).map_err(|e|e.to_string())?;
 let mut row=None;
 for line in text.lines(){let d:Value=serde_json::from_str(line).map_err(|e|e.to_string())?;if d["mapSeed"]==139{must(row.is_none(),"duplicate replay row")?;row=Some(d)}}
 row.ok_or("no seed139 replay row".into())
}
pub(super) fn load(root:&Path)->R<FloorActivity>{
 let dir=root.join("dungeon-port/private/oracle");
 let a=root.join("assets");let src=a.join("original-factory-dungen.json");let f=Factory::load(&src)?;
 let src_exp=Experimentation::load(&src,&a.join("original-spawn-serialized.json"))?;
 let plan=f.first_main_path(&src_exp.first_floor(139,true))?;
 let (_,layout)=f.checked_final_proxies(&plan,&oracle(&dir.join("branch-pass.jsonl"))?,&oracle(&dir.join("final-pass.jsonl"))?)?;
 let w=FactoryEcs::from_verified_final_floor(&a,&f,&plan,&layout)?;
 let controls=read(&a.join("private-factory-fixtures/seed139-active-prop-state.json"),2<<20)?;
 FloorActivity::from_source_replay(&controls,&w)
}