use lre_factory_scrap_handoff::{BoundGeometry,Catalog};
use lre_original_dungeon::{entry::Factory,placement::{FactoryEcs,OriginalRoomFixture,SourceTile,StartRoomSource},Experimentation};
use serde_json::Value;
use std::path::Path;
fn record(p:&Path)->Value{
    std::fs::read_to_string(p).unwrap().lines().map(|l|serde_json::from_str::<Value>(l).unwrap()).find(|s|s["mapSeed"]==139).unwrap()
}
#[test]
fn same_authored_scrap_marker_has_two_distinct_real_physical_owners(){
 let root=Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();let a=root.join("assets");let ffile=a.join("original-factory-dungen.json");
 let f=Factory::load(&ffile).unwrap();let exp=Experimentation::load(&ffile,&a.join("original-spawn-serialized.json")).unwrap();
 let p=f.first_main_path(&exp.first_floor(139,true)).unwrap();let oracle=root.join("dungeon-port/private/oracle");
 let (_,cert)=f.checked_final_proxies(&p,&record(&oracle.join("branch-pass.jsonl")),&record(&oracle.join("final-pass.jsonl"))).unwrap();
 let start=SourceTile::load(&a.join("factory-first-tile-fixture/manifest.json"),&a.join("ship-collision-fixture/manifest.json")).unwrap();
 let hall=StartRoomSource::load(&a.join("factory-start-room-fixture/manifest.json")).unwrap();
 let stair=OriginalRoomFixture::load(&a.join("factory-small-stair-tile-fixture/manifest.json"),&f).unwrap();
 let mut world=FactoryEcs::default();world.admit_first(&start,&p).unwrap();world.admit_second(&hall,&f,&p).unwrap();
 let main=world.admit_next_room(&stair,&f,&p).unwrap();let branch=world.admit_verified_branch(&stair,&cert,20).unwrap();
 let c=Catalog::load(&root.join("scrap-port/original-scrap-sources.json")).unwrap();
 let geometry=BoundGeometry::bind(&c,&world).unwrap();
 let component="sharedassets3.assets:35570";
 let x=geometry.resolve(main,component).unwrap();let y=geometry.resolve(branch,component).unwrap();
 assert_eq!(geometry.mounted_rooms(),4);assert_eq!(geometry.marker_count(),2);
 assert_eq!(x.component,y.component);assert_eq!(x.transform,y.transform);assert_ne!(x.owner,y.owner);assert_ne!(x.authored.id,y.authored.id);
 let separation=x.authored.world.iter().zip(y.authored.world).map(|(a,b)|(a-b).powi(2)).sum::<f32>().sqrt();
 assert!(separation>1.0);assert!(geometry.inspect_discovery(None).is_err());
 println!("Seed 139: four physical rooms, two distinct owners of {component}, at {:?} / {:?} ({separation:.3} m apart). Active discovery order, NavMesh and loot have NOT been inferred.",x.authored.world,y.authored.world);
}
