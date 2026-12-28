use crate::{Rotation, Vec3};
use serde::Deserialize;
use std::{
    collections::BTreeMap,
    io::{BufReader, Read},
    path::Path,
};

const GAMEPLAY_MASK: i64 = 1107298561;
const IDS: [(&str, &str, [&str; 4]); 7] = [
    (
        "level3:6887",
        "level3:4253",
        ["level3:2492", "level3:2680", "level3:2583", "level3:2500"],
    ),
    (
        "level3:6896",
        "level3:4329",
        ["level3:2937", "level3:2933", "level3:2934", "level3:2935"],
    ),
    (
        "level3:6897",
        "level3:4341",
        ["level3:3007", "level3:3005", "level3:3009", "level3:3008"],
    ),
    (
        "level4:4962",
        "level4:4778",
        ["level4:2341", "level4:2343", "level4:2339", "level4:2340"],
    ),
    (
        "level4:4963",
        "level4:4779",
        ["level4:2346", "level4:2348", "level4:2344", "level4:2345"],
    ),
    (
        "level4:4967",
        "level4:4795",
        ["level4:2634", "level4:2648", "level4:2639", "level4:2636"],
    ),
    (
        "level4:4969",
        "level4:4797",
        ["level4:2645", "level4:2637", "level4:2646", "level4:2643"],
    ),
];
const KEYS: [&str; 4] = [
    "topOfLadderPosition",
    "bottomOfLadderPosition",
    "ladderHorizontalPosition",
    "ladderPlayerPositionNode",
];
const ACTORS: [&str; 4] = ["level3:6900", "level3:6901", "level3:6902", "level3:6903"];
#[derive(Clone, Debug)]
pub struct Anchor {
    pub id: String,
    pub position: Vec3,
    pub rotation: Rotation,
}
#[derive(Clone, Debug)]
pub struct Ladder {
    pub source_id: String,
    pub collider_id: String,
    pub source_role: String,
    pub top: Anchor,
    pub bottom: Anchor,
    pub horizontal: Anchor,
    pub player_node: Anchor,
    pub timing: Timing,
    pub restrictions: Restrictions,
}
#[derive(Clone, Copy, Debug)]
pub struct Timing {
    pub snap_seconds: f32,
    pub cooldown_seconds: f32,
    /// Serialized data before Unity OnEnable replaces it.
    pub serialized_cooldown: f32,
}
#[derive(Clone, Copy, Debug)]
pub struct Restrictions {
    pub interactable: bool,
    pub one_handed: bool,
    pub two_handed: bool,
    pub special_character_animation: bool,
    pub allow_use_during_animation: bool,
}
pub struct Catalogue {
    ladders: BTreeMap<String, Ladder>,
    speed: BTreeMap<String, f32>,
}
#[derive(Deserialize)]
struct Header {
    schema: u32,
    player_ladders: Vec<RawLadder>,
    managed_ladder_behavior_evidence: Evidence,
}
#[derive(Deserialize)]
struct Evidence {
    camera_to_snap_linecast_mask_nonserialized_default: i64,
    query_ignores_triggers: bool,
    climb_speed_serialization: Vec<Actor>,
    exit_snap_duration_multiplier: f32,
}
#[derive(Deserialize)]
struct Actor {
    source_id: String,
    #[serde(rename = "climbSpeed")]
    speed: f32,
}
#[derive(Deserialize)]
struct RawLadder {
    source_id: String,
    source_role: String,
    script: Script,
    layer: u8,
    enabled: bool,
    original_fields: serde_json::Value,
    interaction_collider: RawCollider,
    anchors: BTreeMap<String, RawAnchor>,
    inverted_entry_y_bounds: bool,
}
#[derive(Deserialize)]
struct Script {
    assembly: String,
    class: String,
}
#[derive(Deserialize)]
struct RawCollider {
    source_id: String,
    #[serde(rename = "type")]
    kind: String,
    layer: u8,
    fields: RawColliderFields,
}
#[derive(Deserialize)]
struct RawColliderFields {
    #[serde(rename = "m_Enabled")]
    enabled: bool,
    #[serde(rename = "m_IsTrigger")]
    trigger: bool,
}
#[derive(Deserialize)]
struct RawAnchor {
    transform_id: String,
    position_unity: Vec3,
    #[serde(rename = "worldMatrixUnityRowMajor")]
    world: [[f64; 4]; 4],
    ancestry: Vec<Trs>,
    initial_active_in_hierarchy: bool,
}
#[derive(Deserialize)]
struct Trs {
    id: String,
    #[serde(rename = "localRotation")]
    rotation: Quat,
}
#[derive(Deserialize)]
struct Quat {
    x: f32,
    y: f32,
    z: f32,
    w: f32,
}
impl Catalogue {
    pub fn load(path: impl AsRef<Path>) -> Result<Self, String> {
        let path = path.as_ref();
        let file = std::fs::File::open(path)
            .map_err(|e| format!("traversal data {}: {e}", path.display()))?;
        let meta = file.metadata().map_err(|e| e.to_string())?;
        if !meta.is_file() || meta.len() == 0 || meta.len() > 5 * 1024 * 1024 {
            return Err("not a bounded original traversal fixture".into());
        }
        let h: Header = serde_json::from_reader(BufReader::new(file.take(5 * 1024 * 1024 + 1)))
            .map_err(|e| e.to_string())?;
        if h.schema != 1
            || h.player_ladders.len() != 7
            || h.managed_ladder_behavior_evidence
                .camera_to_snap_linecast_mask_nonserialized_default
                != GAMEPLAY_MASK
            || !h.managed_ladder_behavior_evidence.query_ignores_triggers
            || h.managed_ladder_behavior_evidence
                .exit_snap_duration_multiplier
                != 0.5
        {
            return Err("unrecognized original ladder evidence".into());
        }
        let mut speed = BTreeMap::new();
        for a in h.managed_ladder_behavior_evidence.climb_speed_serialization {
            if !ACTORS.contains(&a.source_id.as_str())
                || a.speed != 3.0
                || speed.insert(a.source_id, a.speed).is_some()
            {
                return Err("original serialized player speed mismatch".into());
            }
        }
        if speed.len() != ACTORS.len() {
            return Err("missing original actor speed profiles".into());
        }
        let mut ladders = BTreeMap::new();
        for raw in h.player_ladders {
            let ident = IDS
                .iter()
                .find(|row| row.0 == raw.source_id)
                .ok_or("unsupported ladder source")?;
            if !raw.enabled
                || raw.layer != 9
                || raw.script.assembly != "Assembly-CSharp"
                || raw.script.class != "InteractTrigger"
                || raw.interaction_collider.source_id != ident.1
                || raw.interaction_collider.kind != "BoxCollider"
                || raw.interaction_collider.layer != 9
                || !raw.interaction_collider.fields.enabled
                || raw.interaction_collider.fields.trigger
            {
                return Err(format!(
                    "invalid original ladder identity: {}",
                    raw.source_id
                ));
            }
            let f = &raw.original_fields;
            let flag = |name: &str| -> Result<bool, String> {
                match f[name].as_u64() {
                    Some(0) => Ok(false),
                    Some(1) => Ok(true),
                    _ => Err(format!("unsupported original flag {name}")),
                }
            };
            let number = |name: &str| -> Result<f32, String> {
                f[name]
                    .as_f64()
                    .filter(|v| v.is_finite())
                    .map(|x| x as f32)
                    .ok_or_else(|| format!("missing original float {name}"))
            };
            let snap = number("animationWaitTime")?;
            let cooldown = number("cooldownTime")?;
            let initial = number("currentCooldownValue")?;
            if !flag("isLadder")?
                || !flag("interactCooldown")?
                || flag("holdInteraction")?
                || flag("usingLadder")?
                || flag("hidePlayerItem")?
                || flag("useRaycastToGetTopPosition")?
                || flag("stopAnimationManually")?
                || flag("triggerOnce")?
                || flag("RandomChanceTrigger")?
                || flag("touchTrigger")?
                || flag("isPlayingSpecialAnimation")?
                || snap != 0.5
                || cooldown != 1.0
                || initial != 0.0
            {
                return Err(format!(
                    "unsupported original ladder variant: {}",
                    raw.source_id
                ));
            }
            let anchor = |i: usize| -> Result<Anchor, String> {
                let key = KEYS[i];
                let a = raw
                    .anchors
                    .get(key)
                    .ok_or_else(|| format!("missing anchor {key}"))?;
                if !a.initial_active_in_hierarchy
                    || a.transform_id != ident.2[i]
                    || f[key]["ref"].as_str() != Some(a.transform_id.as_str())
                    || a.ancestry.last().map(|x| x.id.as_str()) != Some(a.transform_id.as_str())
                    || a.world[3] != [0.0, 0.0, 0.0, 1.0]
                    || a.position_unity
                        .iter()
                        .enumerate()
                        .any(|(i, x)| !x.is_finite() || (*x as f64 - a.world[i][3]).abs() > 2e-5)
                {
                    return Err(format!("invalid original {key} anchor"));
                }
                // Unity Transform.rotation is the composed local quaternions;
                // it is not reconstructed from the signed/nonuniform world scale.
                let mut rot = Rotation::IDENTITY;
                for x in &a.ancestry {
                    let q = Rotation([x.rotation.x, x.rotation.y, x.rotation.z, x.rotation.w])
                        .unit()
                        .ok_or("bad authored quaternion")?;
                    rot = rot.compose(q).unit().ok_or("invalid composed quaternion")?;
                }
                Ok(Anchor {
                    id: a.transform_id.clone(),
                    position: a.position_unity,
                    rotation: rot,
                })
            };
            let top = anchor(0)?;
            let bottom = anchor(1)?;
            if top.position[1] <= bottom.position[1]
                || ((top.position[1] - 2.2) < (bottom.position[1] + 0.3))
                    != raw.inverted_entry_y_bounds
            {
                return Err(format!("bad entry clamp evidence: {}", raw.source_id));
            }
            let ladder = Ladder {
                source_id: raw.source_id.clone(),
                collider_id: raw.interaction_collider.source_id.clone(),
                source_role: raw.source_role.clone(),
                top,
                bottom,
                horizontal: anchor(2)?,
                player_node: anchor(3)?,
                timing: Timing {
                    snap_seconds: snap,
                    cooldown_seconds: cooldown,
                    serialized_cooldown: initial,
                },
                restrictions: Restrictions {
                    interactable: flag("interactable")?,
                    one_handed: flag("oneHandedItemAllowed")?,
                    two_handed: flag("twoHandedItemAllowed")?,
                    special_character_animation: flag("specialCharacterAnimation")?,
                    allow_use_during_animation: flag("allowUseWhileInAnimation")?,
                },
            };
            if ladders.insert(raw.source_id, ladder).is_some() {
                return Err("duplicate ladder source".into());
            }
        }
        Ok(Self { ladders, speed })
    }
    pub fn ladder(&self, id: &str) -> Option<&Ladder> {
        self.ladders.get(id)
    }
    pub fn ladders(&self) -> impl ExactSizeIterator<Item = &Ladder> {
        self.ladders.values()
    }
    pub fn actor_speed(&self, id: &str) -> Option<f32> {
        self.speed.get(id).copied()
    }
}
