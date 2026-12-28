//! Reads the separate local-only Unity extraction of original scene bindings.
use crate::door::{Door, RefreshPlayerSafeState, ShipDoorState};
use serde::Deserialize;

#[derive(Clone, Debug)]
pub struct DoorAssets {
    pub id: String,
    pub fields: DoorFields,
    pub primary_trigger: LinkedTrigger,
    pub animator: Animator,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DoorFields {
    pub trigger_script: Pptr,
    pub ship_doors_animator: Pptr,
    buttons_enabled: UnityBool,
    pub door_power: f32,
    pub door_power_duration: f32,
    overheated: UnityBool,
}
#[derive(Clone, Debug, Deserialize)]
pub struct Pptr {
    #[serde(rename = "ref")]
    pub id: String,
}
#[derive(Clone, Debug, Deserialize)]
pub struct LinkedTrigger {
    pub id: String,
    pub fields: serde_json::Value,
    pub calls: Vec<Call>,
}
#[derive(Clone, Debug, Deserialize)]
pub struct Call {
    pub event: String,
    pub method: String,
    pub target: Pptr,
    pub arguments: serde_json::Value,
    pub call_state: i32,
}
#[derive(Clone, Debug, Deserialize)]
pub struct Animator {
    pub id: String,
    pub controller_id: String,
    pub clips: Vec<AnimationClip>,
}
#[derive(Clone, Debug, Deserialize)]
pub struct AnimationClip {
    pub id: String,
    pub fields: ClipFields,
}
#[derive(Clone, Debug, Deserialize)]
pub struct ClipFields {
    #[serde(rename = "m_Name")]
    pub name: String,
    #[serde(rename = "m_StartTime")]
    pub start: f32,
    #[serde(rename = "m_StopTime")]
    pub end: f32,
    #[serde(rename = "m_Events")]
    pub events: Vec<ClipEvent>,
}
#[derive(Clone, Debug, Deserialize)]
pub struct ClipEvent {
    pub time: f32,
    #[serde(rename = "functionName")]
    pub function: String,
}
#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(untagged)]
enum UnityBool {
    Bool(bool),
    Int(i32),
}
impl UnityBool {
    fn value(self) -> Result<bool, String> {
        match self {
            Self::Bool(b) => Ok(b),
            Self::Int(0) => Ok(false),
            Self::Int(1) => Ok(true),
            Self::Int(value) => Err(format!("invalid Unity boolean: {value}")),
        }
    }
}
#[derive(Deserialize)]
struct Report {
    schema: i32,
    door: Vec<RawDoor>,
    interactions: Vec<LinkedTrigger>,
    animators: Vec<Animator>,
}
#[derive(Deserialize)]
struct RawDoor {
    id: String,
    fields: DoorFields,
}
impl DoorAssets {
    pub fn load(path: &std::path::Path) -> Result<Self, String> {
        let raw = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let report: Report = serde_json::from_slice(&raw).map_err(|e| e.to_string())?;
        if report.schema != 1 || report.door.len() != 1 {
            return Err("unsupported serialized door extract".into());
        }
        let RawDoor { id, fields } = report.door.into_iter().next().unwrap();
        let primary_trigger = report
            .interactions
            .into_iter()
            .find(|t| t.id == fields.trigger_script.id)
            .ok_or("linked InteractTrigger missing")?;
        let animator = report
            .animators
            .into_iter()
            .find(|a| a.id == fields.ship_doors_animator.id)
            .ok_or("linked Animator missing")?;
        if !fields.door_power.is_finite()
            || !(0.0..=1.0).contains(&fields.door_power)
            || !fields.door_power_duration.is_finite()
            || fields.door_power_duration <= 0.0
            || animator.clips.is_empty()
        {
            return Err("invalid or empty door data".into());
        }
        for clip in &animator.clips {
            let f = &clip.fields;
            if [f.start, f.end].into_iter().any(|x| !x.is_finite())
                || f.start > f.end
                || f.events
                    .iter()
                    .any(|x| !(f.start..=f.end).contains(&x.time))
                || f.events.windows(2).any(|p| p[0].time > p[1].time)
            {
                return Err(format!("invalid animation events: {}", f.name));
            }
        }
        Ok(Self {
            id,
            fields,
            primary_trigger,
            animator,
        })
    }
    pub fn create_state(&self) -> Result<Door, String> {
        let v = self
            .primary_trigger
            .fields
            .get("interactable")
            .ok_or("linked trigger interactable not extracted")?;
        let b: UnityBool = serde_json::from_value(v.clone()).map_err(|e| e.to_string())?;
        Ok(Door::new(
            self.fields.door_power,
            self.fields.door_power_duration,
            self.fields.buttons_enabled.value()?,
            self.fields.overheated.value()?,
            b.value()?,
        ))
    }
}
impl AnimationClip {
    /// Returns only logical setters in a caller-supplied forward, non-looping clip interval.
    /// This does not select clips, integrate Animator transition timing or move colliders.
    pub fn door_changes_between(
        &self,
        before: f32,
        after: f32,
    ) -> impl Iterator<Item = (f32, bool)> + '_ {
        self.fields
            .events
            .iter()
            .filter(move |event| event.time > before && event.time <= after)
            .filter_map(|event| match event.function.as_str() {
                "SetDoorClosed" => Some((event.time, true)),
                "SetDoorOpen" => Some((event.time, false)),
                _ => None,
            })
    }
    pub fn apply_door_changes(
        &self,
        before: f32,
        after: f32,
        ship: &mut ShipDoorState,
    ) -> impl Iterator<Item = RefreshPlayerSafeState> + '_ {
        let changes: Vec<_> = self
            .door_changes_between(before, after)
            .map(|(_, closed)| ship.set_closed(closed))
            .collect();
        changes.into_iter()
    }
}
