//! Optional source StartOfRound.overrideRandomSeed lifecycle. No fallback seed and no generated props.
//! A branch and final reference must BOTH match this request before a 3D floor may be considered.
use lre_original_dungeon::{Experimentation,entry::Factory,placement::{Entity,FactoryEcs}};
use std::{io::{BufRead,BufReader},path::Path,sync::Arc,collections::BTreeSet};
use serde_json::Value;
type R<T>=Result<T,String>;
#[derive(Clone,Debug,PartialEq,Eq)]
pub struct FloorIdentity {
    pub map_seed:i32, pub dungeon_seed:i32, pub original_rooms:usize,pub physical_shapes:usize, pub active_postgen_shapes:Option<usize>,
    pub original_door_links:usize, pub source_slots:Vec<(usize,String)>,
}
pub struct CertifiedFloor {pub identity:FloorIdentity,pub geometry:Arc<FactoryEcs>,pub(crate) lamp_registration:Option<crate::factory_lamp_live::Registration>}
// Worker-owned floor + authenticated stock prop specification. Neither may
// change a LiveShip until the matching render packet has also been validated.
pub struct PreparedFactoryFloor{
    pub(crate) floor:CertifiedFloor,
    pub(crate) apparatus:Option<Arc<crate::apparatus_live::Spec>>,
}
impl PreparedFactoryFloor{
    pub fn build(root:&Path,seed:i32)->R<Self>{
        let floor=CertifiedFloor::from_source_override(root,seed)?;
        let apparatus=crate::apparatus_live::Spec::load(root,&floor.geometry).map_err(|e|e.to_string())?;
        Ok(Self{floor,apparatus})
    }
    pub fn identity(&self)->&FloorIdentity{&self.floor.identity}
}
fn observed_line(path:&Path,seed:i32)->R<Value>{
    let file=std::fs::File::open(path).map_err(|e|format!("{}: {e}",path.display()))?;
    if file.metadata().map_err(|e|e.to_string())?.len()>180_000_000{return Err("source trace exceeds local bound".into())}
    let mut found=None;
    for line in BufReader::new(file).lines() {
        let line=line.map_err(|e|e.to_string())?;
        if line.len()>18_000_000{return Err("oversized source run".into())}
        let row:Value=serde_json::from_str(&line).map_err(|e|e.to_string())?;
        if row["mapSeed"].as_i64()==Some(seed as i64) && found.replace(row).is_some(){return Err("duplicate reference seed".into())}
    }
    found.ok_or_else(||format!("source map seed {seed} has no verified exact generation; no substitute"))
}
#[cfg(feature="factory-postgen")]
pub fn postgen_requested()->R<bool>{
    let prop=std::env::var_os("LRE_QA_POSTGEN_PROP_VISIBILITY");let doors=std::env::var_os("LRE_QA_DUNGEN_CLONE_MESHES");
    if prop.is_none() && doors.is_none(){return Ok(true)}
    let read=|v:Option<std::ffi::OsString>|match v.as_deref().and_then(|s|s.to_str()){Some("1")=>Ok(true),Some("0")=>Ok(false),_=>Err("invalid explicit diagnostic override".to_string())};
    let (a,b)=(read(prop)?,read(doors)?);if a!=b{return Err("refusing mismatched diagnostic visual/physical state".into())}Ok(a)
}
impl CertifiedFloor {
    pub fn from_source_override(root:&Path,seed:i32)->R<Self>{
        let a=root.join("assets");let d=root.join("dungeon-port/private/oracle");
        let branch=observed_line(&d.join("branch-pass.jsonl"),seed)?;
        let final_ref=observed_line(&d.join("final-pass.jsonl"),seed)?;
        let file=a.join("original-factory-dungen.json");
        let f=Factory::load(&file)?;
        let map=Experimentation::load(&file,&a.join("original-spawn-serialized.json"))?;
        let p=f.first_main_path(&map.first_floor(seed,true))?;
        let (end,layout)=f.checked_final_proxies(&p,&branch,&final_ref)?;
        let world=FactoryEcs::from_verified_final_floor(&a,&f,&p,&layout)?;
        let (plan,actual):(BTreeSet<_>,BTreeSet<_>)=(layout.iter().map(|(slot,id)|(slot,id.to_owned())).collect(),
            world.tiles.iter().map(|(entity,tile)|world.source_slot(*entity).map(|s|(s,tile.prefab.clone())).ok_or("missing surviving original room slot")).collect::<Result<_,_>>()?);
        if plan.is_empty() || actual!=plan || end.connections.len()!=world.doorway_links().len() ||
            world.probe_rays().len()!=world.collider_components.len() || !world.tiles.contains_key(&Entity(5)){
            return Err("unbound original mesh / floor / socket / native shape counts".into())
        }
        let authored_shape_count=world.collider_components.len();
        #[cfg(feature="factory-postgen")]
        let (world,active_postgen_shapes)=if seed==139 && postgen_requested()? {
            use lre_original_dungeon::placement::prop_visibility::FloorActivity;
            let read=|file:&str|->R<Value>{ let bytes=std::fs::read(a.join("private-factory-fixtures").join(file)).map_err(|e|e.to_string())?;
                if bytes.len()>32<<20{return Err("oversized postgen geometry".into())}serde_json::from_slice(&bytes).map_err(|e|e.to_string())};
            let src=read("seed139-active-prop-state.json")?;let added=read("seed139-postgen-collision.json")?;
            let m=FloorActivity::from_source_replay(&src,&world)?;let mut w=world;let r=w.apply_postgen_static(&src,&added,&m)?;
            let total=w.probe_rays().len();if total!=r.preserved+r.added.len()||total!=1948{return Err("postgen physical handoff mismatch".into())}
            (w,Some(total))
        }else{(world,None)};
        #[cfg(not(feature="factory-postgen"))] let active_postgen_shapes=None;
        let identity=FloorIdentity{map_seed:seed,dungeon_seed:p.dungeon_seed,original_rooms:actual.len(),
            physical_shapes:authored_shape_count,active_postgen_shapes,original_door_links:world.doorway_links().len(),source_slots:actual.into_iter().collect()};
        let lamp_registration=if seed==139 {
            lre_original_dungeon::placement::startroom_power::StartRoomLightingSource::load(&a.join("private-factory-fixtures/seed139-startroom-light-and-camera-layers.json")).ok()
                .map(|lamp|crate::factory_lamp_live::Registration{layout,lamp})
        } else {None};
        Ok(Self{identity,geometry:Arc::new(world),lamp_registration})
    }
}
#[cfg(test)]mod tests{
use super::*;
#[test]fn no_silent_seed_substitution(){
    let root=Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let v=CertifiedFloor::from_source_override(root,139).unwrap();
    assert_eq!((v.identity.map_seed,v.identity.original_rooms,v.identity.physical_shapes),(139,71,3745));
    assert!(CertifiedFloor::from_source_override(root,99129311).is_err());
}
}
