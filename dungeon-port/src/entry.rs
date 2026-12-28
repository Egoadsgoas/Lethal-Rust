//! Before actual placement: DunGen main-path slot planning and the genuine single-entry doorway candidate.
//! Does not place any tile, invoke the native dungeon, or assume successful collision checks.
use super::{check, int, num, ptr, read, string, vec, ExplicitLevelRandom, Plan, Value, F};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
#[path = "second.rs"]
pub mod second;
fn flag(v: &Value, key: &str) -> F<bool> {
    if let Some(x) = v[key].as_bool() {
        return Ok(x);
    }
    match int(v, key)? {
        0 => Ok(false),
        1 => Ok(true),
        _ => Err(format!("invalid original flag {key}")),
    }
}
fn ids(v: &Value, key: &str) -> F<Vec<String>> {
    vec(v, key)?
        .iter()
        .map(|r| ptr(r)?.ok_or("missing original child PPtr".into()))
        .collect()
}
fn index(values: &[Value]) -> F<BTreeMap<String, Value>> {
    let mut m = BTreeMap::new();
    for r in values {
        let id = string(r, "id")?;
        check(
            m.insert(id.into(), r.clone()).is_none(),
            "duplicate original identity",
        )?;
    }
    Ok(m)
}
#[derive(Clone, Debug)]
pub struct Factory {
    flows: BTreeMap<String, Value>,
    archetypes: BTreeMap<String, Value>,
    sets: BTreeMap<String, Value>,
    tiles: BTreeMap<String, Value>,
    native_collision_settings: Value,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Slot {
    pub slot: usize,
    pub normalized_depth: f32,
    pub active_line: usize,
    pub active_archetype: String,
    pub special_node: Option<String>,
    pub placed_archetype: Option<String>,
    pub tile_sets: Vec<String>,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EntryPair {
    pub tile_set: String,
    pub prefab: String,
    pub tile_component: String,
    pub doorway_component: String,
    pub socket: String,
    pub tile_weight: f32,
    pub doorway_weight: f32,
    pub consumed_draws: u32,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MainPathPlan {
    pub flow: String,
    pub dungeon_seed: i32,
    pub authored_length: i32,
    pub target_length: i32,
    pub slots: Vec<Slot>,
    pub entry_pair: EntryPair,
}
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TileWeights {
    pub tile_set: String,
    pub prefab: String,
    pub main_path_weight: f32,
    pub branch_path_weight: f32,
    /// Raw Unity curve retained, not interpolated by this scope for non-entry tiles.
    pub raw_depth_weight_curve: Value,
}
struct Draws {
    r: ExplicitLevelRandom,
    n: u32,
}
impl Draws {
    fn next(&mut self) -> f64 {
        self.n += 1;
        self.r.next_double()
    }
    fn range(&mut self, lower: i32, upper: i32) -> i32 {
        (self.next() * f64::from(upper - lower)) as i32 + lower
    }
}
impl Factory {
    #[cfg(feature = "first-placement")]
    pub(crate) fn original_tile_record(&self, id: &str) -> F<&Value> {
        self.tiles
            .get(id)
            .ok_or_else(|| "unknown original tile prefab".into())
    }
    pub fn load(factory: &Path) -> F<Self> {
        let f = read(factory)?;
        check(
            f["schema"] == 1 && f["warning_count"] == 0,
            "unverified original factory data",
        )?;
        let rt = vec(&f, "scene_runtime_dungeons")?
            .iter()
            .find(|x| x["id"] == "level4:4993")
            .ok_or("missing Experimentation RuntimeDungeon")?;
        let g = &rt["fields"]["Generator"];
        check(
            !flag(g, "UseMaximumPairingAttempts")?
                && !flag(g, "OverrideRepeatMode")?
                && !flag(g, "OverrideAllowTileRotation")?,
            "original entry pairing settings outside scope",
        )?;
        let mut prefabs = BTreeMap::new();
        for t in vec(&f, "factory_tiles")? {
            let id = string(t, "prefab")?.to_owned();
            check(
                prefabs.insert(id, t.clone()).is_none(),
                "duplicate original tile root",
            )?;
        }
        Ok(Self {
            flows: index(vec(&f, "factory_flows")?)?,
            archetypes: index(vec(&f, "factory_archetypes")?)?,
            sets: index(vec(&f, "factory_tile_sets")?)?,
            tiles: prefabs,
            native_collision_settings: g["CollisionSettings"].clone(),
        })
    }
    pub fn ordered_candidates(&self, slot: &Slot) -> F<Vec<TileWeights>> {
        let mut entries = Vec::new();
        for set in &slot.tile_sets {
            let doc = self
                .sets
                .get(set)
                .ok_or_else(|| format!("unresolved original tile set {set}"))?;
            for r in vec(&doc["fields"]["TileWeights"], "Weights")? {
                let id = ptr(&r["Value"])?.ok_or("unresolved prefab")?;
                check(
                    self.tiles.contains_key(&id),
                    "original prefab outside private extraction",
                )?;
                check(
                    ptr(&r["TileSet"])?.as_deref().is_none_or(|x| x == set),
                    "unresolved original weight owner",
                )?;
                entries.push(TileWeights {
                    tile_set: set.clone(),
                    prefab: id,
                    main_path_weight: num(r, "MainPathWeight")?,
                    branch_path_weight: num(r, "BranchPathWeight")?,
                    raw_depth_weight_curve: r["DepthWeightScale"].clone(),
                });
            }
        }
        Ok(entries)
    }
    pub fn first_main_path(&self, plan: &Plan) -> F<MainPathPlan> {
        check(
            !plan.should_randomize_seed
                && plan.extracted_flow_prefabs_available
                && !plan.restrict_to_bounds,
            "this phase supports only the extracted unrestricted Factory graphs",
        )?;
        let flow = &self
            .flows
            .get(&plan.flow_ref)
            .ok_or("selected original flow is not extracted")?["fields"];
        check(
            vec(flow, "TileInjectionRules")?.is_empty(),
            "authored tile injection needs a separate phase",
        )?;
        let length = &flow["Length"];
        let min = int(length, "Min")?;
        let max = int(length, "Max")?;
        check(
            min >= 2
                && min <= max
                && max <= 256
                && plan.length_multiplier.is_finite()
                && plan.length_multiplier > 0.,
            "unsupported original main path length",
        )?;
        let mut rng = Draws {
            r: ExplicitLevelRandom::new(plan.dungeon_seed),
            n: 0,
        };
        let auth_len = rng.range(min, max + 1);
        let target_length =
            ((auth_len as f32 * plan.length_multiplier).round_ties_even() as i32).max(2);
        check(
            target_length <= 512,
            "initial placement budget exceeds bounded replay",
        )?;
        let lines = vec(flow, "Lines")?;
        let mut nodes = vec(flow, "Nodes")?.iter().collect::<Vec<_>>();
        check(
            !nodes.is_empty() && !lines.is_empty(),
            "original graph has no route segments",
        )?;
        nodes.sort_by(|x, y| {
            x["Position"]
                .as_f64()
                .unwrap_or(f64::NAN)
                .total_cmp(&y["Position"].as_f64().unwrap_or(f64::NAN))
        });
        check(
            num(nodes[0], "Position")? == 0. && int(nodes[0], "NodeType")? == 1,
            "first original node is not Start",
        )?;
        let mut visited = BTreeSet::new();
        let mut used = BTreeSet::new();
        let mut prev_line = None;
        let mut current = String::new();
        let mut slots = Vec::new();
        for seq in 0..=(target_length as usize + nodes.len()) {
            let depth = (seq as f32 / (target_length - 1) as f32).clamp(0., 1.);
            let ix = if depth == 0. {
                0
            } else if depth == 1. {
                lines.len() - 1
            } else {
                let mut found = None;
                for (i, line) in lines.iter().enumerate() {
                    let start = num(line, "Position")?;
                    let length = num(line, "Length")?;
                    if depth >= start && depth < start + length {
                        found = Some(i);
                        break;
                    }
                }
                found.ok_or("original line-at-depth did not resolve")?
            };
            let line = &lines[ix];
            if Some(ix) != prev_line {
                let listed = ids(line, "DungeonArchetypes")?;
                let mut allowed = Vec::new();
                for a in &listed {
                    let fields = &self
                        .archetypes
                        .get(a)
                        .ok_or("original archetype unresolved")?["fields"];
                    if !flag(fields, "Unique")? || !used.contains(a) {
                        allowed.push(a);
                    }
                }
                if allowed.is_empty() {
                    allowed.extend(&listed);
                }
                check(
                    !allowed.is_empty(),
                    "original line has no populated choices",
                )?;
                current = allowed[rng.range(0, allowed.len() as i32) as usize].clone();
                prev_line = Some(ix);
            }
            let mut node_index = None;
            for (i, node) in nodes.iter().enumerate() {
                if depth >= num(node, "Position")? && !visited.contains(&i) {
                    node_index = Some(i);
                    break;
                }
            }
            let (special_node, placed_archetype, tile_sets, end) = if let Some(i) = node_index {
                visited.insert(i);
                let n = nodes[i];
                (
                    Some(string(n, "Label")?.to_owned()),
                    None,
                    ids(n, "TileSets")?,
                    i == nodes.len() - 1,
                )
            } else {
                used.insert(current.clone());
                (
                    None,
                    Some(current.clone()),
                    ids(&self.archetypes[&current]["fields"], "TileSets")?,
                    false,
                )
            };
            let slot = Slot {
                slot: seq,
                normalized_depth: depth,
                active_line: ix,
                active_archetype: current.clone(),
                special_node,
                placed_archetype,
                tile_sets,
            };
            let _ = self.ordered_candidates(&slot)?;
            slots.push(slot);
            if end {
                break;
            }
        }
        check(
            visited.len() == nodes.len(),
            "original placement slots were not completed",
        )?;
        let first = &slots[0];
        let candidate = self.ordered_candidates(first)?;
        let [c] = candidate.as_slice() else {
            return Err("only a single-entry original StartRooms table is verified".into());
        };
        let keys = vec(&c.raw_depth_weight_curve, "m_Curve")?;
        check(
            keys.len() == 2
                && num(&keys[0], "time")? == 0.
                && num(&keys[1], "time")? == 1.
                && keys.iter().all(|k| {
                    k["value"] == 1.
                        && k["inSlope"] == 0.
                        && k["outSlope"] == 0.
                        && k["weightedMode"] == 0
                }),
            "entry depth scaling is not the proven original constant curve",
        )?;
        check(c.main_path_weight > 0., "invalid start tile weight")?;
        // GameObjectChanceTable.GetRandom consumes a draw even with one row.
        // A rounded-up draw can leave the row in the table; repeat as the original weighted-order loop does.
        let mut selected = false;
        for _ in 0..64 {
            if ((rng.next() * f64::from(c.main_path_weight)) as f32) < c.main_path_weight {
                selected = true;
                break;
            }
        }
        check(
            selected,
            "entry weighted selection exceeded conservative oracle bound",
        )?;
        let authored_node = nodes[0];
        let n = &authored_node["StraighteningSettings"];
        let gg = &flow["GlobalStraighteningSettings"];
        let main = if flag(n, "OverrideCanStraightenMainPath")? {
            true
        } else {
            flag(gg, "CanStraightenMainPath")?
        };
        let chance = if flag(n, "OverrideStraightenChance")? {
            num(n, "StraightenChance")?
        } else {
            num(gg, "StraightenChance")?
        };
        if main {
            let _ = rng.next() < f64::from(chance);
        }
        // PreviousTile is null at the first no-attachment call, so any straightening direction is unset.
        let p = &self.tiles[&c.prefab];
        let entry_doors = vec(p, "doors")?;
        let [door] = entry_doors.as_slice() else {
            return Err("sole source ElevatorConnector doorway no longer resolves uniquely".into());
        };
        check(
            flag(&door["original"], "enabled")?
                && vec(door, "ancestry")?
                    .iter()
                    .all(|r| r["active_self"] == true),
            "source doorway does not belong to active entry traversal",
        )?;
        let tw = c.main_path_weight * rng.next() as f32;
        let dw = rng.next() as f32;
        let entry_pair = EntryPair {
            tile_set: c.tile_set.clone(),
            prefab: c.prefab.clone(),
            tile_component: string(&p["tile"], "id")?.into(),
            doorway_component: string(&door["original"], "id")?.into(),
            socket: ptr(&door["original"]["fields"]["socket"])?
                .ok_or("unresolved source doorway socket")?,
            tile_weight: tw,
            doorway_weight: dw,
            consumed_draws: rng.n,
        };
        Ok(MainPathPlan {
            flow: plan.flow_ref.clone(),
            dungeon_seed: plan.dungeon_seed,
            authored_length: auth_len,
            target_length,
            slots,
            entry_pair,
        })
    }
}
