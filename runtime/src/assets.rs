use crate::quota::{Planet, Settings};
use serde::Deserialize;

#[derive(Clone, Debug)]
pub struct AssetInput {
    pub settings: Settings,
    pub levels: Vec<Level>,
    pub curve: Curve,
    pub serialized_departure: f32,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Level {
    pub id: i32,
    pub name: String,
    pub scene: String,
    pub timing: Planet,
}

#[derive(Clone, Debug)]
pub struct Curve(Vec<Key>);
#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Key {
    time: f32,
    value: f32,
    in_slope: f32,
    out_slope: f32,
    weighted_mode: i32,
}
impl Curve {
    /// The audited asset has unweighted finite tangents, sampled only over the original
    /// quota range [0,1]. This does not claim parity with native Unity's general evaluator.
    pub fn evaluate(&self, x: f32) -> f32 {
        let keys = self.0.as_slice();
        if x <= keys[0].time {
            return keys[0].value;
        }
        if x >= keys[keys.len() - 1].time {
            return keys[keys.len() - 1].value;
        }
        let end = keys.partition_point(|k| k.time < x);
        let (a, b) = (keys[end - 1], keys[end]);
        let dt = b.time - a.time;
        let t = (x - a.time) / dt;
        let t2 = t * t;
        let t3 = t2 * t;
        (2.0 * t3 - 3.0 * t2 + 1.0) * a.value
            + (t3 - 2.0 * t2 + t) * a.out_slope * dt
            + (-2.0 * t3 + 3.0 * t2) * b.value
            + (t3 - t2) * b.in_slope * dt
    }
    pub fn key_count(&self) -> usize {
        self.0.len()
    }
}

#[derive(Deserialize)]
struct Extraction {
    classes: Classes,
    unity_version: String,
}
#[derive(Deserialize)]
struct Fields<T> {
    fields: T,
}
#[derive(Deserialize)]
struct Classes {
    #[serde(rename = "TimeOfDay")]
    time: Vec<Fields<Time>>,
    #[serde(rename = "SelectableLevel")]
    levels: Vec<Fields<RawLevel>>,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Time {
    length_of_hours: f32,
    number_of_hours: i32,
    global_time_speed_multiplier: f32,
    ship_leave_automatically_time: f32,
    quota_variables: RawQuota,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawQuota {
    starting_quota: i32,
    starting_credits: i32,
    deadline_days_amount: i32,
    increase_steepness: f32,
    base_increase: f32,
    randomizer_multiplier: f32,
    #[serde(rename = "randomizerCurve")]
    curve: RawCurve,
}
#[derive(Deserialize)]
struct RawCurve {
    #[serde(rename = "m_Curve")]
    keys: Vec<Key>,
}
#[derive(Deserialize)]
#[serde(untagged)]
enum UnityBool {
    Bool(bool),
    Int(i32),
}
impl UnityBool {
    fn value(&self) -> Result<bool, String> {
        match *self {
            Self::Bool(b) => Ok(b),
            Self::Int(0) => Ok(false),
            Self::Int(1) => Ok(true),
            Self::Int(i) => Err(format!("invalid Unity boolean: {i}")),
        }
    }
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawLevel {
    #[serde(rename = "levelID")]
    id: i32,
    #[serde(rename = "PlanetName")]
    name: String,
    scene_name: String,
    planet_has_time: UnityBool,
    #[serde(rename = "OffsetFromGlobalTime")]
    offset: f32,
    #[serde(rename = "DaySpeedMultiplier")]
    speed: f32,
}

impl AssetInput {
    /// The JSON is produced from the owner's Unity files by the separate read-only extractor.
    /// No game data is embedded in the binary or copied to the repository.
    pub fn load(path: &std::path::Path) -> Result<Self, String> {
        let raw = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let source: Extraction = serde_json::from_slice(&raw).map_err(|e| e.to_string())?;
        if source.classes.time.len() != 1 {
            return Err(format!(
                "expected one TimeOfDay in Unity {}, got {}",
                source.unity_version,
                source.classes.time.len()
            ));
        }
        let Time {
            length_of_hours,
            number_of_hours,
            global_time_speed_multiplier,
            ship_leave_automatically_time,
            quota_variables: q,
        } = source.classes.time.into_iter().next().unwrap().fields;
        let settings = Settings {
            hour_length: length_of_hours,
            hours_per_day: number_of_hours,
            global_speed: global_time_speed_multiplier,
            starting_quota: q.starting_quota,
            starting_credits: q.starting_credits,
            initial_days: q.deadline_days_amount,
            steepness: q.increase_steepness,
            base_increase: q.base_increase,
            randomizer_multiplier: q.randomizer_multiplier,
        };
        let keys = q.curve.keys;
        if keys.len() < 2
            || keys.first().unwrap().time > 0.0
            || keys.last().unwrap().time < 1.0
            || keys.windows(2).any(|p| p[0].time >= p[1].time)
            || keys.iter().any(|k| {
                k.weighted_mode != 0
                    || [k.time, k.value, k.in_slope, k.out_slope]
                        .iter()
                        .any(|v| !v.is_finite())
            })
        {
            return Err("unsupported serialized randomizer curve (expected unweighted finite keys covering [0,1])".into());
        }
        let levels: Vec<Level> = source
            .classes
            .levels
            .into_iter()
            .map(|Fields { fields: f }| {
                if f.speed <= 0.0 || !f.speed.is_finite() || !f.offset.is_finite() {
                    return Err("invalid SelectableLevel timing".to_string());
                }
                Ok(Level {
                    id: f.id,
                    name: f.name,
                    scene: f.scene_name,
                    timing: Planet {
                        has_time: f.planet_has_time.value()?,
                        offset: f.offset,
                        speed: f.speed,
                    },
                })
            })
            .collect::<Result<_, String>>()?;
        if ![
            settings.hour_length,
            settings.global_speed,
            settings.steepness,
            settings.base_increase,
            settings.randomizer_multiplier,
            ship_leave_automatically_time,
        ]
        .iter()
        .all(|v| v.is_finite())
            || settings.hour_length <= 0.0
            || settings.hours_per_day <= 0
            || settings.steepness <= 0.0
            || settings.initial_days <= 0
            || levels.is_empty()
        {
            return Err("invalid serialized timing or quota parameters".into());
        }
        Ok(Self {
            settings,
            levels,
            curve: Curve(keys),
            serialized_departure: ship_leave_automatically_time,
        })
    }
}
