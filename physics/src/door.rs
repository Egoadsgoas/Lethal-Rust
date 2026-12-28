//! Clip-local collision poses for the three source-authored HangarShip door boxes.
//! This is not a replacement for the Unity Animator state machine or gameplay triggers.
use super::{affine, bounded, box_builder, xyz, CollisionError, ShipCollision, Vec3};
use rapier3d::na::{Matrix4, Quaternion, Translation3, UnitQuaternion};
use serde::Deserialize;
use std::{
    collections::{BTreeMap, BTreeSet},
    io::{BufReader, Read},
    path::Path,
};

const TARGETS: [(&str, &str, &str, &str); 3] = [
    ("Cube", "level3:4219", "level3:2359", "level3:161"),
    (
        "HangarDoorLeft (1)",
        "level3:4214",
        "level3:2341",
        "level3:115",
    ),
    (
        "HangarDoorRight (1)",
        "level3:4238",
        "level3:2424",
        "level3:328",
    ),
];
const CLIPS: [(&str, &str); 4] = [
    ("ShipDoorClose", "sharedassets3.assets:1271"),
    ("ShipDoorOpen", "sharedassets3.assets:1272"),
    ("ShipDoorOpenInOrbit", "sharedassets3.assets:1273"),
    ("ShipDoorPryedOpen", "sharedassets3.assets:1274"),
];
const ROOT: &str = "level3:2358";
const MAX_DATA: u64 = 4 * 1024 * 1024;
type Rows = [[f64; 4]; 4];
type Coord = [f64; 3];

#[derive(Clone, Copy, Deserialize)]
struct Triple {
    x: f64,
    y: f64,
    z: f64,
}
impl Triple {
    fn arr(self) -> Coord {
        [self.x, self.y, self.z]
    }
}
#[derive(Clone, Copy, Deserialize)]
struct Rotation {
    x: f64,
    y: f64,
    z: f64,
    w: f64,
}
#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Trs {
    local_position: Triple,
    local_rotation: Rotation,
    local_scale: Triple,
}
impl Trs {
    fn matrix(self) -> Option<Matrix4<f64>> {
        let [x, y, z] = self.local_position.arr();
        let [sx, sy, sz] = self.local_scale.arr();
        let rot = self.local_rotation;
        let q = Quaternion::new(rot.w, rot.x, rot.y, rot.z);
        let norm = q.norm();
        if !norm.is_finite()
            || norm < 1e-6
            || [x, y, z, sx, sy, sz]
                .iter()
                .any(|x| !x.is_finite() || x.abs() > 1e6)
        {
            return None;
        }
        let mut matrix = Translation3::new(x, y, z).to_homogeneous()
            * UnitQuaternion::new_normalize(q).to_homogeneous();
        for r in 0..3 {
            for (c, s) in [sx, sy, sz].iter().enumerate() {
                matrix[(r, c)] *= s;
            }
        }
        Some(matrix)
    }
}
#[derive(Deserialize)]
struct Target {
    path: String,
    transform_id: String,
    game_object_id: String,
    parent: serde_json::Value,
    #[serde(rename = "staticPositionUnity")]
    pos: Triple,
    #[serde(rename = "staticScaleUnity")]
    scale: Triple,
    #[serde(rename = "staticRotationUnity")]
    rot: Rotation,
    collider_ids: Vec<String>,
}
impl Target {
    fn authored(&self) -> Trs {
        Trs {
            local_position: self.pos,
            local_scale: self.scale,
            local_rotation: self.rot,
        }
    }
}
#[derive(Deserialize)]
struct Clip {
    id: String,
    name: String,
    start: f64,
    end: f64,
    tracks: Vec<Track>,
}
#[derive(Deserialize)]
struct Track {
    path: String,
    transform_id: String,
    source_component_id: String,
    class_id: u32,
    attribute_id: u32,
    property: String,
    axis: String,
    keys: Vec<Key>,
}
#[derive(Deserialize)]
struct Key {
    time: f64,
    coefficients: [f64; 4],
    value: f64,
}
#[derive(Deserialize)]
struct Header {
    schema: u32,
    scene: String,
    animator_id: String,
    controller_id: String,
    animation_root_transform: String,
    targets: BTreeMap<String, Target>,
    clips: Vec<Clip>,
}

