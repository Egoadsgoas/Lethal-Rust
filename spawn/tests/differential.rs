use lre_original_spawn::*;
use std::fs::File;
use std::io::{BufRead, BufReader};
fn i(s: &str) -> i32 {
    s.parse().unwrap()
}
fn f(s: &str) -> f32 {
    s.parse().unwrap()
}
fn n(s: &str) -> usize {
    s.parse().unwrap()
}
fn b(s: &str) -> bool {
    s == "1"
}
fn parts(s: &str) -> Vec<&str> {
    s.split(',').collect()
}
fn list(s: &str) -> Vec<i32> {
    if s.is_empty() {
        vec![]
    } else {
        s.split(',').map(i).collect()
    }
}
fn opt(ix: Option<usize>) -> i32 {
    ix.map(|v| v as i32).unwrap_or(-1)
}

#[test]
#[ignore = "requires locally generated pinned-reference fixtures"]
fn compare_pinned_csharp_reference() {
    let path = std::env::var("LRE_SPAWN_FIXTURES").unwrap();
    let mut counts = [0; 3];
    for line in BufReader::new(File::open(path).unwrap()).lines() {
        let line = line.unwrap();
        let col: Vec<_> = line.split('|').collect();
        match col[0] {
            "#" => assert_eq!(
                col[1],
                "774EFCF54CF475373938643AC32D5529755F12C86F3FA29735E2F7D00C2309F7"
            ),
            "rng" => {
                let mut r = SeededRandom::new(i(col[1]));
                for (j, value) in col[2].split(',').enumerate() {
                    if j % 3 == 2 {
                        assert_eq!(r.next_index(31173), n(value), "{line}:{j}");
                    } else {
                        assert_eq!(
                            r.next_double().to_bits() as i64,
                            value.parse::<i64>().unwrap(),
                            "{line}:{j}"
                        );
                    }
                }
                counts[0] += 1;
            }
            "weighted" => {
                let mut r = SeededRandom::new(i(col[1]));
                assert_eq!(
                    opt(weighted_index(&list(col[2]), &mut r, true).choice),
                    i(col[3]),
                    "{line}"
                );
                assert_eq!(
                    r.next_double().to_bits() as i64,
                    col[4].parse::<i64>().unwrap(),
                    "{line}"
                );
                counts[1] += 1;
            }
            "indoor" => {
                let v = parts(col[1]);
                let mut state = IndoorState {
                    max_power: f(v[0]),
                    max_diversity: i(v[1]),
                    power: f(v[2]),
                    power_without_deaths: f(v[3]),
                    diversity: i(v[4]),
                    first_spawn: b(v[5]),
                    cannot_spawn_more: b(v[6]),
                };
                let params = parts(col[2]);
                let ctx = IndoorContext {
                    hour_length: f(params[0]),
                    current_hour: i(params[1]),
                    total_time: f(params[2]),
                    rush_index: i(params[3]),
                    increased_index: i(params[4]),
                    dungeon_type: i(params[5]),
                    special: (i(params[6]) >= 0).then(|| SpecialRarity {
                        enemy: n(params[6]),
                        percentage: f(params[7]),
                    }),
                    rng_initialized: true,
                };
                let mut curves = vec![];
                let mut enemies: Vec<_> = col[3]
                    .split(';')
                    .map(|spec| {
                        let e = parts(spec);
                        curves.push((f(e[8]), f(e[9]), f(e[10])));
                        EnemyType {
                            power_level: f(e[0]),
                            diversity_power: i(e[1]),
                            max_count: i(e[2]),
                            count: i(e[3]),
                            ever_spawned: b(e[4]),
                            disabled: b(e[5]),
                            use_count_falloff: b(e[6]),
                            favored_interior: i(e[7]),
                        }
                    })
                    .collect();
                let slots: Vec<_> = if col[4].is_empty() {
                    vec![]
                } else {
                    col[4]
                        .split(';')
                        .map(|slot| {
                            let s = parts(slot);
                            EnemySlot {
                                enemy: n(s[0]),
                                rarity: i(s[1]),
                            }
                        })
                        .collect()
                };
                let mut random = SeededRandom::new(i(params[8]));
                let result = select_indoor(
                    &mut state,
                    &mut enemies,
                    &slots,
                    ctx,
                    &mut random,
                    |id, kind, value| {
                        let (a, b, c) = curves[id];
                        Ok(match kind {
                            Curve::Day => a + value * b,
                            Curve::Falloff => c * value + 0.125,
                        })
                    },
                )
                .unwrap();
                let pick = parts(col[5]);
                assert_eq!(
                    (opt(result.selected_slot), result.forced),
                    (i(pick[0]), b(pick[1])),
                    "{line}"
                );
                assert_eq!(result.weights, list(col[6]), "{line}");
                let after = parts(col[7]);
                assert_eq!(
                    (
                        state.power.to_bits(),
                        state.power_without_deaths.to_bits(),
                        state.diversity,
                        state.first_spawn,
                        state.cannot_spawn_more
                    ),
                    (
                        f(after[0]).to_bits(),
                        f(after[1]).to_bits(),
                        i(after[2]),
                        b(after[3]),
                        b(after[4])
                    ),
                    "{line}"
                );
                let af: Vec<_> = col[8]
                    .split(';')
                    .map(|s| {
                        let a = parts(s);
                        (i(a[0]), b(a[1]))
                    })
                    .collect();
                let actual: Vec<_> = enemies.iter().map(|e| (e.count, e.ever_spawned)).collect();
                assert_eq!(actual, af, "{line}");
                assert_eq!(
                    random.next_double().to_bits() as i64,
                    col[9].parse::<i64>().unwrap(),
                    "{line}"
                );
                counts[2] += 1;
            }
            other => panic!("unexpected case: {other}"),
        }
    }
    assert_eq!(counts, [2048, 4096, 4096]);
    println!("Verified {} cases: seeded System.Random {}, weighted index {}, indoor slot/power/rarity {}", counts.iter().sum::<i32>(), counts[0], counts[1], counts[2]);
}
