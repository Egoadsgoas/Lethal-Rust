use lre_original_dungeon::{
    entry::Factory,
    placement::{Entity, FactoryEcs, SourceTile},
    Experimentation,
};
use std::path::Path;
#[test]
fn admits_actual_source_first_tile_and_queries_all_three_native_owners() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../assets");
    let factory_file = root.join("original-factory-dungen.json");
    let original =
        Experimentation::load(&factory_file, &root.join("original-spawn-serialized.json")).unwrap();
    let factory = Factory::load(&factory_file).unwrap();
    let source = SourceTile::load(
        &root.join("factory-first-tile-fixture/manifest.json"),
        &root.join("ship-collision-fixture/manifest.json"),
    )
    .unwrap();
    let good = factory
        .first_main_path(&original.first_floor(42, true))
        .unwrap();
    let mut wrong = good.clone();
    wrong.entry_pair.doorway_component = "sharedassets3.assets:13492".into(); // deliberately the actual Transform, not the Doorway component.
    let mut world = FactoryEcs::default();
    assert!(world.admit_first(&source, &wrong).is_err());
    assert!(world.tiles.is_empty());
    assert!(world.collider_components.is_empty());
    let tile = world.admit_first(&source, &good).unwrap();
    assert_eq!(tile, Entity(1));
    assert_eq!(world.tiles.len(), 1);
    assert_eq!(world.collider_components.len(), 3);
    assert!(world.tiles[&tile]
        .world_position
        .into_iter()
        .zip([-24.35167121887207, -219.59142220020294, 69.90082550048828])
        .all(|(a, b)| (a - b).abs() < 3e-8));
    assert!(world.tiles[&tile]
        .doorway_world_position
        .into_iter()
        .zip([-17.22667121887207, -219.6106630563736, 65.77582550048828])
        .all(|(a, b)| (a - b).abs() < 3e-8));
    assert_eq!(world.tiles[&tile].connected_doorway, None);
    assert_eq!(world.tiles[&tile].local_rotation, [0., 0., 0., 1.]);
    assert_eq!(
        world
            .collider_components
            .values()
            .map(|x| x.triangle_count)
            .sum::<usize>(),
        14
    );
    let mask = world.player_layers().unwrap();
    assert_eq!(mask, 0xF3AB2B37);
    let mut seen = Vec::new();
    for &(member, point, direction) in world.probe_rays() {
        let c = &world.collider_components[&member];
        assert_eq!(c.owner, tile);
        let physical = world
            .raycast(point, direction, 0.2, u32::MAX, Some(member))
            .unwrap()
            .unwrap();
        assert_eq!(physical.original_collider, c.source);
        assert_eq!(physical.layer, c.layer);
        assert!(
            (physical.distance_m - 0.1).abs() < 0.0003,
            "exact source witness error {physical:?}"
        );
        let player = world
            .raycast(point, direction, 0.2, mask, Some(member))
            .unwrap();
        assert_eq!(
            player.is_some(),
            c.layer == 8,
            "original player collision layer distinction"
        );
        seen.push(physical.original_collider);
    }
    seen.sort();
    assert_eq!(
        seen,
        [
            "sharedassets3.assets:29401",
            "sharedassets3.assets:29589",
            "sharedassets3.assets:29683"
        ]
    );
    assert!(world.admit_first(&source, &good).is_err());
    assert_eq!(world.tiles.len(), 1);
    println!("Original :8270 at level4:1681, 1 tile entity + 3 collider entities, all 14 original triangles, 3/3 physical probes, player mask allows the two layer-8 sources only.");
}