pub struct HangarDoorAnimation {
    data: Header,
}
#[derive(Clone, Debug)]
pub struct DoorColliderPose {
    pub collider_id: &'static str,
    pub transform_id: &'static str,
    pub local_position: Coord,
    pub local_scale: Coord,
    pub unity_world: Rows,
    pub world_bounds: [Vec3; 2],
}
#[derive(Clone, Debug)]
pub struct DoorCollisionFrame {
    pub source_clip: String,
    pub clip_name: String,
    pub sampled_seconds: f64,
    pub poses: Vec<DoorColliderPose>,
}
fn invalid(reason: impl Into<String>) -> CollisionError {
    CollisionError::new(reason)
}
fn xyz_axis(axis: &str) -> Option<usize> {
    match axis {
        "x" => Some(0),
        "y" => Some(1),
        "z" => Some(2),
        _ => None,
    }
}
fn put(triple: &mut Triple, axis: usize, value: f64) {
    match axis {
        0 => triple.x = value,
        1 => triple.y = value,
        _ => triple.z = value,
    }
}
fn rows(mat: &Matrix4<f64>) -> Rows {
    std::array::from_fn(|r| std::array::from_fn(|c| mat[(r, c)]))
}
fn equal_rows(a: Rows, b: Rows) -> bool {
    a.iter()
        .flatten()
        .zip(b.iter().flatten())
        .all(|(a, b)| (a - b).abs() <= 2e-6)
}

impl HangarDoorAnimation {
    pub fn load(file: impl AsRef<Path>) -> Result<Self, CollisionError> {
        let file = file.as_ref();
        let data: Header =
            serde_json::from_reader(BufReader::new(bounded(file, MAX_DATA)?.take(MAX_DATA + 1)))
                .map_err(|e| invalid(format!("invalid original door-animation metadata: {e}")))?;
        if data.schema != 1
            || data.scene != "level3"
            || data.animation_root_transform != ROOT
            || data.controller_id != "sharedassets3.assets:1844"
            || data.animator_id != "level3:4510"
            || data.clips.len() != CLIPS.len()
        {
            return Err(invalid("unexpected HangarShip door animation source"));
        }
        for (path, collider, tr, object) in TARGETS {
            let target = data
                .targets
                .get(path)
                .ok_or_else(|| invalid(format!("missing original target {path}")))?;
            if target.path != path
                || target.transform_id != tr
                || target.game_object_id != object
                || target.parent.get("ref").and_then(|v| v.as_str()) != Some(ROOT)
                || target.collider_ids.as_slice() != [collider]
                || target.authored().matrix().is_none()
            {
                return Err(invalid(format!("mismatched authored target {path}")));
            }
        }
        let mut registered = BTreeSet::new();
        for clip in &data.clips {
            if !CLIPS.contains(&(clip.name.as_str(), clip.id.as_str()))
                || !registered.insert(clip.name.as_str())
                || !clip.start.is_finite()
                || !clip.end.is_finite()
                || clip.start < 0.0
                || clip.end < clip.start
                || clip.end > 60.0
                || clip.tracks.len() > 32
            {
                return Err(invalid(format!("invalid original clip {}", clip.name)));
            }
            let mut used = BTreeSet::new();
            for track in &clip.tracks {
                let Some((path, _, tr, _)) = TARGETS.into_iter().find(|row| row.0 == track.path)
                else {
                    continue;
                };
                let axis = xyz_axis(&track.axis)
                    .ok_or_else(|| invalid("invalid door position/scale axis"))?;
                if track.transform_id != tr
                    || track.source_component_id != tr
                    || track.class_id != 4
                    || !matches!(
                        (track.property.as_str(), track.attribute_id),
                        ("localPosition", 1) | ("localScale", 3)
                    )
                    || (path == "Cube" && track.property != "localPosition")
                    || !used.insert((path, track.property.as_str(), axis))
                    || track.keys.is_empty()
                    || track.keys.len() > 2048
                    || track.keys.windows(2).any(|p| p[0].time >= p[1].time)
                    || track.keys.iter().any(|k| {
                        !k.time.is_finite()
                            || !k.value.is_finite()
                            || k.coefficients
                                .iter()
                                .any(|v| !v.is_finite() || v.abs() > 1e8)
                            || (k.coefficients[3] - k.value).abs() > 1e-7
                    })
                {
                    return Err(invalid(format!(
                        "unsupported original transform track {path} in {}",
                        clip.name
                    )));
                }
            }
            if used.len() != 15 {
                return Err(invalid(format!(
                    "original clip {} lacks one or more transform channels",
                    clip.name
                )));
            }
        }
        Ok(Self { data })
    }

    pub fn clip_range(&self, name: &str) -> Option<(f64, f64)> {
        self.data
            .clips
            .iter()
            .find(|c| c.name == name)
            .map(|c| (c.start, c.end))
    }
}
fn evaluate(keys: &[Key], t: f64) -> f64 {
    let i = keys.partition_point(|k| k.time <= t).saturating_sub(1);
    let at = &keys[i];
    let dt = (t - at.time).max(0.0);
    let [a, b, c, d] = at.coefficients;
    ((a * dt + b) * dt + c) * dt + d
}

