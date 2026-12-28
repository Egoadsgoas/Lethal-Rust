//! Authentic HangarShip transform/enable curves for the private return stage.
//! No world or occupant jumps on clip start: this applies one verified sampler's
//! absolute sample. Hatch :1271/:1272 remains an independent controller.
use super::{
    affine, bounded, box_builder, xyz, CollisionError, ShipCollision, SourceCollider, Vec3,
};
use crate::door::DoorCollisionFrame;
use rapier3d::{
    na::{
        Isometry3, Matrix3, Matrix4, Quaternion, Rotation3, Translation3, UnitQuaternion, Vector3,
    },
    prelude::Collider,
};
use serde::Deserialize;
use std::{
    collections::{BTreeMap, BTreeSet},
    io::BufReader,
    path::Path,
};

const HULL: &str = "level3:2750";
const DOOR_ROOT: &str = "level3:2358";
const CLIPS: [&str; 3] = [
    "sharedassets3.assets:1276",
    "sharedassets3.assets:1298",
    "sharedassets3.assets:1297",
];
const SHAPES: usize = 117;
const MAX_CAPTURE: u64 = 3 * 1024 * 1024;
type R<T> = Result<T, CollisionError>;
pub type Matrix = [[f64; 4]; 4];
fn bad(m: impl Into<String>) -> CollisionError {
    CollisionError::new(m)
}
fn verify(ok: bool, m: impl FnOnce() -> String) -> R<()> {
    if ok {
        Ok(())
    } else {
        Err(bad(m()))
    }
}
fn read<T: for<'de> Deserialize<'de>>(path: &Path) -> R<T> {
    serde_json::from_reader(BufReader::new(bounded(path, MAX_CAPTURE)?))
        .map_err(|e| bad(format!("{}: {e}", path.display())))
}
#[derive(Clone, Copy, Debug, Deserialize)]
struct Triple {
    x: f64,
    y: f64,
    z: f64,
}
impl Triple {
    fn array(self) -> [f64; 3] {
        [self.x, self.y, self.z]
    }
}
#[derive(Clone, Copy, Debug, Deserialize)]
struct Q {
    x: f64,
    y: f64,
    z: f64,
    w: f64,
}
impl Q {
    fn array(self) -> [f64; 4] {
        [self.x, self.y, self.z, self.w]
    }
}
#[derive(Clone, Debug, Deserialize)]
struct Ptr {
    r#ref: String,
}
#[derive(Clone, Debug, Deserialize)]
struct RawTransform {
    id: String,
    #[serde(rename = "m_GameObject")]
    go: Ptr,
    #[serde(rename = "m_Father")]
    father: Option<Ptr>,
    #[serde(rename = "m_LocalPosition")]
    position: Triple,
    #[serde(rename = "m_LocalRotation")]
    rotation: Q,
    #[serde(rename = "m_LocalScale")]
    scale: Triple,
}
#[derive(Clone, Debug, Deserialize)]
struct Go {
    id: String,
    active: bool,
}
#[derive(Deserialize)]
struct Graph {
    schema: i32,
    game_objects: Vec<Go>,
    transforms: Vec<RawTransform>,
}
#[derive(Deserialize)]
struct RawColliderFixture {
    schema: i32,
    source_scene: String,
    root: String,
    colliders: Vec<SourceCollider>,
}
#[derive(Deserialize)]
struct MotionFixture {
    schema: i32,
    start_of_round_source_id: String,
    crew_animator_ref: String,
    crew_root_transform: String,
    departure: RawDeparture,
    motion_clips: Vec<Clip>,
    source_pose_and_collision_snapshots: Vec<Snapshot>,
}
#[derive(Deserialize)]
struct RawDeparture {
    clip_ref: String,
    clip_end_seconds: f64,
    callback_seconds: f64,
    callback_name: String,
    handler_object_ref: String,
    nominal_source_clip_time_at_normalized_exit_seconds: f64,
}
#[derive(Deserialize)]
struct Snapshot {
    phase_label: String,
    source_clip: String,
    source_time_s: f64,
    crew_hull_matrix_unity: Matrix,
    authored_clip_collider_pose: Vec<ExpectedCollider>,
}
#[derive(Deserialize)]
struct ExpectedCollider {
    source_id: String,
    enabled: bool,
    hierarchy_active: bool,
    is_trigger: bool,
    world_origin_unity: [f64; 3],
}
#[derive(Deserialize)]
struct Clip {
    source_id: String,
    end_s: f64,
    tracks: Vec<Track>,
}
#[derive(Deserialize)]
struct Track {
    transform_id: String,
    game_object_id: String,
    source_component_id: String,
    property: String,
    axis: String,
    source_before_first_key_value: f64,
    keys: Vec<Key>,
}
#[derive(Deserialize)]
struct Key {
    time: f64,
    coefficients: [f64; 4],
}
impl Track {
    fn at(&self, t: f64) -> f64 {
        let after = self.keys.partition_point(|k| k.time <= t);
        if after == 0 {
            return self.source_before_first_key_value;
        }
        let key = &self.keys[after - 1];
        let [a, b, c, d] = key.coefficients;
        if after == self.keys.len() {
            return d;
        }
        let x = t - key.time;
        ((a * x + b) * x + c) * x + d
    }
}
#[derive(Default)]
struct Overrides {
    p: [Option<f64>; 3],
    q: [Option<f64>; 4],
    e: [Option<f64>; 3],
    s: [Option<f64>; 3],
}
impl Overrides {
    fn index(target: &mut [Option<f64>], axis: &str, v: f64) -> R<()> {
        let k = match axis {
            "x" => 0,
            "y" => 1,
            "z" => 2,
            "w" => 3,
            _ => return Err(bad("unknown original transform axis")),
        };
        let slot = target
            .get_mut(k)
            .ok_or_else(|| bad("invalid transform axis for property"))?;
        verify(slot.is_none(), || {
            "duplicate original animation channel".into()
        })?;
        *slot = Some(v);
        Ok(())
    }
}
#[derive(Clone, Debug)]
pub struct DepartureColliderPose {
    pub collider_id: String,
    pub source_transform: String,
    pub unity_world: Matrix,
    pub enabled: bool,
    pub hierarchy_active: bool,
    pub trigger: bool,
    pub native_bounds: Option<[Vec3; 2]>,
}
impl DepartureColliderPose {
    pub fn effective_active(&self) -> bool {
        self.enabled && self.hierarchy_active
    }
}
#[derive(Clone, Debug)]
pub struct DepartureHullFrame {
    pub clip_source_id: String,
    pub time_s: f64,
    pub hull_world_unity: Matrix,
    pub landed_hull_world_unity: Matrix,
    /// Same absolute transform as the physics mutation, not renderer-relative.
    pub colliders: Vec<DepartureColliderPose>,
    pub transformed_actor_anchors: BTreeMap<String, Matrix>,
    pub source_active_or_equipment: BTreeMap<(String, String), f64>,
}
impl DepartureHullFrame {
    pub fn collider(&self, id: &str) -> Option<&DepartureColliderPose> {
        self.colliders.iter().find(|c| c.collider_id == id)
    }
    /// :1298/ :1297 currently preserve hull orientation/scale. No guessed
    /// capsule basis for a different source rotation or scaled clip.
    pub fn translation_since_landed(&self) -> R<[f64; 3]> {
        for y in 0..3 {
            for x in 0..3 {
                verify(
                    (self.hull_world_unity[y][x] - self.landed_hull_world_unity[y][x]).abs() < 2e-6,
                    || {
                        "departure dynamically changes hull basis; body transport unsupported"
                            .into()
                    },
                )?;
            }
        }
        Ok(std::array::from_fn(|i| {
            self.hull_world_unity[i][3] - self.landed_hull_world_unity[i][3]
        }))
    }
}

