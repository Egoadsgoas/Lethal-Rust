use crate::scene::world;
use glam::{Mat4, Quat, Vec3};
use serde_json::{Value as V, json};
use std::{fs, path::Path};
#[derive(Clone)]
pub struct View {
    walk_sample: Option<(String, usize)>,
    eye: Vec3,
    dir: Vec3,
    up: Vec3,
    eye_unity: Vec3,
    dir_unity: Vec3,
    rig_eye: Vec3,
    anchor0: Vec3,
    anchor1: Vec3,
    focus: Vec3,
    cam_id: String,
    spawn_id: String,
    terminal_id: String,
    t: f32,
    fov: f32,
    near: f32,
    far: f32,
}
impl View {
    pub fn matrix(&self, w: u32, h: u32) -> Result<Mat4, String> {
        let m = Mat4::perspective_rh(
            self.fov.to_radians(),
            w as f32 / h as f32,
            self.near,
            self.far,
        ) * Mat4::look_to_rh(self.eye, self.dir, self.up);
        if !m.is_finite() {
            return Err("nonfinite view".into());
        }
        Ok(m)
    }
    pub fn report(&self, w: u32, h: u32) -> V {
        json!({"camera_component":self.cam_id,"original_player_field":"gameplayCamera","spawn_transform":self.spawn_id,"terminal_interaction_transform":self.terminal_id,"path_fraction":if self.walk_sample.is_some(){None}else{Some(self.t)},"walk_sample":self.walk_sample,"motion_source":if self.walk_sample.is_some(){"external_walk_result_current_frame"}else{"authored_anchor_interpolation"},"spawn_unity":self.anchor0.to_array(),"terminal_pad_unity":self.anchor1.to_array(),"look_target_unity":self.focus.to_array(),"terminal_target_unity":if self.walk_sample.is_some(){None}else{Some(self.focus.to_array())},"source_rig_local_eye":self.rig_eye.to_array(),"eye_unity":self.eye_unity.to_array(),"dir_unity":self.dir_unity.to_array(),"eye_obj":self.eye.to_array(),"dir_obj":self.dir.to_array(),"up_obj":self.up.to_array(),"vertical_fov_deg":self.fov,"near":self.near,"far":self.far,"aspect":w as f32/h as f32,"matrix_column_major":self.matrix(w,h).unwrap().to_cols_array(),"scope":if self.walk_sample.is_some(){"Perspective from exact eye/look world pose in externally supplied walk report. Renderer consumes poses and original camera intrinsics; it does not simulate or validate all Unity player movement."}else{"Read-only inspection from rest-pose player camera + named original spawn/pad; interpolated camera motion and turning are authored QA, not movement, collision, animator or runtime camera behavior."}})
    }
}
fn f(k: &V) -> Result<f32, String> {
    let x = k.as_f64().ok_or("missing parameter")? as f32;
    if x.is_finite() {
        Ok(x)
    } else {
        Err("nonfinite camera parameter".into())
    }
}
pub fn from_profile(p: &Path, t: f32) -> Result<View, String> {
    if !t.is_finite() || !(0.0..=1.0).contains(&t) {
        return Err("inspection path fraction must be in [0,1]".into());
    }
    let b = fs::read(p).map_err(|e| e.to_string())?;
    let data: V = serde_json::from_slice(b.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(&b))
        .map_err(|e| e.to_string())?;
    if data["scene"] != "level3"
        || data["verified_camera_field"] != "gameplayCamera"
        || data["source_player_spawn_binding"]["field"] != "playerSpawnPositions"
    {
        return Err("expected source level3 player and spawn bindings".into());
    }
    let params = &data["camera_parameters"];
    if params["orthographic"] != false {
        return Err("not perspective".into());
    }
    let fov = f(&params["field of view"])?;
    let near = f(&params["near clip plane"])?;
    let far = f(&params["far clip plane"])?;
    if !(1.0..179.0).contains(&fov) || near <= 0. || far <= near {
        return Err("invalid source camera intrinsics".into());
    }
    let camera = world(&data["camera_trs_in_player"])?;
    let rig_eye = camera.transform_point3(Vec3::ZERO);
    let start_nodes = &data["spawn_anchors"][0];
    let pad_nodes = &data["terminal_pad"];
    let src = world(start_nodes)?;
    let dst = world(pad_nodes)?;
    let focus = world(&data["terminal_target"])?.transform_point3(Vec3::ZERO);
    let spawn_id = start_nodes
        .as_array()
        .and_then(|v| v.last())
        .and_then(|v| v["id"].as_str())
        .ok_or("missing spawn transform")?;
    let terminal_id = pad_nodes
        .as_array()
        .and_then(|v| v.last())
        .and_then(|v| v["id"].as_str())
        .ok_or("missing terminal transform")?;
    if data["source_player_spawn_binding"]["bound_transforms"][0].as_str() != Some(spawn_id) {
        return Err("spawn pointer mismatch".into());
    }
    let anchor0 = src.transform_point3(Vec3::ZERO);
    let anchor1 = dst.transform_point3(Vec3::ZERO);
    // Spawn poses are unit scale in the source; terminal pad may inherit a scaled prop, do not scale the player's body on arrival.
    let rot = |m: Mat4| m.to_scale_rotation_translation().1.normalize();
    let start_rot = rot(src);
    let end_rot = rot(dst);
    let body = start_rot.slerp(end_rot, t);
    let eye_unity = anchor0.lerp(anchor1, t) + body * rig_eye;
    let start_dir = (start_rot * camera.transform_vector3(Vec3::Z)).normalize();
    let aim = (focus - eye_unity).normalize_or_zero();
    if aim.length_squared() < 0.99 {
        return Err("coincident look target".into());
    }
    let dir_unity =
        (Quat::IDENTITY.slerp(Quat::from_rotation_arc(start_dir, aim), t) * start_dir).normalize();
    // Up at the source frame follows the rest-camera orientation. Intermediate authored path keeps the horizon upright.
    let up_unity = (start_rot * camera.transform_vector3(Vec3::Y))
        .normalize()
        .lerp(Vec3::Y, t)
        .normalize();
    let h = Vec3::new(-1., 1., 1.);
    let eye = eye_unity * h;
    let dir = dir_unity * h;
    let up = up_unity * h;
    if up.cross(dir).length_squared() < 0.001 {
        return Err("camera up parallel to direction".into());
    }
    let cam_id = data["camera_component"]
        .as_str()
        .ok_or("missing camera component")?
        .to_owned();
    Ok(View {
        walk_sample: None,
        eye,
        dir,
        up,
        eye_unity,
        dir_unity,
        rig_eye,
        anchor0,
        anchor1,
        focus,
        cam_id,
        spawn_id: spawn_id.into(),
        terminal_id: terminal_id.into(),
        t,
        fov,
        near,
        far,
    })
}
fn read_walk(profile: &Path, report: &Path) -> Result<(View, V), String> {
    let view = from_profile(profile, 0.)?;
    let len = fs::metadata(report).map_err(|e| e.to_string())?.len();
    if len > 64 * 1024 * 1024 {
        return Err("walk report exceeds 64 MiB".into());
    }
    let b = fs::read(report).map_err(|e| e.to_string())?;
    let r: V = serde_json::from_slice(b.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(&b))
        .map_err(|e| e.to_string())?;
    let p = fs::read(profile).map_err(|e| e.to_string())?;
    let p: V = serde_json::from_slice(p.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(&p))
        .map_err(|e| e.to_string())?;
    for key in [
        "player_controller",
        "character_controller",
        "camera_component",
    ] {
        if p[key].as_str().is_none() || p[key] != r[key] {
            return Err(format!("walk {key} does not match original camera profile"));
        }
    }
    Ok((view, r))
}
fn walk_sample(mut view: View, report: &Path, sample: &V, idx: usize) -> Result<View, String> {
    let v3 = |k: &str| -> Result<Vec3, String> {
        let x = sample[k]
            .as_array()
            .ok_or_else(|| format!("missing walk {k}"))?;
        if x.len() != 3 {
            return Err(format!("invalid walk {k}"));
        }
        Ok(Vec3::new(f(&x[0])?, f(&x[1])?, f(&x[2])?))
    };
    let eye = v3("eye")?;
    let target = v3("look")?;
    let d = (target - eye).normalize_or_zero();
    if d.length_squared() < 0.99 || d.cross(Vec3::Y).length_squared() < 0.0001 {
        return Err("degenerate walk-frame camera".into());
    }
    view.eye_unity = eye;
    view.dir_unity = d;
    view.focus = target;
    let h = Vec3::new(-1., 1., 1.);
    view.eye = eye * h;
    view.dir = d * h;
    view.up = Vec3::Y;
    view.walk_sample = Some((report.display().to_string(), idx));
    Ok(view)
}

