//! Original Experimentation's first indoor generation setup only. No simulated layout, native dungeon,
//! secret RNG, transport, or generated positions. Takes the *already assigned public gameplay map seed*.
pub mod entry;
#[cfg(feature = "first-placement")]
pub mod placement;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{collections::BTreeSet, path::Path};
type F<T> = Result<T, String>;
fn fail<X: std::fmt::Display>(e: X) -> String {
    e.to_string()
}
fn read(path: &Path) -> F<Value> {
    serde_json::from_slice(&std::fs::read(path).map_err(fail)?).map_err(fail)
}
fn string<'a>(x: &'a Value, k: &str) -> F<&'a str> {
    x[k].as_str()
        .ok_or_else(|| format!("missing text field {k}"))
}
fn vec<'a>(x: &'a Value, k: &str) -> F<&'a Vec<Value>> {
    x[k].as_array().ok_or_else(|| format!("missing array {k}"))
}
fn int(x: &Value, k: &str) -> F<i32> {
    x[k].as_i64()
        .and_then(|v| i32::try_from(v).ok())
        .ok_or_else(|| format!("missing integer {k}"))
}
fn num(x: &Value, k: &str) -> F<f32> {
    x[k].as_f64()
        .map(|x| x as f32)
        .filter(|x| x.is_finite())
        .ok_or_else(|| format!("missing finite {k}"))
}
fn check(ok: bool, what: &str) -> F<()> {
    if ok {
        Ok(())
    } else {
        Err(what.into())
    }
}
fn ptr(x: &Value) -> F<Option<String>> {
    if x.is_null() {
        return Ok(None);
    }
    let id = string(x, "ref")?;
    check(
        id.rsplit_once(':')
            .is_some_and(|(_, a)| x["path_id"].as_str() == Some(a)),
        "broken original PPtr",
    )?;
    Ok(Some(id.into()))
}

