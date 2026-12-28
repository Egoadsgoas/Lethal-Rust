use lre_original_spawn::*;
use std::collections::BTreeMap;
fn main() {
    let path = std::env::args_os()
        .nth(1)
        .expect("path to local endpoint table");
    let file = std::fs::read_to_string(path).unwrap();
    let mut lines = file.lines();
    let h: Vec<_> = lines.next().unwrap().split('\t').collect();
    let mut state = IndoorState {
        max_power: p(h[1]),
        max_diversity: p(h[2]),
        power: 0.0,
        power_without_deaths: 0.0,
        diversity: 0,
        first_spawn: true,
        cannot_spawn_more: false,
    };
    let mut registered = BTreeMap::new();
    let mut enemies = vec![];
    let mut curves = vec![];
    let mut slots = vec![];
    let mut ids = vec![];
    for line in lines {
        let v: Vec<_> = line.split('\t').collect();
        let id = *registered.entry(v[0]).or_insert_with(|| {
            let index = enemies.len();
            enemies.push(EnemyType {
                power_level: p(v[2]),
                diversity_power: p(v[3]),
                max_count: p(v[4]),
                count: p(v[5]),
                ever_spawned: v[6] == "1",
                disabled: v[7] == "1",
                use_count_falloff: v[8] == "1",
                favored_interior: p(v[9]),
            });
            curves.push((p(v[10]), if v[11] == "N/A" { None } else { Some(p(v[11])) }));
            ids.push(v[0]);
            index
        });
        slots.push(EnemySlot {
            enemy: id,
            rarity: p(v[1]),
        });
    }
    assert_eq!(h[0], "41 Experimentation");
    assert_eq!(slots.len(), p(h[3]));
    assert_eq!(
        (slots.len(), p::<usize>(h[4]), p::<usize>(h[5])),
        (10, 4, 3)
    );
    assert_eq!((state.max_power, state.max_diversity), (4.0, 100));
    // Fixture overrides: first reservation at the actual curve endpoint x=0 using a fixed example seed.
    // No claim that these are the first live defaults or that the original picks this for a real round.
    let settings = IndoorContext {
        hour_length: p(h[6]),
        current_hour: 0,
        total_time: p::<f32>(h[6]) * p::<f32>(h[7]),
        rush_index: -1,
        increased_index: -1,
        dungeon_type: -1,
        special: None,
        rng_initialized: true,
    };
    let mut rng = SeededRandom::new(67);
    let result = select_indoor(
        &mut state,
        &mut enemies,
        &slots,
        settings,
        &mut rng,
        |id, which, t| {
            if t != 0.0 {
                return Err(SelectionError::UnsupportedTime);
            }
            match which {
                Curve::Day => Ok(curves[id].0),
                Curve::Falloff => curves[id].1.ok_or(SelectionError::UnsupportedConversion),
            }
        },
    )
    .unwrap();
    assert_eq!(result.weights, vec![4, 4, 2, 0, 1, 2, 0, 2, 0, 0]);
    let ix = result.selected_slot.expect("positive roster weights");
    assert!(result.weights[ix] > 0);
    assert_eq!(state.power, enemies[slots[ix].enemy].power_level);
    assert_eq!(state.power_without_deaths, state.power);
    assert!(state.power <= state.max_power);
    assert_eq!(enemies[slots[ix].enemy].count, 1);
    println!("Actual serialized roster {}: indoor {}, outside {}, daytime {}, power cap {}, diversity cap {}",h[0],h[3],h[4],h[5],state.max_power,state.max_diversity);
    println!("Endpoint-only smoke: synthetic seed=67, slot={ix}, source={}, weights={:?}, reserved power={}",ids[slots[ix].enemy],result.weights,state.power);
}

fn p<T: std::str::FromStr>(s: &str) -> T
where
    T::Err: std::fmt::Debug,
{
    s.parse().unwrap()
}
