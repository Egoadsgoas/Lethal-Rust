//! Assemble every surviving room of a reference-matched layout from complete, private geometry fixtures.
//! Returns no partial scene on error. Source graph/geometry only: dynamic doors, props, NavMesh and AI are separate.
use super::*;
use crate::{entry::{Factory,second::continuation::branches::final_proxy::MatchedFinalProxies}};
pub fn manifest_for_room(assets:&Path,id:&str)->F<std::path::PathBuf>{
    let numeric=id.strip_prefix("sharedassets3.assets:").ok_or("unsupported room source")?;
    check(numeric.len()<=10 && !numeric.is_empty() && numeric.bytes().all(|c|c.is_ascii_digit()),"invalid source path ID")?;
    let dir=match numeric{
        "8270"=>assets.join("factory-first-tile-fixture"),"2840"=>assets.join("factory-start-room-fixture"),
        "11635"=>assets.join("factory-small-stair-tile-fixture"),n=>assets.join("private-factory-fixtures").join(n),
    };
    let p=dir.join("manifest.json").canonicalize().map_err(|e|format!("missing local source manifest {id}: {e}"))?;
    check(p.starts_with(assets.canonicalize().map_err(fail)?),"source fixture escapes asset root")?;Ok(p)
}
impl FactoryEcs{
    pub fn from_verified_final_floor(assets:&Path,f:&Factory,plan:&MainPathPlan,layout:&MatchedFinalProxies)->F<Self>{
        check(layout.matches_plan(plan),"the certified Factory layout belongs to a different mission plan")?;
        let (a,b)=(layout.room(0).ok_or("missing first")?.placement(),layout.room(1).ok_or("missing second")?.placement());
        let first=SourceTile::load(&manifest_for_room(assets,&a.prefab)?,&assets.join("ship-collision-fixture/manifest.json"))?;
        let start=StartRoomSource::load(&manifest_for_room(assets,&b.prefab)?)?;
        let mut world=Self::default();world.defer_query_build=true;world.admit_first(&first,plan)?;world.admit_second(&start,f,plan)?;
        let mut cache=BTreeMap::new();
        for (slot,source) in layout.iter().filter(|(i,_)|*i>=2){
            if !cache.contains_key(source){let p=manifest_for_room(assets,source)?;
                cache.insert(source.to_owned(),OriginalRoomFixture::load(&p,f).map_err(|e|format!("load slot {slot} {source}: {e}"))?);}
            world.admit_verified_room(&cache[source],layout,slot).map_err(|e|format!("mount slot {slot} {source}: {e}"))?;
        }
        let by_slot=world.tiles.keys().map(|&e|(world.source_slot(e).unwrap(),e)).collect::<BTreeMap<_,_>>();
        check(by_slot.len()==layout.iter().count(),"incomplete instantiated floor")?;
        let mut occupied=BTreeSet::new();
        for link in &world.links{
            check(occupied.insert((link.previous_entity,link.previous_door.clone())) && occupied.insert((link.next_entity,link.next_door.clone())),"tree reuses a physical doorway")?;
        }
        for (edge,socket) in &layout.overlaps{
            let (&a,&b)=(by_slot.get(&edge.a).ok_or("missing loop endpoint")?,by_slot.get(&edge.b).ok_or("missing loop endpoint")?);
            check(occupied.insert((a,edge.a_door.clone())) && occupied.insert((b,edge.b_door.clone())),"closure reuses a physical doorway")?;
            world.links.push(DoorLink{previous_entity:a,previous_door:edge.a_door.clone(),next_entity:b,next_door:edge.b_door.clone(),socket:socket.clone()});
        }
        // No physics queries before this commit point, and errors drop the private partial world.
        world.defer_query_build=false;world.update_after_geometry();world.mounted_map_seed=Some(layout.map_seed());
        Ok(world)
    }
}