/// Exact rigid motion between the original landed frame and the current original
/// elevator parent. Stock PlayerControllerB parents aboard actors to :2750.
/// Includes the mid-flight :1298 roll; endpoint-only translations are not enough.
#[derive(Clone, Copy, Debug)]
pub struct BoardedTransport {
    pub landed_to_absolute: Matrix,
}
impl BoardedTransport {
    pub fn point(&self, p: Vec3) -> Vec3 {
        std::array::from_fn(|i| {
            (self.landed_to_absolute[i][3]
                + (0..3)
                    .map(|j| self.landed_to_absolute[i][j] * f64::from(p[j]))
                    .sum::<f64>()) as f32
        })
    }
    pub fn direction(&self, v: Vec3) -> Vec3 {
        std::array::from_fn(|i| {
            (0..3)
                .map(|j| self.landed_to_absolute[i][j] * f64::from(v[j]))
                .sum::<f64>() as f32
        })
    }
}
impl DepartureHullFrame {
    pub fn boarded_transport(&self) -> R<BoardedTransport> {
        let inverse = from_rows(self.landed_hull_world_unity)
            .try_inverse()
            .ok_or_else(|| bad("singular original landed hull transform"))?;
        let delta = from_rows(self.hull_world_unity) * inverse;
        let rotation = delta.fixed_view::<3, 3>(0, 0).into_owned();
        let delta = rows(delta);
        verify(
            affine(&delta)
                && (rotation.transpose() * rotation - Matrix3::identity()).norm() < 2e-6
                && (rotation.determinant() - 1.).abs() < 2e-6,
            || "nonrigid original departure transform; cannot carry capsule".into(),
        )?;
        Ok(BoardedTransport {
            landed_to_absolute: delta,
        })
    }
}

