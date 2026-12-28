use lre_original_dungeon::{
    entry::Factory,
    placement::{
        entrance::{resolve_exit_slot, EntranceScene, EntranceSource, Lifecycle},
        FactoryEcs, SourceTile, StartRoomSource,
    },
    Experimentation,
};
use serde_json::Value;
use std::{
    io::{BufRead, BufReader},
    path::Path,
};
#[test]
fn observed_mapgen_marker_spawns_exact_interaction_then_resolves_the_actual_id_zero_pair() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let root = dir.join("../assets");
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
    let artifact = dir.join("private/entrance-source.json");
    let assets = EntranceSource::load(&artifact).unwrap();
    let mut scene = FactoryEcs::default();
    let mut entrance = EntranceScene::new(&assets);
    assert!(entrance.target("level4:5053").is_none());
    assert!(entrance
        .apply(Lifecycle::SpawnSyncedProps, &assets, &scene)
        .is_err());
    scene.admit_first(&start, &plan).unwrap();
    assert!(entrance
        .apply(Lifecycle::SpawnSyncedProps, &assets, &scene)
        .is_err());
    scene.admit_second(&second, &factory, &plan).unwrap();
    assert!(entrance
        .apply(Lifecycle::BeforeSpawnSyncedProps, &assets, &scene)
        .unwrap()
        .is_none());
    assert!(entrance.target("level4:5053").is_none());
    let spawned = entrance
        .apply(Lifecycle::SpawnSyncedProps, &assets, &scene)
        .unwrap()
        .unwrap()
        .clone();
    assert_eq!(spawned.prefab, "sharedassets1.assets:5124");
    assert_eq!(spawned.spawner, "sharedassets3.assets:36045");
    assert_eq!(spawned.parent, "level4:2045");
    assert_eq!(spawned.endpoint.component, "sharedassets1.assets:18289");
    assert_eq!(spawned.endpoint.interaction, "sharedassets1.assets:18287");
    assert_eq!(spawned.endpoint.collider, "sharedassets1.assets:15601");
    assert!((spawned.endpoint.interact_hold_seconds - 0.8).abs() < 1e-6);
    let links = [
        entrance.target("level4:5053").unwrap(),
        entrance.target("sharedassets1.assets:18289").unwrap(),
    ];
    assert_eq!(links[0].component, spawned.endpoint.component);
    assert_eq!(links[1].component, "level4:5053");
    assert!(entrance.target("level4:5081").is_none());
    let original: Value = serde_json::from_slice(&std::fs::read(artifact).unwrap()).unwrap();
    let close = |got: [f64; 3], k: &str| {
        let want = original["isolated_seed_42_witness"][k].as_array().unwrap();
        for (x, y) in got.into_iter().zip(want) {
            assert!((x - y.as_f64().unwrap()).abs() < 8e-7, "{k}: {x} ≠ {y}");
        }
    };
    close(spawned.endpoint.root_position, "spawn_root_world");
    close(links[0].target_position, "indoor_target_world");
    let native_yaw = original["isolated_seed_42_witness"]["indoor_target_yaw_deg"]
        .as_f64()
        .unwrap();
    assert!((links[0].target_yaw_deg - native_yaw).abs() < 1e-7);
    assert!(links[1]
        .target_position
        .into_iter()
        .zip([-113.193998774647, 3.06110518511151, -17.6535034179688])
        .all(|(x, y)| (x - y).abs() < 1e-6));
    let bounds = spawned.world_interaction_box_min_max;
    let ct: [f32; 3] = std::array::from_fn(|i| ((bounds[0][i] + bounds[1][i]) / 2.) as f32);
    let o = [ct[0], bounds[1][1] as f32 + 0.1, ct[2]];
    let hit = entrance
        .probe_inside_box(o, [0., -1., 0.], 0.2)
        .unwrap()
        .unwrap();
    assert!((hit - 0.1).abs() < 0.00015);
    assert!(entrance
        .probe_inside_box([o[0] - 3., o[1], o[2]], [0., -1., 0.], 0.2)
        .unwrap()
        .is_none());
    let payload = serde_json::json!({"scope":"isolated source main entrance replay at SpawnSyncedProps; no live teleport or played route",
        "spawned":spawned,"outsideToInside":links[0],"insideToOutside":links[1],"fireExitCounterpart":null,"sourceBoxTestHitDistanceM":hit});
    if let Some(path) = std::env::var_os("LRE_ENTRANCE_REPORT") {
        std::fs::write(path, serde_json::to_string_pretty(&payload).unwrap()).unwrap();
    }
    assert!(entrance
        .apply(Lifecycle::SpawnSyncedProps, &assets, &scene)
        .is_err());
    println!("Actual main link level4:5053 ↔ sharedassets1.assets:18289, indoor target {:?}; original box {:.5} m, no pre-spawn target, no invented fire-exit pair.",spawned.endpoint.target_position,hit);
}
#[test]
fn original_find_exit_point_selected_managed_body() {
    let file = std::fs::File::open(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("private/oracle/entrance.jsonl"),
    )
    .expect("run verify-entrance.ps1 to prepare known source vectors");
    let mut n = 0;
    for line in BufReader::new(file).lines() {
        let v: Value = serde_json::from_str(&line.unwrap()).unwrap();
        let id = v["id"].as_i64().unwrap() as i32;
        let outside = v["outside"].as_bool().unwrap();
        let rows = v["ordered"]
            .as_array()
            .unwrap()
            .iter()
            .map(|r| (r[0].as_i64().unwrap() as i32, r[1].as_bool().unwrap()))
            .collect::<Vec<_>>();
        let cache = v["cache"].as_u64().map(|x| x as usize);
        let got = resolve_exit_slot(id, outside, &rows, cache);
        let want = v["found"].as_u64().map(|x| x as usize);
        assert_eq!(got, want, "source case {n}");
        assert_eq!(got.is_some(), v["success"].as_bool().unwrap());
        n += 1;
    }
    assert_eq!(n, 3003);
    println!("{n} exact original FindExitPoint results, including direction, wrong ids, duplicate order and cache retention.");
}
