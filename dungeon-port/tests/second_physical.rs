use lre_original_dungeon::{
    entry::Factory,
    placement::{Entity, FactoryEcs, SourceTile, StartRoomSource},
    Experimentation,
};
use std::path::Path;
#[test]
fn isolated_original_start_room_links_both_actual_doorways_and_adds_ten_native_shapes() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../assets");
    let file = root.join("original-factory-dungen.json");
    let game = Experimentation::load(&file, &root.join("original-spawn-serialized.json")).unwrap();
    let factory = Factory::load(&file).unwrap();
    let plan = factory
        .first_main_path(&game.first_floor(42, true))
        .unwrap();
    let start = SourceTile::load(
        &root.join("factory-first-tile-fixture/manifest.json"),
        &root.join("ship-collision-fixture/manifest.json"),
    )
    .unwrap();
    let second =
        StartRoomSource::load(&root.join("factory-start-room-fixture/manifest.json")).unwrap();
    let mut scene = FactoryEcs::default();
    assert!(scene.admit_second(&second, &factory, &plan).is_err());
    let a = scene.admit_first(&start, &plan).unwrap();
    let mut wrong = plan.clone();
    wrong.slots[1].tile_sets.reverse();
    assert!(scene.admit_second(&second, &factory, &wrong).is_err());
    assert_eq!(scene.tiles.len(), 1);
    assert_eq!(scene.collider_components.len(), 3);
    assert_eq!(scene.tiles[&a].connected_doorway, None);
    let b = scene.admit_second(&second, &factory, &plan).unwrap();
    assert_eq!(a, Entity(1));
    assert_eq!(b, Entity(5));
    assert_eq!(scene.tiles[&b].main_path_depth, 1);
    assert_eq!(
        scene.tiles[&a].connected_doorway.as_deref(),
        Some(scene.tiles[&b].doorway_component.as_str())
    );
    assert_eq!(
        scene.tiles[&b].connected_doorway.as_deref(),
        Some(scene.tiles[&a].doorway_component.as_str())
    );
    assert_eq!(
        scene.tiles[&b].doorway_component,
        "sharedassets3.assets:36413"
    );
    assert_eq!(scene.tiles[&b].doorway_socket, "sharedassets3.assets:34463");
    let delta = scene.tiles[&b]
        .doorway_world_position
        .into_iter()
        .zip(scene.tiles[&a].doorway_world_position)
        .map(|(x, y)| (x - y).abs())
        .reduce(f64::max)
        .unwrap();
    assert!(delta < 2e-6);
    assert_eq!(scene.collider_components.len(), 13);
    let next = scene
        .collider_components
        .values()
        .filter(|x| x.owner == b)
        .collect::<Vec<_>>();
    assert_eq!(next.len(), 10);
    assert_eq!(next.iter().filter(|x| x.is_trigger).count(), 1);
    assert_eq!(next.iter().map(|x| x.triangle_count).sum::<usize>(), 100);
    let mut seen = 0;
    let mut triggers = 0;
    let native_mask = scene.player_layers().unwrap();
    let mut report = Vec::new();
    for &(entity, point, direction) in scene.probe_rays() {
        let c = &scene.collider_components[&entity];
        if c.owner != b {
            continue;
        }
        let hit = scene
            .raycast_with_triggers(point, direction, 0.2, u32::MAX, Some(entity), true)
            .unwrap()
            .unwrap();
        assert_eq!(hit.original_collider, c.source);
        assert!(
            (hit.distance_m - 0.1).abs() < 0.0003,
            "source witness {hit:?}"
        );
        let solid = scene
            .raycast(point, direction, 0.2, u32::MAX, Some(entity))
            .unwrap();
        assert_eq!(solid.is_none(), c.is_trigger);
        let player = scene
            .raycast(point, direction, 0.2, native_mask, Some(entity))
            .unwrap();
        assert_eq!(
            player.is_some(),
            !c.is_trigger && native_mask & (1 << c.layer) != 0
        );
        triggers += usize::from(c.is_trigger);
        seen += 1;
        report.push(hit);
    }
    assert_eq!(seen, 10);
    assert_eq!(triggers, 1);
    assert!(scene.admit_second(&second, &factory, &plan).is_err());
    assert_eq!(scene.tiles.len(), 2);
    assert_eq!(scene.collider_components.len(), 13);
    let tiles = scene.tiles.values().collect::<Vec<_>>();
    let payload = serde_json::json!({"scope":"isolated source factory geometry, no player or transitions","mapSeed":42,"tiles":tiles,"verifiedSecondTileProbes":report,"maxSocketErrorM":delta,"fixtures":[start.source_manifest(),second.source_manifest()]});
    if let Some(path) = std::env::var_os("LRE_SECOND_PHYSICAL_REPORT") {
        std::fs::write(path, serde_json::to_string_pretty(&payload).unwrap()).unwrap();
    }
    println!("Actual 2 tiles, 13 native collider owners, +100 triangles; matched 10 StartRoom probes (including one trigger opt-in). Slot 1 world {:?}, socket residual {:.9}m.",scene.tiles[&b].world_position,delta);
}
