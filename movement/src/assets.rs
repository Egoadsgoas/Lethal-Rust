//! Load tuning from original serialized controller evidence, not class initializer defaults.
use serde::Deserialize;

#[derive(Clone, Copy, Debug, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PlayerTuning {
    pub carry_weight: f32,
    pub jump_force: f32,
    pub look_sensitivity: f32,
    pub movement_speed: f32,
    pub slope_intensity: f32,
    pub slope_modifier_speed: f32,
    pub sprint_time: f32,
}
#[derive(Clone, Debug, Deserialize)]
pub struct Controller {
    pub id: String,
    pub fields: PlayerTuning,
}
#[derive(Deserialize)]
struct Report {
    schema: i32,
    classes: Classes,
}
#[derive(Deserialize)]
struct Classes {
    #[serde(rename = "PlayerControllerB")]
    controllers: Vec<Controller>,
}

pub fn controllers(path: &std::path::Path) -> Result<Vec<Controller>, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let data: Report = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
    if data.schema != 1 || data.classes.controllers.is_empty() {
        return Err("unknown or empty player extract".into());
    }
    for controller in &data.classes.controllers {
        let f = controller.fields;
        let required = [
            f.carry_weight,
            f.jump_force,
            f.look_sensitivity,
            f.movement_speed,
            f.slope_intensity,
            f.slope_modifier_speed,
            f.sprint_time,
        ];
        if required.into_iter().any(|x| !x.is_finite() || x <= 0.0) {
            return Err(format!("invalid tuning in {}", controller.id));
        }
    }
    Ok(data.classes.controllers)
}