pub struct CarriedCapsuleProbe {
    pub penetrating: Vec<String>,
    pub support: Option<CarriedCapsuleSupport>,
}
pub struct CarriedCapsuleSupport {
    pub source: String,
    pub distance_m: f32,
    pub normal: Vec3,
}
impl ShipCollision {
    /// Frozen aboard actor only. The native capsule is posed with the same
    /// original elevator basis, then swept directly against both native scenes.
    /// No bound/collider substitution and no position correction of any kind.
    pub fn probe_carried_capsule(
        &self,
        center: Vec3,
        up: Vec3,
        capsule: super::Capsule,
        support_distance_m: f32,
        filter: super::CollisionFilter<'_>,
    ) -> R<CarriedCapsuleProbe> {
        use rapier3d::{
            parry::query::ShapeCastOptions,
            prelude::{Collider, QueryFilter},
        };
        super::finite(center)?;
        let down = super::direction(up.map(|v| -v), support_distance_m)?;
        let rotation = UnitQuaternion::rotation_between(&Vector3::y(), &-down)
            .ok_or_else(|| bad("unsupported inverted original elevator up"))?;
        let pose = Isometry3::from_parts(Translation3::from(Vector3::from(center)), rotation);
        let shape = capsule.shape()?;
        let predicate = |h, c: &Collider| self.permits(h, c, filter);
        let query = QueryFilter {
            predicate: Some(&predicate),
            ..Default::default()
        };
        let mut penetrating = Vec::new();
        self.query.intersections_with_shape(
            &self.bodies,
            &self.colliders,
            &pose,
            shape.as_ref(),
            query,
            |h| {
                penetrating.push(
                    self.record(h)
                        .expect("internal physics handle")
                        .data
                        .collider_id
                        .clone(),
                );
                true
            },
        );
        penetrating.sort();
        let support = self
            .query
            .cast_shape(
                &self.bodies,
                &self.colliders,
                &pose,
                &down,
                shape.as_ref(),
                ShapeCastOptions {
                    max_time_of_impact: support_distance_m,
                    target_distance: 0.0,
                    stop_at_penetration: true,
                    compute_impact_geometry_on_penetration: true,
                },
                query,
            )
            .map(|(h, hit)| CarriedCapsuleSupport {
                source: self
                    .record(h)
                    .expect("internal physics handle")
                    .data
                    .collider_id
                    .clone(),
                distance_m: hit.time_of_impact,
                normal: xyz(*hit.normal1),
            });
        Ok(CarriedCapsuleProbe {
            penetrating,
            support,
        })
    }
}

