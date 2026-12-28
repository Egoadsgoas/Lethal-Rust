use lre_original_dungeon::{entry::Factory, Experimentation};
use std::path::Path;
#[test]
fn original_second_slot_uses_authored_start_room_socket_and_predecessor_bounds() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../assets");
    let a = dir.join("original-factory-dungen.json");
    let original = Experimentation::load(&a, &dir.join("original-spawn-serialized.json")).unwrap();
    let factory = Factory::load(&a).unwrap();
    let plan = factory
        .first_main_path(&original.first_floor(42, true))
        .unwrap();
    let second = factory.propose_second(&plan).unwrap();
    assert_eq!(second.tile, "sharedassets3.assets:35392");
    assert_eq!(second.next_door, "sharedassets3.assets:36413");
    assert_eq!(second.previous_door, "sharedassets3.assets:35480");
    assert!(second.checks_other_dungeons);
    assert!(!second.predecessor_blocks);
    println!("{}", serde_json::to_string_pretty(&second).unwrap());
    let mut broken = plan;
    broken.entry_pair.doorway_component = "sharedassets3.assets:13492".into();
    assert!(factory.propose_second(&broken).is_err());
}

#[cfg(feature = "entry-oracle")]
#[test]
fn matches_original_second_slot_pair_and_predecessor_gate() {
    use serde_json::Value;
    use std::{
        collections::BTreeSet,
        io::{BufRead, BufReader},
    };
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let src = dir.join("../assets/original-factory-dungen.json");
    let original =
        Experimentation::load(&src, &dir.join("../assets/original-spawn-serialized.json")).unwrap();
    let factory = Factory::load(&src).unwrap();
    let vectors = std::fs::File::open(dir.join("private/oracle/second.jsonl"))
        .expect("run verify-second.ps1");
    fn vec(v: &Value) -> Vec<f64> {
        v.as_array()
            .unwrap()
            .iter()
            .map(|x| x.as_f64().unwrap())
            .collect()
    }
    let mut cases = 0;
    let mut ranks = BTreeSet::new();
    let mut worst: f64 = 0.;
    let close = |got: &Value, want: &Value, max: &mut f64| {
        let got = vec(got);
        let want = vec(want);
        assert_eq!(got.len(), want.len());
        for (a, b) in got.into_iter().zip(want) {
            *max = (*max).max((a - b).abs());
            assert!((a - b).abs() < 3e-5, "{a} ≠ {b}");
        }
    };
    for line in BufReader::new(vectors).lines() {
        let want: Value = serde_json::from_str(&line.unwrap()).unwrap();
        let seed = want["mapSeed"].as_i64().unwrap() as i32;
        let plan = factory
            .first_main_path(&original.first_floor(seed, true))
            .unwrap();
        let subject = factory.propose_second(&plan).unwrap();
        assert_eq!(subject.prefab, "sharedassets3.assets:2840");
        assert!(!subject.predecessor_blocks);
        assert!(subject.checks_other_dungeons);
        ranks.insert(subject.tile_weight as i32);
        let got = serde_json::to_value(subject).unwrap();
        for field in [
            "prefab",
            "tile",
            "tileSet",
            "previousDoor",
            "nextDoor",
            "socket",
            "weightedOrder",
            "consumedDraws",
            "predecessorBlocks",
        ] {
            assert_eq!(got[field], want[field], "{field} for game seed {seed}");
        }
        assert_eq!(
            got["tileWeight"].as_f64(),
            want["tileWeight"].as_f64(),
            "tileWeight for {seed}"
        );
        let val = |j: &Value| j["doorwayWeight"].as_f64().unwrap() as f32;
        assert_eq!(
            val(&got).to_bits(),
            val(&want).to_bits(),
            "doorway lottery draw for {seed}"
        );
        for field in [
            "positionLocalToRoot",
            "rotationLocalToRoot",
            "predecessorAxisOverlap",
        ] {
            close(&got[field], &want[field], &mut worst);
        }
        for f in ["previousProxyBounds", "proposedProxyBounds"] {
            for k in ["center", "extents"] {
                close(&got[f][k], &want[f][k], &mut worst);
            }
        }
        cases += 1;
    }
    assert_eq!(cases, 16_186);
    assert_eq!(ranks.len(), 19);
    println!("{cases} original vanilla second-slot proposals, 19 ranks, exact managed queue/RNG, max native-adapter transform delta {worst:.9} m; no full gameplay acceptance.");
}