impl ShipCollision {
    /// Apply one explicitly chosen clip-local sample. Metadata/provenance remains
    /// unchanged; world_bounds and queries now reflect the three animated shapes.
    ///
    /// Sensor state, NavMesh obstacle components, trigger events, Timer RPC and
    /// Animator transitions are separate and are not changed here.
    pub fn apply_hangar_door_clip(
        &mut self,
        anim: &HangarDoorAnimation,
        name: &str,
        seconds: f64,
    ) -> Result<DoorCollisionFrame, CollisionError> {
        let clip = anim
            .data
            .clips
            .iter()
            .find(|c| c.name == name)
            .ok_or_else(|| invalid(format!("unknown original door clip: {name}")))?;
        if !seconds.is_finite() {
            return Err(invalid("invalid door clip timestamp"));
        }
        let sampled = seconds.clamp(clip.start, clip.end);
        let mut updates = Vec::with_capacity(TARGETS.len());
        let mut poses = Vec::with_capacity(TARGETS.len());
        for (path, id, tr, object) in TARGETS {
            let h = *self
                .by_id
                .get(id)
                .ok_or_else(|| invalid(format!("source world lacks {id}")))?;
            let index = *self
                .by_handle
                .get(&h)
                .ok_or_else(|| invalid(format!("missing Rapier handle for {id}")))?;
            let recorded = &self.imported[index];
            let collider = &recorded.data;
            if collider.transform_id != tr
                || collider.game_object_id != object
                || collider.kind != "BoxCollider"
                || collider.fields.trigger
                || !collider.is_active()
                || collider.ancestry.len() < 2
            {
                return Err(invalid(format!(
                    "door collision source {id} is not its authored active solid"
                )));
            }
            let parent_nodes = &collider.ancestry[..collider.ancestry.len() - 1];
            let parent = parent_nodes
                .last()
                .and_then(|p| p.get("id"))
                .and_then(|v| v.as_str());
            if parent != Some(ROOT) {
                return Err(invalid(format!(
                    "door collision source {id} has wrong parent"
                )));
            }
            let mut parent_world = Matrix4::<f64>::identity();
            for row in parent_nodes {
                let element: Trs = serde_json::from_value(row.clone())
                    .map_err(|e| invalid(format!("bad author transform: {e}")))?;
                parent_world *= element
                    .matrix()
                    .ok_or_else(|| invalid("invalid original ancestor TRS"))?;
            }
            let target = anim
                .data
                .targets
                .get(path)
                .expect("validated animation target");
            let mut local = target.authored();
            let original_world = parent_world
                * local
                    .matrix()
                    .ok_or_else(|| invalid("invalid original box transform"))?;
            if !equal_rows(rows(&original_world), collider.unity_world) {
                return Err(invalid(format!(
                    "animated source {id} does not match static authored snapshot"
                )));
            }
            for track in clip.tracks.iter().filter(|x| x.path == path) {
                let field = if track.property == "localPosition" {
                    &mut local.local_position
                } else {
                    &mut local.local_scale
                };
                put(
                    field,
                    xyz_axis(&track.axis).expect("validated animation axis"),
                    evaluate(&track.keys, sampled),
                );
            }
            let world = rows(
                &(parent_world
                    * local
                        .matrix()
                        .ok_or_else(|| invalid("invalid sampled box transform"))?),
            );
            if !affine(&world) {
                return Err(invalid("non-affine sampled door transform"));
            }
            let mut modified = collider.clone();
            modified.unity_world = world;
            let (builder, repr) = box_builder(&modified)?;
            if repr != recorded.shape {
                return Err(invalid(
                    "animated collider representation changed unexpectedly",
                ));
            }
            let pose = builder.build();
            let bounds = pose.compute_aabb();
            let bounds = [xyz(bounds.mins.coords), xyz(bounds.maxs.coords)];
            updates.push((h, index, bounds, pose));
            poses.push(DoorColliderPose {
                collider_id: id,
                transform_id: tr,
                local_position: local.local_position.arr(),
                local_scale: local.local_scale.arr(),
                unity_world: world,
                world_bounds: bounds,
            });
        }
        // Every source is checked before modifying any handle or the world.
        for (handle, index, bounds, pose) in updates {
            let item = self
                .colliders
                .get_mut(handle)
                .expect("validated door handle");
            item.set_position(*pose.position());
            item.set_shape(pose.shared_shape().clone());
            self.imported[index].bounds = bounds;
        }
        self.query.update(&self.colliders);
        Ok(DoorCollisionFrame {
            source_clip: clip.id.clone(),
            clip_name: clip.name.clone(),
            sampled_seconds: sampled,
            poses,
        })
    }
}
