//! Bounded independent port of the game's *indoor* spawn selection. No Unity runtime.
use std::fmt;
pub mod crawler_combat;
pub mod crawler_brain;
pub mod crawler_actor;
pub mod vent_runtime;
pub mod prop_hierarchy;
pub mod perception;

pub trait SpawnRandom {
    fn next_double(&mut self) -> f64;
    fn next_index(&mut self, len: usize) -> usize;
    /// The caller can update independent streams after an unexpected float accumulation
    /// shortfall. In the source the in-flight random object survives that reinitialization.
    fn initialize_detached_streams(&mut self) {}
}

#[derive(Clone, Debug)]
pub struct SeededRandom {
    table: [i32; 56],
    i: usize,
    j: usize,
}
impl SeededRandom {
    /// Compatibility form of the explicitly seeded System.Random used for indoor selection.
    pub fn new(seed: i32) -> Self {
        let abs = if seed == i32::MIN {
            i32::MAX
        } else {
            seed.abs()
        };
        let mut a = [0; 56];
        let mut x = 161_803_398_i32 - abs;
        a[55] = x;
        let mut y = 1_i32;
        let mut slot = 0;
        for _ in 1..55 {
            slot = (slot + 21) % 55;
            a[slot] = y;
            y = x.wrapping_sub(y);
            if y < 0 {
                y = y.wrapping_add(i32::MAX);
            }
            x = a[slot];
        }
        for _ in 0..4 {
            for i in 1..56 {
                a[i] = a[i].wrapping_sub(a[1 + (i + 30) % 55]);
                if a[i] < 0 {
                    a[i] = a[i].wrapping_add(i32::MAX);
                }
            }
        }
        Self {
            table: a,
            i: 0,
            j: 21,
        }
    }
    fn sample(&mut self) -> i32 {
        self.i = if self.i == 55 { 1 } else { self.i + 1 };
        self.j = if self.j == 55 { 1 } else { self.j + 1 };
        let mut value = self.table[self.i].wrapping_sub(self.table[self.j]);
        if value == i32::MAX {
            value -= 1;
        }
        if value < 0 {
            value = value.wrapping_add(i32::MAX);
        }
        self.table[self.i] = value;
        value
    }
}
impl SpawnRandom for SeededRandom {
    fn next_double(&mut self) -> f64 {
        self.sample() as f64 * (1.0_f64 / i32::MAX as f64)
    }
    fn next_index(&mut self, len: usize) -> usize {
        (self.next_double() * len as f64) as usize
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum WeightPath {
    Empty,
    NonpositiveTotal,
    Selected,
    AccumulationFallback,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct WeightRoll {
    pub choice: Option<usize>,
    pub path: WeightPath,
}

/// RoundManager.GetRandomWeightedIndex(int[], System.Random); the List variant is
/// intentionally excluded because it consumes randomness on different branches.
pub fn weighted_index(
    weights: &[i32],
    random: &mut impl SpawnRandom,
    rng_initialized: bool,
) -> WeightRoll {
    let pick = |i, path| WeightRoll {
        choice: Some(i),
        path,
    };
    if weights.is_empty() {
        return WeightRoll {
            choice: None,
            path: WeightPath::Empty,
        };
    }
    let sum = weights
        .iter()
        .filter(|&&w| w >= 0)
        .fold(0_i32, |a, b| a.wrapping_add(*b));
    if sum <= 0 {
        return pick(
            random.next_index(weights.len()),
            WeightPath::NonpositiveTotal,
        );
    }
    let draw = random.next_double() as f32;
    let mut cumulative = 0.0_f32;
    for (i, &weight) in weights.iter().enumerate() {
        if weight <= 0 {
            continue;
        }
        cumulative += weight as f32 / sum as f32;
        if cumulative >= draw {
            return pick(i, WeightPath::Selected);
        }
    }
    if !rng_initialized {
        random.initialize_detached_streams();
    }
    pick(
        random.next_index(weights.len()),
        WeightPath::AccumulationFallback,
    )
}

#[derive(Clone, Debug, PartialEq)]
pub struct EnemySlot {
    /// Multiple roster entries can refer to the same serialized EnemyType asset.
    pub enemy: usize,
    pub rarity: i32,
}
#[derive(Clone, Debug, PartialEq)]
pub struct EnemyType {
    pub power_level: f32,
    pub diversity_power: i32,
    pub max_count: i32,
    pub count: i32,
    pub ever_spawned: bool,
    pub disabled: bool,
    pub use_count_falloff: bool,
    pub favored_interior: i32,
}
#[derive(Clone, Debug, PartialEq)]
pub struct IndoorState {
    pub max_power: f32,
    pub max_diversity: i32,
    pub power: f32,
    pub power_without_deaths: f32,
    pub diversity: i32,
    pub first_spawn: bool,
    pub cannot_spawn_more: bool,
}
impl IndoorState {
    pub fn blocked(&self, enemy: &EnemyType, measured_power: f32) -> bool {
        let diversity_permits = enemy.count > 0
            || enemy.diversity_power <= self.max_diversity.wrapping_sub(self.diversity);
        let power_exceeds = enemy.power_level > self.max_power - measured_power;
        !(diversity_permits && !enemy.disabled && !power_exceeds) || enemy.count >= enemy.max_count
    }
}

#[derive(Clone, Copy, Debug)]
pub struct IndoorContext {
    pub hour_length: f32,
    pub current_hour: i32,
    pub total_time: f32,
    pub rush_index: i32,
    pub increased_index: i32,
    pub dungeon_type: i32,
    pub special: Option<SpecialRarity>,
    pub rng_initialized: bool,
}
#[derive(Clone, Copy, Debug)]
pub struct SpecialRarity {
    pub enemy: usize,
    pub percentage: f32,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Curve {
    Day,
    Falloff,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct IndoorResult {
    pub selected_slot: Option<usize>,
    /// Original table after a special rarity override, or the unchanged weights for a forced choice.
    pub weights: Vec<i32>,
    pub forced: bool,
    pub weight_path: Option<WeightPath>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SelectionError {
    BrokenEnemyReference,
    UnsupportedConversion,
    InvalidRoll,
    UnsupportedTime,
}
impl fmt::Display for SelectionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{self:?}")
    }
}
impl std::error::Error for SelectionError {}
fn int(value: f32) -> Result<i32, SelectionError> {
    if !value.is_finite() || !(-2_147_483_648.0..2_147_483_648.0).contains(&value) {
        return Err(SelectionError::UnsupportedConversion);
    }
    Ok(value as i32)
}
fn minf(a: f32, b: f32) -> f32 {
    if a < b {
        a
    } else {
        b
    }
}

/// Pure bounded part of AssignRandomEnemyToVent: picks an ID and produces logical
/// reservation state. No vent animation, RPC, NavMesh or prefab activation happens here.
/// The original's serialized curves must be provided by the caller, never guessed.
pub fn select_indoor(
    state: &mut IndoorState,
    enemies: &mut [EnemyType],
    slots: &[EnemySlot],
    ctx: IndoorContext,
    random: &mut impl SpawnRandom,
    mut curve: impl FnMut(usize, Curve, f32) -> Result<f32, SelectionError>,
) -> Result<IndoorResult, SelectionError> {
    if slots.iter().any(|slot| slot.enemy >= enemies.len())
        || ctx.special.is_some_and(|s| s.enemy >= enemies.len())
    {
        return Err(SelectionError::BrokenEnemyReference);
    }
    let norm = (ctx.hour_length * ctx.current_hour as f32) / ctx.total_time;
    if !norm.is_finite() {
        return Err(SelectionError::UnsupportedTime);
    }
    // A caller may provide malformed data. On error do not partially commit logical state.
    let mut staging = enemies.to_vec();
    let mut measured_power = state.power;
    for slot in slots {
        let enemy = &mut staging[slot.enemy];
        if state.first_spawn {
            enemy.count = 0;
            enemy.ever_spawned = false;
        }
        if !state.blocked(enemy, state.power_without_deaths) {
            measured_power = state.power_without_deaths;
            break;
        }
    }
    let mut weights = Vec::with_capacity(slots.len());
    let mut raw = 0_i32;
    for (i, slot) in slots.iter().enumerate() {
        let enemy = &mut staging[slot.enemy];
        if state.first_spawn {
            enemy.count = 0;
            enemy.ever_spawned = false;
        }
        if state.blocked(enemy, measured_power) {
            weights.push(0);
            continue;
        }
        let index = i as i32;
        let mut w =
            if (ctx.rush_index != -1 && ctx.rush_index == index) || ctx.increased_index == index {
                100
            } else {
                let time = curve(slot.enemy, Curve::Day, norm)?;
                let chance = if enemy.use_count_falloff {
                    let x = (enemy.count as f32 / 10.0).clamp(0.0, 1.0);
                    time * curve(slot.enemy, Curve::Falloff, x)?
                } else {
                    time
                };
                int(slot.rarity as f32 * chance)?
            };
        if enemy.favored_interior != -1 && enemy.favored_interior == ctx.dungeon_type {
            w = int(minf(w as f32 * 1.5, w.wrapping_add(50) as f32))?;
        }
        // Literal original condition: with rush_index = -1 all nonnegative slots scale;
        // it does NOT scale non-rush slots when a rush is active.
        if ctx.rush_index == -1 && ctx.rush_index != index {
            w = int((w as f32 * 0.075).round_ties_even())?;
        }
        raw = raw.wrapping_add(w);
        weights.push(w);
    }
    if raw <= 0 {
        state.first_spawn = false;
        if measured_power >= state.max_power {
            state.cannot_spawn_more = true;
        }
        enemies.clone_from_slice(&staging);
        return Ok(IndoorResult {
            selected_slot: None,
            weights,
            forced: false,
            weight_path: None,
        });
    }
    let mut forced = None;
    if let Some(spec) = ctx.special {
        if spec.percentage >= 1.0 {
            if let Some(i) = slots.iter().position(|s| s.enemy == spec.enemy) {
                if weights[i] != 0 {
                    forced = Some(i);
                }
            }
        } else if spec.percentage > 0.0 {
            let mut last = None;
            let mut other_weights = 0.0_f32;
            for (i, s) in slots.iter().enumerate() {
                if s.enemy == spec.enemy {
                    last = Some(i);
                } else {
                    other_weights += weights[i] as f32;
                }
            }
            if let Some(i) = last.filter(|&i| weights[i] != 0) {
                weights[i] = int(spec.percentage * other_weights / (1.0 - spec.percentage))?;
            }
        }
    }
    let (index, path) = match forced {
        Some(i) => (i, None),
        None => {
            let rolled = weighted_index(&weights, random, ctx.rng_initialized);
            (
                rolled.choice.ok_or(SelectionError::InvalidRoll)?,
                Some(rolled.path),
            )
        }
    };
    let slot = slots.get(index).ok_or(SelectionError::InvalidRoll)?;
    let enemy = &mut staging[slot.enemy];
    state.power += enemy.power_level;
    state.power_without_deaths += enemy.power_level;
    if !enemy.ever_spawned {
        state.diversity = state.diversity.wrapping_add(enemy.diversity_power);
    }
    enemy.count = enemy.count.wrapping_add(1);
    enemy.ever_spawned = true;
    state.first_spawn = false;
    enemies.clone_from_slice(&staging);
    Ok(IndoorResult {
        selected_slot: Some(index),
        weights,
        forced: forced.is_some(),
        weight_path: path,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    struct Probe {
        draw: f64,
        index: usize,
        calls: Vec<char>,
    }
    impl SpawnRandom for Probe {
        fn next_double(&mut self) -> f64 {
            self.calls.push('d');
            self.draw
        }
        fn next_index(&mut self, n: usize) -> usize {
            self.calls.push('i');
            self.index % n
        }
        fn initialize_detached_streams(&mut self) {
            self.calls.push('r');
        }
    }
    #[test]
    fn weighted_branch_and_rng_order() {
        let mut r = Probe {
            draw: 0.0,
            index: 1,
            calls: vec![],
        };
        assert_eq!(weighted_index(&[], &mut r, false).path, WeightPath::Empty);
        assert!(r.calls.is_empty());
        assert_eq!(weighted_index(&[-2, 0, -4], &mut r, false).choice, Some(1));
        assert_eq!(r.calls, ['i']);
        assert_eq!(weighted_index(&[0, 2, 3], &mut r, true).choice, Some(1));
        assert_eq!(r.calls, ['i', 'd']);
        assert_eq!(
            weighted_index(&[i32::MAX, 1], &mut r, false).path,
            WeightPath::NonpositiveTotal
        );
        assert_eq!(r.calls, ['i', 'd', 'i']);
        r.draw = 1.0;
        assert_eq!(
            weighted_index(&[1; 4], &mut r, false).path,
            WeightPath::Selected
        );
        assert_eq!(
            weighted_index(&[1; 12], &mut r, false).path,
            WeightPath::AccumulationFallback
        );
        assert_eq!(&r.calls[r.calls.len() - 3..], ['d', 'r', 'i']);
    }

    #[test]
    fn power_cap_and_diversity_original_rules() {
        let state = IndoorState {
            max_power: 8.0,
            max_diversity: 10,
            power: 5.0,
            power_without_deaths: 6.0,
            diversity: 9,
            first_spawn: false,
            cannot_spawn_more: false,
        };
        let mut en = EnemyType {
            power_level: 3.0,
            diversity_power: 2,
            max_count: 2,
            count: 0,
            ever_spawned: false,
            disabled: false,
            use_count_falloff: true,
            favored_interior: -1,
        };
        assert!(state.blocked(&en, 5.0));
        en.count = 1;
        assert!(!state.blocked(&en, 5.0));
        assert!(state.blocked(&en, 6.0));
        en.count = 2;
        assert!(state.blocked(&en, 4.0));
        en.count = 1;
        en.disabled = true;
        assert!(state.blocked(&en, 4.0));
    }
}
