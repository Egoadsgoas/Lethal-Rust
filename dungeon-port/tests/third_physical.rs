use lre_original_dungeon::{
    entry::Factory,
    placement::{Entity, FactoryEcs, OriginalRoomFixture, SourceTile, StartRoomSource},
    Experimentation,
};
use std::path::Path;
#[test]
fn selects_and_mounts_real_third_tile_physics_without_synthesizing_the_fourth() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../assets");
    let file = root.join("original-factory-dungen.json");
    let exp = Experimentation::load(&file, &root.join("original-spawn-serialized.json")).unwrap();
    let f = Factory::load(&file).unwrap();
    let p = f.first_main_path(&exp.first_floor(42, true)).unwrap();
    let a = SourceTile::load(
        &root.join("factory-first-tile-fixture/manifest.json"),
        &root.join("ship-collision-fixture/manifest.json"),
    )
    .unwrap();
    let b = StartRoomSource::load(&root.join("factory-start-room-fixture/manifest.json")).unwrap();
    let c = OriginalRoomFixture::load(
        &root.join("factory-small-stair-tile-fixture/manifest.json"),
        &f,
    )
    .unwrap();
    let mut scene = FactoryEcs::default();
    assert!(scene.admit_next_room(&c, &f, &p).is_err());
    scene.admit_first(&a, &p).unwrap();
    scene.admit_second(&b, &f, &p).unwrap();
    let before = scene.doorway_links().to_vec();
    let id = scene.admit_next_room(&c, &f, &p).unwrap();
    assert_eq!(id, Entity(16));
    let s = scene.tiles[&id].clone();
    assert_eq!(s.main_path_depth, 2);
    assert_eq!(s.prefab, "sharedassets3.assets:11635");
    assert_eq!(s.native_tile, "sharedassets3.assets:36607");
    assert_eq!(s.doorway_component, "sharedassets3.assets:37242");
    assert_eq!(s.doorway_socket, "sharedassets3.assets:34467");
    assert_eq!(
        s.connected_doorway.as_deref(),
        Some("sharedassets3.assets:37415")
    );
    assert_eq!(scene.doorway_links().len(), 2);
    let links = scene.doorway_links();
    assert_eq!(links[0].previous_door, before[0].previous_door);
    assert_eq!(links[0].next_door, before[0].next_door);
    assert_eq!(links[1].previous_entity, Entity(5));
    assert_eq!(links[1].next_entity, id);
    assert_eq!(links[1].previous_door, "sharedassets3.assets:37415");
    assert_eq!(links[1].next_door, "sharedassets3.assets:37242");
    assert_eq!(links[1].socket, "sharedassets3.assets:34467");
    assert_eq!(scene.tiles.len(), 3);
    assert_eq!(scene.collider_components.len(), 44);
    assert!(scene.admit_next_room(&c, &f, &p).is_err()); // slot3 is originally different, not a second version of this fixture.
    let mut hits = Vec::new();
    let mut triangles = 0;
    let mut triggers = 0;
    let mask = scene.player_layers().unwrap();
    for &(entity, point, direction) in scene.probe_rays() {
        let src = &scene.collider_components[&entity];
        if src.owner != id {
            continue;
        }
        let hit = scene
            .raycast_with_triggers(point, direction, 0.2, u32::MAX, Some(entity), true)
            .unwrap()
            .unwrap();
        assert_eq!(src.source, hit.original_collider);
        assert!(
            (hit.distance_m - 0.1).abs() < 0.0004,
            "native collider witness {hit:?}"
        );
        let player = scene
            .raycast(point, direction, 0.2, mask, Some(entity))
            .unwrap();
        assert_eq!(
            player.is_some(),
            !src.is_trigger && mask & (1 << src.layer) != 0
        );
        triangles += src.triangle_count;
        triggers += usize::from(src.is_trigger);
        hits.push(hit);
    }
    assert_eq!(hits.len(), 31);
    assert_eq!(triangles, 2413);
    assert_eq!(triggers, 1);
    let report = serde_json::json!({"scope":"genuine initial 3 room physics, no live traversal, no entire dungeon", "mapSeed":42,
        "placement":s,"doorwayLinks":scene.doorway_links(),"nativeShapeCount":scene.collider_components.len(),
        "thirdShapeCount":hits.len(),"thirdMeshTriangleCount":triangles,"fixture":c.source_manifest(),"thirdColliderProbes":hits});
    if let Some(path) = std::env::var_os("LRE_THIRD_PHYSICAL_REPORT") {
        std::fs::write(path, serde_json::to_string_pretty(&report).unwrap()).unwrap();
    }
    println!("Actual SmallStairTile :11635 selected behind :37415↔:37242; world {:?}; 31 exact source physical shape probes / +2413 original triangles.",s.world_position);
}
