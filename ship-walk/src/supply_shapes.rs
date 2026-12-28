//! Evaluate the original ItemShip transform bindings only. Source clip values are not Unity blends.
use super::{check, source::json_file, Path, F};
use std::collections::{BTreeMap, BTreeSet};

type Matrix = [[f64; 4]; 4];
type Coord = [f64; 3];
type Quaternion = [f64; 4];
const ROOT: &str = "level4:1466";
const SLOTS: [&str; 4] = ["level4:1738", "level4:1405", "level4:1500", "level4:2121"];
const RENDERS: [(&str, &str); 9] = [
    ("level4:3393", "level4:2505"),
    ("level4:3492", "level4:2420"),
    ("level4:3270", "level4:2631"),
    ("level4:3359", "level4:2318"),
    ("level4:3311", "level4:2679"),
    ("level4:3365", "level4:2590"),
    ("level4:3416", "level4:2176"),
    ("level4:3461", "level4:2443"),
    ("level4:3331", "level4:2151"),
];
const BOXES: [(&str, &str); 5] = [
    ("level4:4380", "level4:1466"),
    ("level4:4590", "level4:1963"),
    ("level4:4612", "level4:2011"),
    ("level4:4785", "level4:2151"),
    ("level4:4786", "level4:2151"),
];

#[derive(Clone, Debug)]
pub struct SupplyRenderPose {
    pub renderer_id: &'static str,
    pub transform_id: &'static str,
    pub unity_world: Matrix,
    pub visible: bool,
}
#[derive(Clone, Debug)]
pub struct SupplyRenderFrame {
    pub clip_source_id: &'static str,
    pub seconds: f32,
    pub render_parts: Vec<SupplyRenderPose>,
    /// Real unit-world root shared by :4808 AudioSource and :4380 BoxCollider, not a visible leaf.
    pub audio_source_world: [f32;3],
}
#[derive(Clone, Debug)]
pub(crate) struct SupplyBodyPose {
    pub collider_id: &'static str,
    pub transform_id: &'static str,
    pub unity_world: Matrix,
    pub active: bool,
}
pub(crate) struct GeometrySample {
    pub render: SupplyRenderFrame,
    pub boxes: Vec<SupplyBodyPose>,
    pub slots: [Coord; 4],
}
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum TrackKind {
    Translation,
    Quaternion,
    Scale,
    Euler,
    Active,
}
struct Channel {
    target: String,
    kind: TrackKind,
    axis: usize,
    before: f64,
    keys: Vec<(f64, [f64; 4])>,
}
struct Clip {
    channels: Vec<Channel>,
    end: f64,
}
#[derive(Clone, Copy)]
struct Transform {
    position: Coord,
    rotation: Quaternion,
    scale: Coord,
    active: bool,
}
struct Parent {
    id: String,
    local: Transform,
}
type Chain = Vec<Parent>;
pub(crate) struct SupplyMotion {
    clips: BTreeMap<&'static str, Clip>,
    render_chains: Vec<Chain>,
    box_chains: Vec<Chain>,
    slot_chains: Vec<Chain>,
}
use serde_json::Value;