#[derive(Clone, Debug)]
struct Candidate {
    flow_index: i32,
    weight: i32,
    flow_ref: String,
    name: String,
    tile_size: f32,
    bounds: [f32; 3],
    culling: i32,
    ambience: Option<String>,
}
#[derive(Clone, Debug)]
pub struct Experimentation {
    level_ref: String,
    scene: String,
    round_manager: String,
    runtime_dungeon: String,
    original_prefab_flow: String,
    factory_size: f32,
    map_size: f32,
    default_ambience: Option<String>,
    candidates: Vec<Candidate>,
    extracted_flows: BTreeSet<String>,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Plan {
    pub map_seed: i32,
    pub weighted_row: usize,
    pub dungeon_type: i32,
    pub flow_ref: String,
    pub flow_name: String,
    pub length_multiplier: f32,
    pub dungeon_seed: i32,
    pub should_randomize_seed: bool,
    pub restrict_to_bounds: bool,
    /// The width/height/depth passed to the original Bounds constructor, not the half-extents.
    pub placement_bounds_size: Option<[f32; 3]>,
    pub adjacent_culling_depth: Option<i32>,
    pub ambience_ref: Option<String>,
    pub extracted_flow_prefabs_available: bool,
}
impl Experimentation {
    pub fn load(factory: &Path, spawns: &Path) -> F<Self> {
        let f = read(factory)?;
        let s = read(spawns)?;
        check(
            f["schema"] == 1 && s["schema"] == 1 && f["warning_count"] == 0,
            "unsupported or incomplete audited port input",
        )?;
        let level = &f["experiment_level"];
        let round = &f["round_manager"];
        check(
            round["array_match_count"] == 1,
            "ambiguous original flow array",
        )?;
        let id = string(level, "id")?;
        let selectable = vec(&s["classes"], "SelectableLevel")?
            .iter()
            .find(|r| r["id"] == id)
            .ok_or("unresolved Experimentation asset")?;
        let sf = &selectable["fields"];
        let scene = string(level, "scene")?;
        check(
            sf["sceneName"] == scene && sf["spawnEnemiesAndScrap"] == 1,
            "original playable Experimentation scene is not verified",
        )?;
        let authored = vec(sf, "dungeonFlowTypes")?;
        let copies = vec(level, "weighted_indoor_candidates")?;
        let flow_types = vec(round, "dungeonFlowTypes")?;
        check(
            !authored.is_empty() && authored.len() == copies.len() && flow_types.len() <= 16,
            "cannot align original weighted list",
        )?;
        let mut candidates = Vec::new();
        for (r, copy) in authored.iter().zip(copies) {
            check(
                *r == copy["source"],
                "weighted choice changed order or fields between original exports",
            )?;
            let ix = int(r, "id")?;
            let weight = int(r, "rarity")?;
            let a = usize::try_from(ix)
                .ok()
                .and_then(|i| flow_types.get(i))
                .ok_or("dangling original flow type index")?;
            check(
                int(a, "index")? == ix && *a == copy["typed_round_entry"],
                "mismatched RoundManager flow index",
            )?;
            let id = string(a, "flow_id")?;
            check(
                id.rsplit_once(':')
                    .is_some_and(|(_, x)| a["original_pptr"]["path_id"].as_str() == Some(x)),
                "flow asset fails original PPtr identity",
            )?;
            let bounds = &a["restrict_bounds"];
            let tile_size = num(a, "map_tile_size")?;
            check(
                tile_size > 0.0 && weight >= 0,
                "unexpected original weight or map tile size",
            )?;
            let bounds = [num(bounds, "x")?, num(bounds, "y")?, num(bounds, "z")?];
            check(
                bounds.into_iter().all(|v| v >= 0.),
                "negative original bound",
            )?;
            candidates.push(Candidate {
                flow_index: ix,
                weight,
                flow_ref: id.into(),
                name: string(a, "flow_name")?.into(),
                tile_size,
                bounds,
                culling: int(a, "culling_tile_depth")?,
                ambience: ptr(&r["overrideLevelAmbience"])?,
            });
        }
        let sum = candidates
            .iter()
            .try_fold(0i32, |a, b| a.checked_add(b.weight))
            .ok_or("invalid original weights")?;
        check(sum > 0, "empty original weighted list")?;
        let factory_size = num(level, "factory_size_multiplier")?;
        let map_size = num(round, "map_size_multiplier")?;
        check(
            factory_size == num(sf, "factorySizeMultiplier")? && factory_size > 0. && map_size > 0.,
            "mismatched map multipliers",
        )?;
        let runtime = vec(&f, "scene_runtime_dungeons")?
            .iter()
            .find(|x| x["id"].as_str().is_some_and(|r| r.starts_with("level4:")))
            .ok_or("no original Experimentation RuntimeDungeon")?;
        let default_prefab = ptr(&runtime["fields"]["Generator"]["DungeonFlow"])?
            .ok_or("missing source RuntimeDungeon authored flow")?;
        let extracted_flows: BTreeSet<String> = vec(&f, "factory_flows")?
            .iter()
            .map(|r| string(r, "id").map(str::to_owned))
            .collect::<F<_>>()?;
        check(
            extracted_flows.contains(&default_prefab),
            "authored factory graph was not extracted",
        )?;
        Ok(Self {
            level_ref: id.into(),
            scene: scene.into(),
            round_manager: string(round, "id")?.into(),
            runtime_dungeon: string(runtime, "id")?.into(),
            original_prefab_flow: default_prefab,
            factory_size,
            map_size,
            default_ambience: ptr(&sf["levelAmbienceClips"])?,
            candidates,
            extracted_flows,
        })
    }
    pub fn source_ids(&self) -> Value {
        serde_json::json!({"level":self.level_ref,"scene":self.scene,"roundManager":self.round_manager,"runtimeDungeon":self.runtime_dungeon,
 "prefabDefaultFlow":self.original_prefab_flow,"orderedWeights":self.candidates.iter().map(|x|(x.flow_index,x.weight)).collect::<Vec<_>>(),
 "factorySizeMultiplier":self.factory_size,"mapSizeMultiplier":self.map_size})
    }
    /// Subset verified at the first Divide/GenerateNewFloor call after InitializeRandomNumberGenerators.
    /// The game's Challenge setup uses separate AnomalyRandom. This routine makes no claim about later
    /// LevelRandom consumers, retries, or the native generator's internal seed → layout behavior.
    pub fn first_floor(&self, map_seed: i32, culler_present: bool) -> Plan {
        let mut gameplay = ExplicitLevelRandom::new(map_seed);
        let total = self.candidates.iter().map(|row| row.weight).sum::<i32>();
        let draw = gameplay.next_double() as f32;
        let mut cumul = 0.;
        let mut selected = None;
        for (i, c) in self.candidates.iter().enumerate() {
            if c.weight > 0 {
                cumul += c.weight as f32 / total as f32;
                if cumul >= draw {
                    selected = Some(i);
                    break;
                }
            }
        }
        // Original RoundManager's explicit weighted-choice fallback. Its reinitialization only happens
        // when the gameplay generator is not initialized; first_floor starts with the initialized stream.
        let ix = selected
            .unwrap_or_else(|| (gameplay.next_double() * self.candidates.len() as f64) as usize);
        let c = &self.candidates[ix];
        let dungeon_seed = gameplay.next_int();
        let restricted = c.bounds.iter().any(|&v| v != 0.);
        let length = (((self.factory_size / c.tile_size * self.map_size * 100.).round_ties_even()
            as f64)
            / 100.) as f32;
        Plan {
            map_seed,
            weighted_row: ix,
            dungeon_type: c.flow_index,
            flow_ref: c.flow_ref.clone(),
            flow_name: c.name.clone(),
            length_multiplier: length,
            dungeon_seed,
            should_randomize_seed: false,
            restrict_to_bounds: restricted,
            placement_bounds_size: restricted.then(|| c.bounds.map(|x| x * 2. * self.factory_size)),
            adjacent_culling_depth: culler_present.then_some(c.culling),
            ambience_ref: c.ambience.clone().or_else(|| self.default_ambience.clone()),
            extracted_flow_prefabs_available: self.extracted_flows.contains(&c.flow_ref),
        }
    }
}
// Only the explicitly seeded legacy Mono System.Random methods used by procedural gameplay.
struct ExplicitLevelRandom {
    slots: [i32; 56],
    inext: usize,
    inextp: usize,
}
impl ExplicitLevelRandom {
    fn new(seed: i32) -> Self {
        let mut slots = [0; 56];
        let mut mj = 161_803_398 - seed.checked_abs().unwrap_or(i32::MAX);
        slots[55] = mj;
        let mut mk = 1i32;
        let mut i = 0;
        for _ in 1..55 {
            i = (i + 21) % 55;
            slots[i] = mk;
            mk = mj.wrapping_sub(mk);
            if mk < 0 {
                mk = mk.wrapping_add(i32::MAX);
            }
            mj = slots[i];
        }
        for _ in 1..5 {
            for i in 1..56 {
                slots[i] = slots[i].wrapping_sub(slots[1 + (i + 30) % 55]);
                if slots[i] < 0 {
                    slots[i] = slots[i].wrapping_add(i32::MAX);
                }
            }
        }
        Self {
            slots,
            inext: 0,
            inextp: 21,
        }
    }
    fn next_int(&mut self) -> i32 {
        let advance = |i| if i == 55 { 1 } else { i + 1 };
        self.inext = advance(self.inext);
        self.inextp = advance(self.inextp);
        let mut v = self.slots[self.inext].wrapping_sub(self.slots[self.inextp]);
        if v == i32::MAX {
            v -= 1;
        }
        if v < 0 {
            v = v.wrapping_add(i32::MAX);
        }
        self.slots[self.inext] = v;
        v
    }
    fn next_double(&mut self) -> f64 {
        self.next_int() as f64 * 4.656_612_875_245_797e-10
    }
}