pub fn from_walk(profile: &Path, report: &Path, idx: usize) -> Result<View, String> {
    let (v, r) = read_walk(profile, report)?;
    let sample = r["frames"]
        .get(idx)
        .ok_or("walk-frame index out of bounds")?;
    walk_sample(v, report, sample, idx)
}
pub fn sequence(profile: &Path, report: &Path) -> Result<Vec<View>, String> {
    let (v, r) = read_walk(profile, report)?;
    let arr = r["frames"].as_array().ok_or("no frame list")?;
    if !(2..=2048).contains(&arr.len()) {
        return Err("sequence must contain 2..2048 source poses".into());
    }
    arr.iter()
        .enumerate()
        .map(|(i, f)| walk_sample(v.clone(), report, f, i))
        .collect()
}


/// Diagnostic factory inspection from a source-verified entry. Does not advance a player.
pub(crate) fn from_factory_pose(profile:&Path,eye:[f32;3],direction:[f32;3])->Result<View,String>{
    let mut v=from_profile(profile,0.)?;
    let e=Vec3::from_array(eye);let d=Vec3::from_array(direction).normalize_or_zero();
    if !e.is_finite()||d.cross(Vec3::Y).length_squared()<0.001{return Err("invalid Factory source view".into())}
    let h=Vec3::new(-1.,1.,1.);
    v.eye_unity=e;v.eye=e*h;v.dir_unity=d;v.dir=d*h;v.up=Vec3::Y;v.focus=e+d;Ok(v)
}
