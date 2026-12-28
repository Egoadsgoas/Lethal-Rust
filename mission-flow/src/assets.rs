//! Consume the local extraction, preserving separate initial/raw and chosen level identities.
use crate::{
    dropship::Dropship,
    landing::{CrewShip, Lever},
};
use serde::Deserialize;

#[derive(Clone, Debug)]
pub struct MissionAssets {
    pub crew_id: String,
    pub lever_id: String,
    pub dropship_id: String,
    pub lever_trigger_id: String,
    pub dropship_trigger_id: String,
    pub initial_level_id: i32,
    pub initial_level_ref: String,
    pub initial_level_scene: String,
    pub selected_scene: String,
    pub lever_hold_seconds: f32,
    pub crew: CrewShip,
    pub lever: Lever,
    pub dropship: Dropship,
    pub start_loading_asset: Option<bool>,
    pub item_landed_callback_seconds: f32,
    pub ordered_item_spawn_refs: Vec<String>,
}
#[derive(Deserialize)]
struct Report {
    schema: i32,
    classes: Classes,
}
#[derive(Deserialize)]
struct Classes {
    #[serde(rename = "StartOfRound")]
    crew: Vec<Component<CrewFields>>,
    #[serde(rename = "StartMatchLever")]
    lever: Vec<Component<LeverFields>>,
    #[serde(rename = "ItemDropship")]
    dropship: Vec<Component<DropshipFields>>,
}
#[derive(Deserialize)]
struct Component<T> {
    id: String,
    fields: T,
    triggers: Vec<TriggerData>,
    attached_animators: Vec<AnimatorData>,
}
#[derive(Deserialize)]
struct Pptr {
    #[serde(rename = "ref")]
    id: String,
}
#[derive(Clone, Copy, Deserialize)]
#[serde(untagged)]
enum UnityBool {
    Bool(bool),
    U8(u8),
}
impl UnityBool {
    fn boolean(self) -> Result<bool, String> {
        match self {
            Self::Bool(v) => Ok(v),
            Self::U8(0) => Ok(false),
            Self::U8(1) => Ok(true),
            _ => Err("invalid Unity bool".into()),
        }
    }
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct CrewFields {
    in_ship_phase: UnityBool,
    travelling_to_new_level: UnityBool,
    ship_has_landed: UnityBool,
    #[serde(rename = "currentLevelID")]
    current_level_id: i32,
    current_level: Pptr,
    began_loading_new_level: Option<UnityBool>,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct LeverFields {
    single_player_enabled: UnityBool,
    lever_has_been_pulled: UnityBool,
    has_displayed_time_warning: UnityBool,
    trigger_script: Pptr,
    players_manager: Pptr,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct DropshipFields {
    delivering_order: UnityBool,
    ship_landed: UnityBool,
    ship_doors_opened: UnityBool,
    ship_timer: f32,
    players_first_order: UnityBool,
    delivering_vehicle: UnityBool,
    untethered_vehicle: UnityBool,
    trigger_script: Pptr,
    ship_animator: Pptr,
    item_spawn_positions: Vec<Pptr>,
}
#[derive(Deserialize)]
struct TriggerData {
    id: String,
    fields: TriggerFields,
    events: Vec<Binding>,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct TriggerFields {
    interactable: UnityBool,
    time_to_hold: f32,
}
#[derive(Deserialize)]
struct Binding {
    event: String,
    method: String,
    target: Pptr,
}
#[derive(Deserialize)]
struct AnimatorData {
    id: String,
    clips: Vec<Clip>,
}
#[derive(Deserialize)]
struct Clip {
    name: String,
    start: f32,
    stop: f32,
    events: Vec<ClipEvent>,
}
#[derive(Deserialize)]
struct ClipEvent {
    time: f32,
    #[serde(rename = "functionName")]
    name: String,
}
#[derive(Deserialize)]
struct LevelReport {
    classes: LevelClasses,
}
#[derive(Deserialize)]
struct LevelClasses {
    #[serde(rename = "SelectableLevel")]
    levels: Vec<Level>,
}
#[derive(Deserialize)]
struct Level {
    id: String,
    fields: LevelFields,
}
#[derive(Deserialize)]
struct LevelFields {
    #[serde(rename = "levelID")]
    id: i32,
    #[serde(rename = "sceneName")]
    scene: String,
}

impl MissionAssets {
    pub fn load(
        path: &std::path::Path,
        levels: &std::path::Path,
        selected_level: i32,
        caller_loading_when_not_serialized: bool,
    ) -> Result<Self, String> {
        let data = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let report: Report = serde_json::from_slice(&data).map_err(|e| e.to_string())?;
        if report.schema != 1 {
            return Err("unknown mission extract schema".into());
        }
        let crew = report
            .classes
            .crew
            .into_iter()
            .find(|c| c.id == "level3:6899")
            .ok_or("missing crew ship")?;
        let lever = report
            .classes
            .lever
            .into_iter()
            .find(|l| l.fields.players_manager.id == crew.id)
            .ok_or("missing crew ship's StartMatchLever binding")?;
        let drop = report
            .classes
            .dropship
            .into_iter()
            .find(|d| d.id.starts_with("level4:"))
            .ok_or("missing Experimentation ItemDropship")?;
        let lt = lever
            .triggers
            .iter()
            .find(|t| t.id == lever.fields.trigger_script.id)
            .ok_or("lever trigger missing")?;
        let dt = drop
            .triggers
            .iter()
            .find(|t| t.id == drop.fields.trigger_script.id)
            .ok_or("dropship trigger missing")?;
        let bound = |t: &TriggerData, method: &str, event: &str, target: &str| {
            t.events
                .iter()
                .any(|b| b.method == method && b.event.starts_with(event) && b.target.id == target)
        };
        if !bound(lt, "LeverAnimation", "onInteractEarly.", &lever.id)
            || !bound(lt, "PullLever", "onInteract.", &lever.id)
            || !bound(dt, "TryOpeningShip", "onInteract.", &drop.id)
        {
            return Err("unsupported serialized event chain".into());
        }
        let animator = drop
            .attached_animators
            .iter()
            .find(|p| p.id == drop.fields.ship_animator.id)
            .ok_or("missing dropship animator")?;
        let landing = animator
            .clips
            .iter()
            .find(|a| a.name == "ItemShipLand")
            .ok_or("missing landing clip")?;
        let landed_callback = landing
            .events
            .iter()
            .find(|e| {
                e.name == "ShipLandedAnimationEvent"
                    && (landing.start..=landing.stop).contains(&e.time)
            })
            .ok_or("missing source landing callback")?;
        if drop.fields.item_spawn_positions.len() != 4
            || !drop.fields.ship_timer.is_finite()
            || !lt.fields.time_to_hold.is_finite()
            || lt.fields.time_to_hold <= 0.0
        {
            return Err("invalid mission extract data".into());
        }
        let level_bytes =
            std::fs::read(levels).map_err(|e| format!("{}: {e}", levels.display()))?;
        let level_data: LevelReport =
            serde_json::from_slice(&level_bytes).map_err(|e| e.to_string())?;
        let raw_level = level_data
            .classes
            .levels
            .iter()
            .find(|l| l.id == crew.fields.current_level.id)
            .ok_or("raw currentLevel PPtr is not in SelectableLevel data")?;
        let chosen = level_data
            .classes
            .levels
            .iter()
            .find(|l| l.fields.id == selected_level)
            .ok_or("selected level is not in SelectableLevel data")?;
        let start_loading_asset = crew
            .fields
            .began_loading_new_level
            .map(UnityBool::boolean)
            .transpose()?;
        Ok(Self {
            crew_id: crew.id,
            lever_id: lever.id,
            dropship_id: drop.id,
            lever_trigger_id: lt.id.clone(),
            dropship_trigger_id: dt.id.clone(),
            initial_level_id: crew.fields.current_level_id,
            initial_level_ref: raw_level.id.clone(),
            initial_level_scene: raw_level.fields.scene.clone(),
            selected_scene: chosen.fields.scene.clone(),
            lever_hold_seconds: lt.fields.time_to_hold,
            start_loading_asset,
            crew: CrewShip {
                in_ship_phase: crew.fields.in_ship_phase.boolean()?,
                travelling: crew.fields.travelling_to_new_level.boolean()?,
                landed: crew.fields.ship_has_landed.boolean()?,
                loading: start_loading_asset.unwrap_or(caller_loading_when_not_serialized),
                ..CrewShip::default()
            },
            lever: Lever {
                single_player_enabled: lever.fields.single_player_enabled.boolean()?,
                pulled: lever.fields.lever_has_been_pulled.boolean()?,
                has_displayed_time_warning: lever.fields.has_displayed_time_warning.boolean()?,
                trigger_interactable: lt.fields.interactable.boolean()?,
                ..Lever::default()
            },
            dropship: Dropship {
                delivering_order: drop.fields.delivering_order.boolean()?,
                landed: drop.fields.ship_landed.boolean()?,
                doors_opened: drop.fields.ship_doors_opened.boolean()?,
                timer: drop.fields.ship_timer,
                first_order: drop.fields.players_first_order.boolean()?,
                delivering_vehicle: drop.fields.delivering_vehicle.boolean()?,
                untethered_vehicle: drop.fields.untethered_vehicle.boolean()?,
                ..Dropship::default()
            },
            item_landed_callback_seconds: landed_callback.time,
            ordered_item_spawn_refs: drop
                .fields
                .item_spawn_positions
                .into_iter()
                .map(|p| p.id)
                .collect(),
        })
    }
}