fn n(v: &Value) -> F<f64> {
    v.as_f64()
        .filter(|n| n.is_finite() && n.abs() < 1e9)
        .ok_or("invalid original ItemShip scalar".into())
}
fn txt<'a>(v: &'a Value) -> F<&'a str> {
    v.as_str().ok_or("missing original ItemShip text".into())
}
fn xyz(v: &Value) -> F<Coord> {
    Ok([n(&v["x"])?, n(&v["y"])?, n(&v["z"])?])
}
fn chain(v: &Value, end: &str) -> F<Chain> {
    let rows = v.as_array().ok_or("missing original ItemShip ancestry")?;
    check(
        (3..=12).contains(&rows.len())
            && rows[2]["id"] == ROOT
            && rows.last().is_some_and(|x| x["id"] == end),
        "wrong original ItemShip ancestry",
    )?;
    rows.iter()
        .map(|r| {
            let q = &r["localRotation"];
            Ok(Parent {
                id: txt(&r["id"])?.into(),
                local: Transform {
                    position: xyz(&r["localPosition"])?,
                    rotation: [n(&q["x"])?, n(&q["y"])?, n(&q["z"])?, n(&q["w"])?],
                    scale: xyz(&r["localScale"])?,
                    active: r["active"]
                        .as_bool()
                        .ok_or("bad original scene activeSelf")?,
                },
            })
        })
        .collect()
}
fn binding(value: &Value, key: &str, id: &str) -> F<Value> {
    let rows = value
        .as_array()
        .ok_or("missing original ItemShip bindings")?;
    let mut candidates = rows.iter().filter(|r| r[key] == id);
    let r = candidates
        .next()
        .ok_or("unresolved original ItemShip binding")?
        .clone();
    check(
        candidates.next().is_none(),
        "duplicate original ItemShip binding",
    )?;
    Ok(r)
}
impl SupplyMotion {
    pub fn load(original_assets: &Path) -> F<Self> {
        let path = original_assets.join("original-dropship-motion.json");
        check(
            std::fs::metadata(&path)?.len() <= 3_000_000,
            "oversized original ItemShip motion fixture",
        )?;
        let j = json_file(&path)?;
        check(
            j["schema"] == 1
                && j["dropship_source_id"] == "level4:4982"
                && j["animator_source_id"] == "level4:4831"
                && j["controller_source_id"] == "sharedassets4.assets:180"
                && j["animation_root_transform_id"] == ROOT
                && j["source_interact_trigger"]["go_source_id"] == "level4:653"
                && j["source_interact_trigger"]["transform_id"] == "level4:2011"
                && j["source_interact_trigger"]["tag"] == "InteractTrigger"
                && j["source_interact_trigger"]["layer"] == 9
                && j["source_interact_trigger"]["physical_box_source_id"] == "level4:4612"
                && j["managed_spawn_evidence"]["props_container"]["transform_id"] == "level3:2596",
            "source ItemShip motion/trigger/parent binding mismatch",
        )?;
        let mut clips = BTreeMap::new();
        for (source_ref, name) in [
            ("sharedassets4.assets:151", "ItemShipIdleGone"),
            ("sharedassets4.assets:152", "ItemShipLand"),
            ("sharedassets4.assets:154", "ItemShipOpenDoors"),
            ("sharedassets4.assets:153", "ItemShipLeave"),
        ] {
            let r = binding(&j["motion_clips"], "source_id", source_ref)?;
            check(
                r["name"] == name && n(&r["start_s"])? == 0.,
                "wrong source ItemShip clip name/start",
            )?;
            let end = n(&r["end_s"])?;
            check((0.1..=15.).contains(&end), "invalid original clip end")?;
            let channels = r["source_channels"]
                .as_array()
                .ok_or("missing original ItemShip channels")?;
            check(channels.len() <= 48, "too many original ItemShip channels")?;
            let mut rows = Vec::new();
            let mut unique = BTreeSet::new();
            for a in channels {
                let kind = match txt(&a["property"])? {
                    "localPosition" => TrackKind::Translation,
                    "localRotation" => TrackKind::Quaternion,
                    "localScale" => TrackKind::Scale,
                    "localEulerAngles" => TrackKind::Euler,
                    "activeSelf" => TrackKind::Active,
                    // Non-transform authored light/audio not ported by this sampler.
                    "lightEnabled" | "audioVolume" => continue,
                    _ => continue,
                };
                let axis = match txt(&a["axis"])? {
                    "x" => 0,
                    "y" => 1,
                    "z" => 2,
                    "w" if kind == TrackKind::Quaternion => 3,
                    "*" if kind == TrackKind::Active => 0,
                    _ => return Err("invalid original ItemShip channel axis".into()),
                };
                let target = txt(&a["transform_id"])?;
                check(
                    target.starts_with("level4:") && unique.insert((target, kind, axis)),
                    "wrong or duplicate source transform track",
                )?;
                let before = n(&a["initial_sentinel_or_constant"])?;
                let vector = a["keys"]
                    .as_array()
                    .ok_or("missing original ItemShip scalar key array")?;
                check(
                    vector.len() < 2000 && matches!(txt(&a["encoding"])?, "streamed" | "constant"),
                    "unsupported ItemShip key encoding",
                )?;
                let mut keys = Vec::new();
                for k in vector {
                    let t = n(&k["time"])?;
                    check(
                        t >= 0.
                            && t <= end + 0.001
                            && keys.last().is_none_or(|(prev, _)| t > *prev),
                        "out-of-order ItemShip key",
                    )?;
                    let c = k["coefficients"]
                        .as_array()
                        .ok_or("missing ItemShip cubic coefficients")?;
                    check(c.len() == 4, "wrong source ItemShip cubic order")?;
                    keys.push((t, [n(&c[0])?, n(&c[1])?, n(&c[2])?, n(&c[3])?]));
                }
                check(
                    !rows.iter().any(|c: &Channel| {
                        c.target == target
                            && matches!(
                                (c.kind, kind),
                                (TrackKind::Euler, TrackKind::Quaternion)
                                    | (TrackKind::Quaternion, TrackKind::Euler)
                            )
                    }),
                    "ambiguous quaternion/Euler ItemShip track",
                )?;
                rows.push(Channel {
                    target: target.into(),
                    kind,
                    axis,
                    before,
                    keys,
                });
            }
            clips.insert(
                source_ref,
                Clip {
                    channels: rows,
                    end,
                },
            );
        }
        let render_chains = RENDERS
            .iter()
            .map(|(r, t)| {
                let row = binding(&j["render_bindings"], "renderer_id", r)?;
                check(
                    row["transform_id"] == *t,
                    "source ItemShip renderer owner mismatch",
                )?;
                chain(&row["sourceAncestry"], t)
            })
            .collect::<F<Vec<_>>>()?;
        let box_chains = BOXES
            .iter()
            .map(|(id, t)| {
                let row = binding(&j["native_collider_bindings"], "collider_id", id)?;
                check(
                    row["transform_id"] == *t
                        && row["type"] == "BoxCollider"
                        && row["fields"]["m_Enabled"] == true,
                    "source ItemShip BoxCollider owner mismatch",
                )?;
                chain(&row["ancestry"], t)
            })
            .collect::<F<Vec<_>>>()?;
        let slot_chains = SLOTS
            .iter()
            .enumerate()
            .map(|(i, id)| {
                let row = binding(&j["ordered_source_slots"], "transform_id", id)?;
                check(row["index"] == i, "source ItemShip slot order mismatch")?;
                chain(&row["scene_authored_ancestry"], id)
            })
            .collect::<F<Vec<_>>>()?;
        Ok(Self {
            clips,
            render_chains,
            box_chains,
            slot_chains,
        })
    }
    pub fn sample(&self, source_ref: &'static str, seconds: f32) -> F<GeometrySample> {
        let clip = self
            .clips
            .get(source_ref)
            .ok_or("unsupported original ItemShip clip")?;
        let t = f64::from(seconds);
        check(
            (0.0..=clip.end + 0.000001).contains(&t),
            "out-of-range ItemShip physical pose request",
        )?;
        let evaluate = |a: &Channel| {
            if let Some(i) = a.keys.partition_point(|(at, _)| *at <= t).checked_sub(1) {
                let (at, [a, b, c, d]) = a.keys[i];
                let s = t - at;
                ((a * s + b) * s + c) * s + d
            } else {
                a.before
            }
        };
        let build = |chain: &Chain| -> F<(Matrix, bool)> {
            let mut world = identity();
            let mut visible = true;
            for x in chain {
                let mut trs = x.local;
                let mut euler = None;
                for a in clip.channels.iter().filter(|a| a.target == x.id) {
                    let v = evaluate(a);
                    check(
                        v.is_finite() && v.abs() < 1e6,
                        "invalid sampled ItemShip source channel",
                    )?;
                    match a.kind {
                        TrackKind::Translation => trs.position[a.axis] = v,
                        TrackKind::Quaternion => trs.rotation[a.axis] = v,
                        TrackKind::Scale => trs.scale[a.axis] = v,
                        TrackKind::Euler => euler.get_or_insert([0.; 3])[a.axis] = v,
                        TrackKind::Active => {
                            check(v == 0. || v == 1., "original activeSelf not discrete")?;
                            trs.active = v == 1.;
                        }
                    }
                }
                if let Some([x, y, z]) = euler {
                    trs.rotation = euler_zxy(x, y, z);
                }
                world = matrix_mul(world, trs.matrix()?);
                visible &= trs.active;
            }
            Ok((world, visible))
        };
        let render_parts = RENDERS
            .iter()
            .zip(&self.render_chains)
            .map(|(&(r, t), chain)| {
                let (unity_world, visible) = build(chain)?;
                Ok(SupplyRenderPose {
                    renderer_id: r,
                    transform_id: t,
                    unity_world,
                    visible,
                })
            })
            .collect::<F<Vec<_>>>()?;
        let boxes = BOXES
            .iter()
            .zip(&self.box_chains)
            .map(|(&(id, t), chain)| {
                let (unity_world, active) = build(chain)?;
                Ok(SupplyBodyPose {
                    collider_id: id,
                    transform_id: t,
                    unity_world,
                    active,
                })
            })
            .collect::<F<Vec<_>>>()?;
        let mut slots = [[0.; 3]; 4];
        for (p, chain) in slots.iter_mut().zip(&self.slot_chains) {
            let (m, _) = build(chain)?;
            *p = std::array::from_fn(|r| m[r][3]);
        }
        let emitter=boxes.iter().find(|b|b.collider_id=="level4:4380"&&b.transform_id=="level4:1466").ok_or("animated ItemShip AudioSource root absent")?;
        let audio_source_world=std::array::from_fn(|i|emitter.unity_world[i][3] as f32);
        Ok(GeometrySample {
            render: SupplyRenderFrame {
                audio_source_world,
                clip_source_id: source_ref,
                seconds,
                render_parts,
            },
            boxes,
            slots,
        })
    }
}
fn identity() -> Matrix {
    std::array::from_fn(|r| std::array::from_fn(|c| f64::from(r == c)))
}
fn matrix_mul(a: Matrix, b: Matrix) -> Matrix {
    std::array::from_fn(|r| std::array::from_fn(|c| (0..4).map(|i| a[r][i] * b[i][c]).sum()))
}
fn qmul([x, y, z, w]: Quaternion, [i, j, k, l]: Quaternion) -> Quaternion {
    [
        w * i + x * l + y * k - z * j,
        w * j - x * k + y * l + z * i,
        w * k + x * j - y * i + z * l,
        w * l - x * i - y * j - z * k,
    ]
}
fn euler_zxy(x: f64, y: f64, z: f64) -> Quaternion {
    let t = [x, y, z].map(|a| (a.to_radians() * 0.5).sin_cos());
    qmul(
        qmul([0., t[1].0, 0., t[1].1], [t[0].0, 0., 0., t[0].1]),
        [0., 0., t[2].0, t[2].1],
    )
}
impl Transform {
    fn matrix(self) -> F<Matrix> {
        let len = self.rotation.into_iter().map(|x| x * x).sum::<f64>().sqrt();
        check(
            len.is_finite()
                && len > 1e-6
                && self.scale.iter().all(|n| n.is_finite() && n.abs() > 1e-6),
            "invalid sampled ItemShip TRS",
        )?;
        let [x, y, z, w] = self.rotation.map(|v| v / len);
        let rot = [
            [
                1. - 2. * (y * y + z * z),
                2. * (x * y - z * w),
                2. * (x * z + y * w),
            ],
            [
                2. * (x * y + z * w),
                1. - 2. * (x * x + z * z),
                2. * (y * z - x * w),
            ],
            [
                2. * (x * z - y * w),
                2. * (y * z + x * w),
                1. - 2. * (x * x + y * y),
            ],
        ];
        let mut out = identity();
        for r in 0..3 {
            for c in 0..3 {
                out[r][c] = rot[r][c] * self.scale[c];
            }
            out[r][3] = self.position[r];
        }
        Ok(out)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn original_item_ship_pose_matches_exact_source_event_and_track_endpoints() -> F<()> {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../assets");
        let s = SupplyMotion::load(&path)?;
        let j = json_file(&path.join("original-dropship-motion.json"))?;
        let mut count = 0;
        for row in j["world_pose_snapshots"]
            .as_array()
            .ok_or("missing ItemShip QA samples")?
        {
            let Some((&src, _)) = s.clips.iter().find(|(&k, _)| row["clip_source_id"] == k) else {
                continue;
            };
            let t = n(&row["time_s"])? as f32;
            let f = s.sample(src, t)?;
            assert_eq!(f.render.render_parts.len(), 9);
            assert_eq!(f.boxes.len(), 5);
            let targets = &row["targets"];
            for (&id, p) in SLOTS.iter().zip(f.slots) {
                for (i, p) in p.into_iter().enumerate() {
                    assert!(
                        (n(&targets[id]["unity_world_position"][i])? - p).abs() < 2e-6,
                        "{src} {t} {id} axis {i}"
                    );
                }
            }
            for b in [&f.boxes[0], &f.boxes[2]] {
                assert!(b.active || b.collider_id == "level4:4612");
                for r in 0..4 {
                    for c in 0..4 {
                        assert!(
                            (n(&targets[b.transform_id]["unity_world_matrix"][r][c])?
                                - b.unity_world[r][c])
                                .abs()
                                < 2e-6,
                            "{src} {t} {}",
                            b.transform_id
                        );
                    }
                }
            }
            assert_eq!(f.render.clip_source_id, src);
            assert_eq!(f.render.seconds, t);
            if row["sample_role"] == "landed_callback_time" {
                let poses=f.boxes.iter().map(|b|serde_json::json!({"collider_id":b.collider_id,"transform_id":b.transform_id,"unity_world":b.unity_world,"active":b.active})).collect::<Vec<_>>();
                let report = serde_json::json!({"source_clip":src,"seconds":t,"boxes":poses});
                println!("SOURCE_LANDED_BOXES={report}");
            }
            count += 1;
        }
        assert_eq!(count, 9);
        let mut native = crate::ShipCollision::load_experimentation(
            path.join("experimentation-world-fixture/collision-manifest.json"),
        )?;
        let mut continuous = 0;
        for (&source, clip) in &s.clips {
            let end = clip.end as f32;
            for step in 0..=(end * 60.).ceil() as i32 {
                let pose = s.sample(source, (step as f32 / 60.).min(end))?;
                let inputs = pose
                    .boxes
                    .iter()
                    .map(|b| lre_original_physics::supply::ItemShipBoxPose {
                        collider_id: b.collider_id,
                        transform_id: b.transform_id,
                        unity_world: b.unity_world,
                        active: b.active,
                    })
                    .collect::<Vec<_>>();
                native.apply_item_ship_world_poses(&inputs)?;
                continuous += 1;
            }
        }
        assert!(
            continuous >= 800,
            "less than expected authored physical samples"
        );

        Ok(())
    }
}