pub struct HangarDepartureMotion {
    graph: BTreeMap<String, RawTransform>,
    active: BTreeMap<String, bool>,
    shapes: Vec<SourceCollider>,
    clips: BTreeMap<String, Clip>,
    landed: Matrix,
    pub callback_s: f64,
    pub visual_exit_s: f64,
    pub clip_end_s: f64,
}
#[derive(Clone, Copy)]
struct WorldPose {
    world: Matrix4<f64>,
    active: bool,
}
fn from_rows(rows: Matrix) -> Matrix4<f64> {
    Matrix4::from_fn(|i, j| rows[i][j])
}
fn rows(m: Matrix4<f64>) -> Matrix {
    std::array::from_fn(|i| std::array::from_fn(|j| m[(i, j)]))
}
fn q_axis(axis: Vector3<f64>, degrees: f64) -> UnitQuaternion<f64> {
    UnitQuaternion::from_axis_angle(
        &rapier3d::na::Unit::new_normalize(axis),
        degrees.to_radians(),
    )
}
fn make_local(base: &RawTransform, d: Option<&Overrides>) -> R<Matrix4<f64>> {
    let mut p = base.position.array();
    let mut q = base.rotation.array();
    let mut s = base.scale.array();
    let mut e = None;
    if let Some(o) = d {
        if o.e.iter().any(Option::is_some) {
            verify(
                o.q.iter().all(Option::is_none) && o.e.iter().all(Option::is_some),
                || "incomplete original Euler channel pack".into(),
            )?;
            e = Some(o.e.map(|x| x.expect("complete packed Euler")));
        }
        let fill = |dst: &mut [f64], src: &[Option<f64>]| -> R<()> {
            if src.iter().any(Option::is_some) {
                verify(src.iter().all(Option::is_some), || {
                    "incomplete original transform channel pack".into()
                })?;
                for (i, v) in src.iter().enumerate() {
                    dst[i] = v.expect("complete packed TRS");
                }
            }
            Ok(())
        };
        fill(&mut p, &o.p)?;
        fill(&mut q, &o.q)?;
        fill(&mut s, &o.s)?;
    }
    let r = if let Some([ex, ey, ez]) = e {
        q_axis(Vector3::y(), ey) * q_axis(Vector3::x(), ex) * q_axis(Vector3::z(), ez)
    } else {
        let raw = Quaternion::new(q[3], q[0], q[1], q[2]);
        verify(raw.norm() >= 1e-8, || {
            format!("singular source rotation {}", base.id)
        })?;
        UnitQuaternion::new_normalize(raw)
    };
    let m = Translation3::new(p[0], p[1], p[2]).to_homogeneous()
        * r.to_homogeneous()
        * Matrix4::new_nonuniform_scaling(&Vector3::from(s));
    verify(affine(&rows(m)), || format!("bad native TRS {}", base.id))?;
    Ok(m)
}
struct Evaluation<'a> {
    source: &'a HangarDepartureMotion,
    overrides: BTreeMap<&'a str, Overrides>,
    is_active: BTreeMap<&'a str, bool>,
    enabled: BTreeMap<&'a str, bool>,
    public_values: BTreeMap<(String, String), f64>,
    visited: BTreeMap<String, WorldPose>,
}
impl<'a> Evaluation<'a> {
    fn world(&mut self, id: &str, depth: usize) -> R<WorldPose> {
        if let Some(w) = self.visited.get(id) {
            return Ok(*w);
        }
        verify(depth < 128, || {
            "cycle or depth limit in original ship ancestry".into()
        })?;
        let source = self.source;
        let base = source
            .graph
            .get(id)
            .ok_or_else(|| bad(format!("missing original Transform {id}")))?;
        let local = make_local(base, self.overrides.get(id))?;
        let go = &base.go.r#ref;
        let active = *self
            .is_active
            .get(go.as_str())
            .or_else(|| source.active.get(go))
            .ok_or_else(|| bad(format!("missing original GameObject {go}")))?;
        let m = if let Some(p) = &base.father {
            let parent = self.world(&p.r#ref, depth + 1)?;
            WorldPose {
                world: parent.world * local,
                active: parent.active && active,
            }
        } else {
            WorldPose {
                world: local,
                active,
            }
        };
        self.visited.insert(id.to_owned(), m);
        Ok(m)
    }
}
impl HangarDepartureMotion {
    pub fn load(asset_dir: impl AsRef<Path>) -> R<Self> {
        let dir = asset_dir.as_ref();
        let g: Graph = read(&dir.join("scene-graphs/level3.json"))?;
        let f: MotionFixture = read(&dir.join("original-crew-departure.json"))?;
        let b: RawColliderFixture = read(&dir.join("ship-collision-fixture/manifest.json"))?;
        verify(
            g.schema == 1
                && b.schema == 1
                && f.schema == 1
                && f.crew_root_transform == HULL
                && b.root == HULL
                && b.source_scene == "level3"
                && f.crew_animator_ref == "level3:4574"
                && f.start_of_round_source_id == "level3:6899"
                && f.departure.clip_ref == CLIPS[1]
                && f.departure.callback_name == "ElevatorFullyRunning"
                && f.departure.handler_object_ref == "level3:7498"
                && f.departure.callback_seconds as f32 == 12.9_f32
                && f.departure.clip_end_seconds as f32 == 14.983333587646484_f32
                && f.departure
                    .nominal_source_clip_time_at_normalized_exit_seconds
                    > f.departure.callback_seconds
                && f.departure
                    .nominal_source_clip_time_at_normalized_exit_seconds
                    < f.departure.clip_end_seconds
                && b.colliders.len() == SHAPES
                && f.source_pose_and_collision_snapshots.len() == 7,
            || {
                format!("wrong native HangarShip departure source: schema {:?}, root {:?}, ids {:?}, clip {:?}, times {:?}, rows {:?}", (g.schema,b.schema,f.schema),(f.crew_root_transform.as_str(),b.root.as_str(),b.source_scene.as_str()),(f.crew_animator_ref.as_str(),f.start_of_round_source_id.as_str()),(f.departure.clip_ref.as_str(),f.departure.callback_name.as_str(),f.departure.handler_object_ref.as_str()),(f.departure.callback_seconds,f.departure.nominal_source_clip_time_at_normalized_exit_seconds,f.departure.clip_end_seconds),(b.colliders.len(),f.source_pose_and_collision_snapshots.len()))
            },
        )?;
        let mut graph = BTreeMap::new();
        for t in g.transforms {
            verify(graph.insert(t.id.clone(), t).is_none(), || {
                "duplicate real Transform in level3".into()
            })?;
        }
        let mut active = BTreeMap::new();
        for go in g.game_objects {
            verify(active.insert(go.id, go.active).is_none(), || {
                "duplicate real GameObject in level3".into()
            })?;
        }
        let mut clips = BTreeMap::new();
        // Preserve only the three runtime states of the original departure;
        // source travel-only :1275 and unrelated :1260 aren't substituted.
        for clip in f
            .motion_clips
            .into_iter()
            .filter(|c| CLIPS.contains(&c.source_id.as_str()))
        {
            verify(clip.end_s.is_finite() && clip.end_s > 0., || {
                "bad original hull motion duration".into()
            })?;
            for track in &clip.tracks {
                let base = graph
                    .get(&track.transform_id)
                    .ok_or_else(|| bad("clip target absent from authored level3 graph"))?;
                verify(
                    base.go.r#ref == track.game_object_id
                        && track.source_before_first_key_value.is_finite()
                        && track.keys.windows(2).all(|k| k[0].time < k[1].time)
                        && track.keys.iter().all(|k| {
                            k.time.is_finite() && k.coefficients.iter().all(|v| v.is_finite())
                        }),
                    || {
                        format!(
                            "invalid original curve component {}",
                            track.source_component_id
                        )
                    },
                )?;
            }
            verify(clips.insert(clip.source_id.clone(), clip).is_none(), || {
                "duplicate native departure clip".into()
            })?;
        }
        verify(
            clips.len() == 3 && clips[CLIPS[1]].end_s == f.departure.clip_end_seconds,
            || "native hull state clip is missing or changed".into(),
        )?;
        let mut m = Self {
            graph,
            active,
            shapes: b.colliders,
            clips,
            landed: rows(Matrix4::identity()),
            callback_s: f.departure.callback_seconds,
            visual_exit_s: f
                .departure
                .nominal_source_clip_time_at_normalized_exit_seconds,
            clip_end_s: f.departure.clip_end_seconds,
        };
        m.landed = m.sample(CLIPS[0], 0., None)?.hull_world_unity;
        for s in f.source_pose_and_collision_snapshots {
            let got = m.sample(&s.source_clip, s.source_time_s, None)?;
            verify(
                (from_rows(got.hull_world_unity) - from_rows(s.crew_hull_matrix_unity)).norm()
                    < 2e-5,
                || format!("source hull pose does not match {}", s.phase_label),
            )?;
            verify(
                got.colliders.len() == s.authored_clip_collider_pose.len(),
                || format!("incomplete source collider capture {}", s.phase_label),
            )?;
            for e in s.authored_clip_collider_pose {
                let a = got
                    .collider(&e.source_id)
                    .ok_or_else(|| bad("captured original collider missing"))?;
                verify(
                    a.enabled == e.enabled
                        && a.hierarchy_active == e.hierarchy_active
                        && a.trigger == e.is_trigger
                        && (0..3)
                            .all(|i| (a.unity_world[i][3] - e.world_origin_unity[i]).abs() < 2e-5),
                    || format!("source shape mismatch {} {}", s.phase_label, e.source_id),
                )?;
            }
        }
        Ok(m)
    }
    pub fn clip_end(&self, id: &str) -> Option<f64> {
        self.clips.get(id).map(|c| c.end_s)
    }
    pub fn sample(
        &self,
        clip_id: &str,
        t: f64,
        hatch: Option<&DoorCollisionFrame>,
    ) -> R<DepartureHullFrame> {
        let c = self
            .clips
            .get(clip_id)
            .ok_or_else(|| bad("not an original HangarShip departure state"))?;
        verify(t.is_finite() && t >= 0. && t <= c.end_s, || {
            "original HangarShip clip sample out of range".into()
        })?;
        let mut eval = Evaluation {
            source: self,
            overrides: BTreeMap::new(),
            is_active: BTreeMap::new(),
            enabled: BTreeMap::new(),
            public_values: BTreeMap::new(),
            visited: BTreeMap::new(),
        };
        for c in &c.tracks {
            let v = c.at(t);
            verify(v.is_finite(), || {
                "nonfinite original HangarShip curve".into()
            })?;
            match c.property.as_str() {
                "localPosition" | "localEulerAngles" | "localRotation" | "localScale" => {
                    let o = eval.overrides.entry(c.transform_id.as_str()).or_default();
                    let p = match c.property.as_str() {
                        "localPosition" => &mut o.p[..],
                        "localEulerAngles" => &mut o.e[..],
                        "localRotation" => &mut o.q[..],
                        _ => &mut o.s[..],
                    };
                    Overrides::index(p, &c.axis, v)?;
                }
                "activeSelf" | "enabled" | "HDRP.m_Intensity" | "native_material_pptr_index" => {
                    if c.property == "activeSelf" {
                        eval.is_active.insert(&c.game_object_id, v != 0.);
                    }
                    if c.property == "enabled" {
                        eval.enabled.insert(&c.source_component_id, v != 0.);
                    }
                    eval.public_values
                        .insert((c.source_component_id.clone(), c.property.clone()), v);
                }
                other => return Err(bad(format!("unproved original departure channel {other}"))),
            }
        }
        let hull = eval.world(HULL, 0)?.world;
        let landed_inverse = from_rows(self.landed)
            .try_inverse()
            .ok_or_else(|| bad("bad original landed hull transform"))?;
        let hatch_translation = hull * landed_inverse;
        if hatch.is_some() {
            // The independent authored door root :2358 does not animate in this main
            // hull controller. Ensure it stays identity relative to :2750.
            let d = eval.world(DOOR_ROOT, 0)?.world;
            verify((hull - d).norm() < 1e-8, || {
                "original independent hatch anchor changed".into()
            })?;
        }
        let mut colliders = Vec::with_capacity(SHAPES);
        for b in &self.shapes {
            let origin = eval.world(&b.transform_id, 0)?;
            let unity_world = if let Some(pose) =
                hatch.and_then(|d| d.poses.iter().find(|p| p.collider_id == b.collider_id))
            {
                verify(pose.transform_id == b.transform_id, || {
                    "independent hatch transform does not match real collider".into()
                })?;
                rows(hatch_translation * from_rows(pose.unity_world))
            } else {
                rows(origin.world)
            };
            let enabled = eval
                .enabled
                .get(b.collider_id.as_str())
                .copied()
                .unwrap_or(b.fields.enabled);
            colliders.push(DepartureColliderPose {
                collider_id: b.collider_id.clone(),
                source_transform: b.transform_id.clone(),
                unity_world,
                enabled,
                hierarchy_active: origin.active,
                trigger: b.fields.trigger,
                native_bounds: None,
            });
        }
        let mut anchors = BTreeMap::new();
        for id in [
            "level3:2750",
            "level3:2329",
            "level3:2484",
            "level3:2592",
            "level3:2489",
            "level3:4268",
        ] {
            // :4268 is collider, not Transform, do not misbind it as a pose.
            if let Some(t) = self.graph.get(id) {
                anchors.insert(t.id.clone(), rows(eval.world(&t.id, 0)?.world));
            }
        }
        Ok(DepartureHullFrame {
            clip_source_id: clip_id.into(),
            time_s: t,
            hull_world_unity: rows(hull),
            landed_hull_world_unity: self.landed,
            colliders,
            transformed_actor_anchors: anchors,
            source_active_or_equipment: eval.public_values,
        })
    }
    /// Validate every collider and new geometry before committing the one same-clock frame.
    /// No public arbitrary world pose mutator is provided.
    pub fn apply(
        &self,
        world: &mut ShipCollision,
        clip_id: &str,
        t: f64,
        hatch: Option<&DoorCollisionFrame>,
    ) -> R<DepartureHullFrame> {
        let mut sample = self.sample(clip_id, t, hatch)?;
        sample.boarded_transport()?;
        verify(
            world.source_scene == "level3" && world.root == HULL && world.imported.len() == SHAPES,
            || "departure not bound to native HangarShip collision".into(),
        )?;
        let mut staged = Vec::with_capacity(SHAPES);
        let mut seen = BTreeSet::new();
        for (pose, source) in sample.colliders.iter_mut().zip(self.shapes.iter()) {
            verify(
                seen.insert(&pose.collider_id) && affine(&pose.unity_world),
                || "invalid source hull pose row".into(),
            )?;
            let h = *world
                .by_id
                .get(&pose.collider_id)
                .ok_or_else(|| bad("original hull collider missing in Rapier"))?;
            let i = *world
                .by_handle
                .get(&h)
                .ok_or_else(|| bad("missing original hull Rapier handle mapping"))?;
            let entry = &world.imported[i].data;
            verify(
                entry.collider_id == source.collider_id
                    && entry.transform_id == pose.source_transform
                    && entry.game_object_id == source.game_object_id
                    && entry.layer == source.layer
                    && entry.kind == source.kind
                    && entry.unity_world == source.unity_world
                    && entry.fields.trigger == pose.trigger,
                || {
                    format!(
                        "source collision registered wrong original hull collider {}",
                        entry.collider_id
                    )
                },
            )?;
            let old = world
                .colliders
                .get(h)
                .ok_or_else(|| bad("original hull collider lost"))?;
            let shape = if entry.kind == "BoxCollider" {
                let mut row = entry.clone();
                row.unity_world = pose.unity_world;
                box_builder(&row)?.0.build()
            } else if entry.kind == "MeshCollider" {
                let baseline = from_rows(entry.unity_world);
                let d = from_rows(pose.unity_world)
                    * baseline
                        .try_inverse()
                        .ok_or_else(|| bad("singular original baked MeshCollider"))?;
                let rot: Matrix3<f64> = d.fixed_view::<3, 3>(0, 0).into_owned();
                verify(
                    (rot.transpose() * rot - Matrix3::identity()).norm() < 2e-6
                        && (rot.determinant() - 1.).abs() < 2e-6,
                    || {
                        format!(
                            "nonrigid update would change exact source mesh {}",
                            entry.collider_id
                        )
                    },
                )?;
                let mv = Translation3::new(d[(0, 3)] as f32, d[(1, 3)] as f32, d[(2, 3)] as f32);
                let q = UnitQuaternion::from_rotation_matrix(&Rotation3::from_matrix_unchecked(
                    rot.cast::<f32>(),
                ));
                let mut c: Collider = old.clone();
                c.set_position(Isometry3::from_parts(mv, q));
                c
            } else {
                return Err(bad("unexpected hull collider kind"));
            };
            let a = shape.compute_aabb();
            let bounds = [xyz(a.mins.coords), xyz(a.maxs.coords)];
            pose.native_bounds = Some(bounds);
            staged.push((h, i, bounds, shape, pose.effective_active()));
        }
        for (h, i, bounds, c, active) in staged {
            let old = world
                .colliders
                .get_mut(h)
                .expect("all original hull handles verified");
            old.set_position(*c.position());
            old.set_shape(c.shared_shape().clone());
            old.set_enabled(active);
            world.imported[i].bounds = bounds;
        }
        world.authored_departure_sample_applied = true;
        world.query.update(&world.colliders);
        Ok(sample)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{door::HangarDoorAnimation, CollisionFilter, TriggerPolicy};
    fn local() -> &'static Path {
        Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../assets"))
    }
    fn native() -> (ShipCollision, HangarDepartureMotion) {
        (
            ShipCollision::load(local().join("ship-collision-fixture/manifest.json")).unwrap(),
            HangarDepartureMotion::load(local()).unwrap(),
        )
    }
    fn sensor_result(w: &ShipCollision, id: &str, b: [Vec3; 2]) -> bool {
        let start = [
            (b[0][0] + b[1][0]) * 0.5,
            (b[0][1] + b[1][1]) * 0.5,
            b[1][2] + 0.3,
        ];
        let f = CollisionFilter {
            only_source: Some(id),
            triggers: TriggerPolicy::Only,
            ..Default::default()
        };
        w.raycast(start, [0., 0., -1.], b[1][2] - b[0][2] + 1., f)
            .unwrap()
            .is_some()
    }
    #[test]
    fn exact_authoritative_hull_updates_all_117_and_can_enable_native_dormant_sensor() {
        let (mut w, m) = native();
        let static_ship_bounds = w.world_bounds("level3:4288").unwrap();
        let static_closed_door = w.world_bounds("level3:4230").unwrap();
        assert!(sensor_result(&w, "level3:4288", static_ship_bounds));
        assert!(!w.source("level3:4230").unwrap().0.fields.enabled);
        assert!(!sensor_result(&w, "level3:4230", static_closed_door));
        let p = m.apply(&mut w, CLIPS[1], m.callback_s, None).unwrap();
        assert_eq!(p.colliders.len(), 117);
        assert_eq!(
            p.colliders.iter().filter(|c| c.effective_active()).count(),
            111
        );
        assert!((p.hull_world_unity[0][3] - 121.128770828).abs() < 2e-6);
        assert!((p.hull_world_unity[1][3] - 61.656627178).abs() < 2e-6);
        assert!(p.translation_since_landed().is_ok());
        let next = p.collider("level3:4230").unwrap();
        assert!(next.effective_active());
        assert!(!w.source("level3:4230").unwrap().0.fields.enabled);
        assert!(sensor_result(
            &w,
            "level3:4230",
            next.native_bounds.unwrap()
        ));
        assert!(!sensor_result(&w, "level3:4288", static_ship_bounds));
        assert!(sensor_result(
            &w,
            "level3:4288",
            p.collider("level3:4288").unwrap().native_bounds.unwrap()
        ));
        let committed = w.world_bounds("level3:4288").unwrap();
        assert!(m.apply(&mut w, CLIPS[1], f64::NAN, None).is_err());
        assert!(m
            .apply(&mut w, "sharedassets3.assets:1275", 0., None)
            .is_err());
        assert_eq!(w.world_bounds("level3:4288"), Some(committed));
        let returned = m.apply(&mut w, CLIPS[2], 0., None).unwrap();
        assert_eq!(
            returned
                .colliders
                .iter()
                .filter(|c| c.effective_active())
                .count(),
            107
        );
        assert!(sensor_result(&w, "level3:4288", static_ship_bounds));
        assert!(returned
            .translation_since_landed()
            .unwrap()
            .iter()
            .all(|n| n.abs() < 1e-6));
    }
    #[test]
    fn march_departure_real_external_clearance_profile() {
        let (ship,m)=native();
        let moon=ShipCollision::load_march(local().join("march-world-fixture/collision-manifest.json")).unwrap();
        let player=ship.original_player_capsule("level3:4687").unwrap();
        let f=moon.filter_for_unity_layer(player.layer,TriggerPolicy::Exclude).unwrap();
        let candidates=[
          ("actual-native-switch",[8.182443,1.4872766,-14.431206]),
          ("authored-lever-release",[8.835285,1.4858,-14.576719]),
          ("inside-aisle",[6.423394,1.492,-14.563448])
        ];
        for (name,base) in candidates{
            let mut first=None;let mut last=None;let mut hits=0;let mut deepest=0.0_f32;let mut widest=None;
            for i in 0..=130 {
                let t=f64::from(i)*0.1;
                if t>m.callback_s {break}
                let s=m.sample(CLIPS[1],t,None).unwrap();let basis=s.boarded_transport().unwrap();
                let p=basis.point(base);let u=basis.direction([0.,1.,0.]);
                let probe=moon.probe_carried_capsule(p,u,player.dimensions,0.008,f).unwrap();
                if !probe.penetrating.is_empty() || probe.support.is_some(){
                    first.get_or_insert(t);last=Some(t);hits+=1;
                    let mut resolved=None;
                    for k in 1..=20{
                        let offset=k as f32*0.05;let q=std::array::from_fn(|a|p[a]+u[a]*offset);
                        let pr=moon.probe_carried_capsule(q,u,player.dimensions,0.008,f).unwrap();
                        if pr.penetrating.is_empty() && pr.support.is_none(){resolved=Some(offset);break}
                    }
                    if let Some(r)=resolved {if r>deepest{deepest=r;widest=Some((t,p,probe.penetrating,probe.support.map(|v|v.source)));}}
                    else {deepest=1.05;widest=Some((t,p,probe.penetrating,probe.support.map(|v|v.source)));}
                }
            }
            eprintln!("MARCH profile {name} obstruction samples={hits} first={first:?} last={last:?} up clearance={deepest:.3} peak={widest:?}");
        }
    }
    #[test]
    fn original_hatch_local_animation_and_hull_translation_compose_exactly_once() {
        let (mut w, m) = native();
        let door =
            HangarDoorAnimation::load(local().join("original-ship-door-curves.json")).unwrap();
        let frame = w
            .apply_hangar_door_clip(&door, "ShipDoorOpen", 0.6833333373069763)
            .unwrap();
        let before = frame
            .poses
            .iter()
            .find(|p| p.collider_id == "level3:4214")
            .unwrap();
        let result = m.apply(&mut w, CLIPS[1], 5., Some(&frame)).unwrap();
        let after = result.collider("level3:4214").unwrap();
        let shift = result.translation_since_landed().unwrap();
        for j in 0..3 {
            assert!((after.unity_world[j][3] - before.unity_world[j][3] - shift[j]).abs() < 2e-5);
            for k in 0..3 {
                assert!((after.unity_world[j][k] - before.unity_world[j][k]).abs() < 2e-6);
            }
        }
    }
}
