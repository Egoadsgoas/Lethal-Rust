//! Source-derived receiver effects and a separate, opt-in, native loopback terminal lobby.
//! State::apply accepts trusted typed deliveries only; the Rust lobby does not implement NGO wire compatibility.
pub mod lobby;
pub mod crew_motion;
pub mod crew_client;
pub mod lobby_transport;
pub mod lobby_directory;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{collections::BTreeMap, error::Error, path::Path};
type F<T> = Result<T, Box<dyn Error>>;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Level {
    pub asset: String,
    pub id: i32,
    pub scene: String,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Assets {
    pub terminal: String,
    pub start_of_round: String,
    pub level_order: Vec<Level>,
    pub serialized_group_credits: i32,
    pub serialized_dropship_count: i32,
    pub serialized_current_level: String,
    pub serialized_current_level_index: i32,
}
impl Assets {
    pub fn load(gameplay: &Path, spawns: &Path) -> F<Self> {
        let a: Value = serde_json::from_slice(&std::fs::read(gameplay)?)?;
        let b: Value = serde_json::from_slice(&std::fs::read(spawns)?)?;
        let t = one(&a["classes"]["Terminal"])?;
        let q = one(&b["classes"]["StartOfRound"])?;
        let levels = a["classes"]["SelectableLevel"]
            .as_array()
            .ok_or("missing SelectableLevel")?;
        let mut ids = BTreeMap::new();
        for l in levels {
            let id = txt(l, "id")?;
            let f = &l["fields"];
            let lvl = Level {
                asset: id.clone(),
                id: i(f, "levelID")?,
                scene: txt(f, "sceneName")?,
            };
            if ids.insert(id, lvl).is_some() {
                return Err("duplicate SelectableLevel identity".into());
            }
        }
        let sequence = q["fields"]["levels"]
            .as_array()
            .ok_or("missing original levels array")?;
        let mut level_order = Vec::new();
        for ptr in sequence {
            let key = reference(ptr)?;
            let l = ids.get(&key).ok_or("unresolved original route array")?;
            if level_order.iter().any(|x: &Level| x.asset == key) {
                return Err("repeated level in original route array".into());
            }
            level_order.push(l.clone());
        }
        let serialized_current_level = reference(&q["fields"]["currentLevel"])?;
        if !ids.contains_key(&serialized_current_level) {
            return Err("unresolved original currentLevel".into());
        }
        Ok(Self {
            terminal: txt(t, "id")?,
            start_of_round: txt(q, "id")?,
            level_order,
            serialized_group_credits: i(&t["fields"], "groupCredits")?,
            serialized_dropship_count: i(&t["fields"], "numberOfItemsInDropship")?,
            serialized_current_level,
            serialized_current_level_index: i(&q["fields"], "currentLevelID")?,
        })
    }
}
fn one(v: &Value) -> F<&Value> {
    let rows = v.as_array().ok_or("missing original object array")?;
    if let [x] = rows.as_slice() {
        Ok(x)
    } else {
        Err("ambiguous original object".into())
    }
}
fn txt(v: &Value, k: &str) -> F<String> {
    v[k].as_str()
        .map(str::to_owned)
        .ok_or_else(|| format!("missing text {k}").into())
}
fn i(v: &Value, k: &str) -> F<i32> {
    Ok(i32::try_from(
        v[k].as_i64()
            .ok_or_else(|| format!("missing integer {k}"))?,
    )?)
}
fn reference(v: &Value) -> F<String> {
    let id = txt(v, "ref")?;
    if !id
        .rsplit_once(':')
        .is_some_and(|(_, x)| v["path_id"].as_str() == Some(x))
    {
        return Err("unresolved original PPtr".into());
    }
    Ok(id)
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Terminal {
    pub synchronized: bool,
    pub initial_credits: i32,
    pub credits: i32,
    pub dropship_count: i32,
    pub warranty: bool,
    pub vehicle_in_dropship: bool,
    pub credit_cooldown: bool,
    pub scanned_enemy_ids: Vec<i32>,
    pub unlocked_story_logs: Vec<i32>,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct State {
    pub terminal: Terminal,
    pub level: String,
    pub level_index: i32,
    pub time_of_day_level: String,
    pub round_level: String,
    pub travelling: bool,
    pub travel_handle_exists: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum Delivery {
    InitialTerminal {
        credits: i32,
        dropship_count: i32,
        warranty: bool,
        scanned: Option<Vec<i32>>,
        logs: Option<Vec<i32>>,
    },
    Credits {
        credits: i32,
        dropship_count: i32,
    },
    PurchasedVehicle {
        credits: i32,
        warranty: bool,
    },
    ChangeLevel {
        level_index: i32,
        credits: i32,
    },
}
/// Local Unity lifecycle calls exposed at their boundary, not asserted as executed by Rust.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Effect {
    ResetSoundType,
    StopTravelCoroutine,
    StartTravelCoroutine,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reject {
    OutsideKnownLevelCatalogue,
}

impl State {
    /// Apply at the original receiving body after trusted dispatch. is_server distinguishes the host
    /// from a remote client receiving the same typed update; no permissions/payload parsing are done here.
    pub fn apply(
        &mut self,
        a: &Assets,
        is_server: bool,
        delivered: Delivery,
    ) -> Result<Vec<Effect>, Reject> {
        use Delivery::*;
        let t = &mut self.terminal;
        Ok(match delivered {
            InitialTerminal {
                credits,
                dropship_count,
                warranty,
                scanned,
                logs,
            } => {
                if !t.synchronized {
                    t.synchronized = true;
                    t.initial_credits = credits;
                    t.dropship_count = dropship_count;
                    t.credits = credits;
                    t.warranty = warranty;
                    if !is_server {
                        if let Some(scanned) = scanned {
                            t.scanned_enemy_ids.extend(scanned);
                        }
                        if let Some(logs) = logs {
                            t.unlocked_story_logs.extend(logs);
                        }
                    }
                }
                Vec::new()
            }
            Credits {
                credits,
                dropship_count,
            } => {
                if dropship_count != -1 {
                    t.dropship_count = dropship_count;
                }
                t.credit_cooldown = false;
                t.credits = credits;
                Vec::new()
            }
            PurchasedVehicle { credits, warranty } => {
                t.warranty = warranty;
                t.credit_cooldown = false;
                t.credits = credits;
                t.vehicle_in_dropship = true;
                Vec::new()
            }
            ChangeLevel {
                level_index,
                credits,
            } => {
                let l = usize::try_from(level_index)
                    .ok()
                    .and_then(|i| a.level_order.get(i))
                    .ok_or(Reject::OutsideKnownLevelCatalogue)?;
                t.credit_cooldown = false;
                self.level = l.asset.clone();
                self.level_index = level_index;
                self.time_of_day_level = l.asset.clone();
                self.round_level = l.asset.clone();
                let mut effects = vec![Effect::ResetSoundType];
                self.travelling = true;
                if self.travel_handle_exists {
                    effects.push(Effect::StopTravelCoroutine);
                }
                effects.push(Effect::StartTravelCoroutine);
                self.travel_handle_exists = true;
                if !is_server {
                    t.credits = credits;
                }
                effects
            }
        })
    }
}
