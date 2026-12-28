use lre_factory_scrap_handoff::{BoundGeometry,Catalog,Discovery};
use lre_original_dungeon::{Experimentation,entry::Factory,placement::{Entity,FactoryEcs,SourceTile,StartRoomSource,OriginalRoomFixture}};
use serde_json::Value;
use std::path::{Path,PathBuf};
fn port()->PathBuf {Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap().to_owned()}
fn rawsrc()->Vec<u8>{std::fs::read(port().join("scrap-port/original-scrap-sources.json")).unwrap()}
#[test]
fn materializes_geometry_only_as_original_factory_ecs_rooms_are_admitted(){
    let root=port().join("assets");
    let file=root.join("original-factory-dungen.json");
    let cat=Catalog::decode(&rawsrc()).unwrap();
    let fixture:Value=serde_json::from_slice(&rawsrc()).unwrap();
    let f=Factory::load(&file).unwrap();
    let exp=Experimentation::load(&file,&root.join("original-spawn-serialized.json")).unwrap();
    // Regression seed FROM the extraction record; no player, coordinates injected into ECS, or game slot.
    let prefix=&fixture["experiment_prefix"];
    let seed=i32::try_from(prefix["map_seed_from_existing_isolated_prefix"].as_i64().unwrap()).unwrap();
    let p=f.first_main_path(&exp.first_floor(seed,true)).unwrap();
    let a=SourceTile::load(&root.join("factory-first-tile-fixture/manifest.json"),
        &root.join("ship-collision-fixture/manifest.json")).unwrap();
    let b=StartRoomSource::load(&root.join("factory-start-room-fixture/manifest.json")).unwrap();
    let c=OriginalRoomFixture::load(&root.join("factory-small-stair-tile-fixture/manifest.json"),&f).unwrap();
    let mut scene=FactoryEcs::default(); let id0=scene.admit_first(&a,&p).unwrap(); let id1=scene.admit_second(&b,&f,&p).unwrap();
    let tag="sharedassets3.assets:35570";
    {
        let partial=BoundGeometry::bind(&cat,&scene).unwrap();
        assert_eq!((partial.mounted_rooms(),partial.marker_count()),(2,0));
        assert!(partial.resolve(id0,tag).is_err());assert!(partial.resolve(id1,tag).is_err());
    }
    let id=scene.admit_next_room(&c,&f,&p).unwrap();
    let evidence=BoundGeometry::bind(&cat,&scene).unwrap();
    assert_eq!((evidence.mounted_rooms(),evidence.marker_count()),(3,1));
    let instance=evidence.resolve(id,tag).unwrap();
    assert_eq!((instance.prefab.as_str(),instance.game_object.as_str(),instance.transform.as_str()),
        ("sharedassets3.assets:11635","sharedassets3.assets:2811","sharedassets3.assets:15751"));
    let m=&instance.authored;assert_eq!(m.id,format!("room{}/{}",id.0,tag));
    assert_ne!(m.id,tag);assert_eq!(m.group.as_deref(),Some("sharedassets1.assets:17576"));
    assert!(m.active && m.enabled && !m.copy_position && !m.used && m.parent_world.is_none());
    assert_eq!(m.range,15.);
    let expected:&Value=&prefix["enabled_authored_markers_in_fixture_order"][0];
    assert_eq!(expected["id"],tag);
    let point=serde_json::from_value::<[f64;3]>(expected["world"].clone()).unwrap();
    let error=m.world.into_iter().zip(point).map(|(v,s)|(v as f64-s).abs()).fold(0.,f64::max);
    assert!(error<0.00002,"actual materialized world marker error: {error}");
    // Real capture is absent. Catalog enumeration or spatial provenance must NOT mint scrap.
    assert!(evidence.inspect_discovery(None).unwrap_err().contains("not observed"));
    assert!(evidence.resolve(id0,tag).is_err());
    // Contract checks only. These rows are constructed in memory, not a game capture.
    let row = |instance_id| Discovery {
        owner:id, component:tag, game_object:&instance.game_object,
        transform:&instance.transform, instance_id, world:m.world,
    };
    // Synthetic state-at-call controls, not a claim of a captured original interior.
    let state=lre_factory_scrap_handoff::captured_markers::AtCall{
        owner:id,component:tag,active_in_hierarchy:true,component_enabled:false,
        spawn_used:true,parent_world:instance.authored.parent_world};
    let bound=evidence.bind_observed_call(&[state],&[row(-5)]).unwrap();
    assert_eq!(bound.len(),1);
    assert_eq!(bound[0].id,instance.authored.id);
    assert!(bound[0].active&&bound[0].used&&!bound[0].enabled);
    assert!(evidence.bind_observed_call(&[],&[row(-5)]).is_err());
    assert!(evidence.bind_observed_call(&[state],&[]).is_err());
    assert!(evidence.bind_observed_call(&[state,state],&[row(-5)]).is_err());
    let inactive=lre_factory_scrap_handoff::captured_markers::AtCall{active_in_hierarchy:false,..state};
    assert!(evidence.bind_observed_call(&[inactive],&[row(-5)]).is_err());
    assert!(evidence.bind_observed_call(&[inactive],&[]).unwrap().is_empty());
    let foreign=lre_factory_scrap_handoff::captured_markers::AtCall{owner:Entity(u32::MAX),..state};
    assert!(evidence.bind_observed_call(&[foreign],&[row(-5)]).is_err());
    let bad_parent=lre_factory_scrap_handoff::captured_markers::AtCall{parent_world:Some([f32::NAN;3]),..state};
    assert!(evidence.bind_observed_call(&[bad_parent],&[row(-5)]).is_err());
    assert_eq!(evidence.inspect_discovery(Some(&[])).unwrap(), 0);
    assert!(evidence.check_mounted_coverage(&[]).is_err());
    assert_eq!(evidence.check_mounted_coverage(&[row(-5)]).unwrap(), 1);
    // Control the flags ONLY in a negative/regression fixture; same witnessed room, source component and pose.
    for (active,enabled,in_discovery) in [(true,false,true),(false,true,false),(false,false,false)]{
        let mut flags=fixture.clone();
        let tile=flags["factory_tiles"].as_array_mut().unwrap().iter_mut().find(|t|t["prefab"]=="sharedassets3.assets:11635").unwrap();
        let original=tile["markers"].as_array_mut().unwrap().iter_mut().find(|r|r["id"]==tag).unwrap();
        original["active"]=active.into();original["enabled"]=enabled.into();
        let control=Catalog::decode(&serde_json::to_vec(&flags).unwrap()).unwrap();
        let observed=BoundGeometry::bind(&control,&scene).unwrap();
        assert_eq!(observed.check_mounted_coverage(&[row(-5)]).is_ok(),in_discovery);
        assert_eq!(observed.check_mounted_coverage(&[]).is_ok(),!in_discovery);
    }
    assert!(evidence.check_mounted_coverage(&[row(0)]).is_err());
    assert!(evidence.check_mounted_coverage(&[row(1),row(2)]).is_err());
    assert!(evidence.check_mounted_coverage(&[row(2),row(1)]).is_err());
    let mut changed = row(10);
    changed.world[0] += 0.001;
    assert!(evidence.check_mounted_coverage(&[changed]).is_err());
    // Negative contract cases only: deliberately wrong owner and pose cannot be admitted as observations.
    let bad_owner=Discovery{owner:Entity(u32::MAX),component:tag,game_object:&instance.game_object,
        transform:&instance.transform,instance_id:1,world:m.world};
    assert!(evidence.inspect_discovery(Some(&[bad_owner])).is_err());
    let bad_pose=Discovery{owner:id,component:tag,game_object:&instance.game_object,
        transform:&instance.transform,instance_id:1,world:[f32::NAN;3]};
    assert!(evidence.inspect_discovery(Some(&[bad_pose])).is_err());
    println!("Mounted room {:?}, component {}, world {:?}, max axis error {error:.9}m. No runtime enumeration, indoor NavMesh, loot or pickup asserted.",id,tag,m.world);
}
#[test]
fn catalog_rejects_foreign_root_duplicate_and_unpaired_parent_position(){
    let src:Value=serde_json::from_slice(&rawsrc()).unwrap();
    for fault in 0..3 {
        let mut v=src.clone();
        let tile=v["factory_tiles"].as_array_mut().unwrap().iter_mut().find(|t|t["prefab"]=="sharedassets3.assets:11635").unwrap();
        match fault{
            0=>tile["markers"][0]["root"]="sharedassets3.assets:8270".into(),
            1=>{let dup=tile["markers"][0].clone();tile["markers"].as_array_mut().unwrap().push(dup);tile["marker_count"]=2.into()},
            _=>tile["markers"][0]["parent_tile_relative_pos"]=serde_json::json!([0,0,0]),
        }
        assert!(Catalog::decode(&serde_json::to_vec(&v).unwrap()).is_err());
    }
}
