//! Mesh and curve evaluation for the privately supplied stock player LOD0.
//! The caller must choose the confirmed animation clip/clock; this is not a complete remote Animator state machine.
use glam::{EulerRot, Mat4, Quat, Vec3, Vec4};
use lre_original_replication::crew_motion::CrewPose;
use serde_json::Value as J;
use std::{collections::BTreeMap, fs, path::Path};
pub type R<T> = Result<T, String>;
const WHO: &str = "level3:6903";
const ROOT: &str = "level3:2876";
pub const JOINTS: usize = 43;
const STRIDE: usize = 72;
#[repr(C)]
#[derive(Clone, Copy, Debug, bytemuck::Zeroable, bytemuck::Pod)]
pub struct SkinIn {
    pub p: [f32; 4],
    pub n: [f32; 4],
    pub joints: [u32; 4],
    pub weights: [f32; 4],
}
#[repr(C)]
#[derive(Clone, Copy, Debug, bytemuck::Zeroable, bytemuck::Pod)]
pub struct SkinOut {
    pub p: [f32; 4],
    pub n: [f32; 4],
}
pub fn ck(ok: bool, why: &str) -> R<()> {
    if ok { Ok(()) } else { Err(why.into()) }
}
fn read(p: &Path, limit: usize) -> R<Vec<u8>> {
    let f = fs::File::open(p).map_err(|e| e.to_string())?;
    use std::io::Read;
    let mut data = Vec::new();
    f.take((limit as u64) + 1)
        .read_to_end(&mut data)
        .map_err(|e| e.to_string())?;
    ck(data.len() <= limit, "fixture exceeds length limit")?;
    Ok(data)
}
fn json(p: &Path) -> R<J> {
    serde_json::from_slice(&read(p, 16 * 1024 * 1024)?).map_err(|e| e.to_string())
}
fn arr(v: &J) -> R<&Vec<J>> {
    v.as_array().ok_or("expected array".into())
}
fn st(v: &J) -> R<&str> {
    v.as_str().ok_or("expected source identity".into())
}
fn nn(v: &J) -> R<usize> {
    v.as_u64()
        .and_then(|n| usize::try_from(n).ok())
        .ok_or("bad count".into())
}
fn f(v: &J) -> R<f32> {
    let n = v.as_f64().ok_or("expected scalar")? as f32;
    ck(n.is_finite(), "nonfinite scalar")?;
    Ok(n)
}
fn v3(v: &J) -> R<Vec3> {
    Ok(Vec3::new(f(&v["x"])?, f(&v["y"])?, f(&v["z"])?))
}
fn quat(v: &J) -> R<Quat> {
    let q = Quat::from_xyzw(f(&v["x"])?, f(&v["y"])?, f(&v["z"])?, f(&v["w"])?);
    ck(
        (q.length_squared() - 1.).abs() < 0.001,
        "nonunit source rotation",
    )?;
    Ok(q.normalize())
}
fn bytes<const N: usize>(b: &[u8], off: usize) -> R<[u8; N]> {
    let end = off.checked_add(N).ok_or("stream offset overflow")?;
    b.get(off..end)
        .ok_or("stream out of range".into())
        .map(|s| s.try_into().unwrap())
}
fn u16s(b: &[u8], o: usize) -> R<u16> {
    Ok(u16::from_le_bytes(bytes(b, o)?))
}
fn u32s(b: &[u8], o: usize) -> R<u32> {
    Ok(u32::from_le_bytes(bytes(b, o)?))
}
fn fs32(b: &[u8], o: usize) -> R<f32> {
    let x = f32::from_bits(u32s(b, o)?);
    ck(x.is_finite(), "nonfinite binary value")?;
    Ok(x)
}
#[derive(Clone, Copy)]
struct Trs {
    t: Vec3,
    q: Quat,
    s: Vec3,
}
impl Trs {
    fn matrix(self) -> Mat4 {
        Mat4::from_scale_rotation_translation(self.s, self.q, self.t)
    }
}
struct Node {
    parent: Option<usize>,
    rest: Trs,
}
fn add(
    id: &str,
    source: &serde_json::Map<String, J>,
    ids: &mut BTreeMap<String, usize>,
    nodes: &mut Vec<Node>,
    depth: usize,
) -> R<usize> {
    if let Some(&i) = ids.get(id) {
        return Ok(i);
    }
    ck(depth < 64, "cycle or excessively deep hierarchy")?;
    let row = source.get(id).ok_or("missing authored transform")?;
    ck(row["source_transform"] == id, "wrong authored node")?;
    let parent = st(&row["source_parent_transform"])?;
    let pi = if parent == ROOT {
        None
    } else {
        Some(add(parent, source, ids, nodes, depth + 1)?)
    };
    let i = nodes.len();
    nodes.push(Node {
        parent: pi,
        rest: Trs {
            t: v3(&row["localPosition"])?,
            q: quat(&row["localRotation"])?,
            s: v3(&row["localScale"])?,
        },
    });
    ids.insert(id.into(), i);
    Ok(i)
}
struct Scalar {
    before: f32,
    keys: Vec<[f32; 5]>,
}
impl Scalar {
    fn read(b: &[u8], offset: usize) -> R<Self> {
        let base = u32s(b, offset + 4)? as usize;
        let n = u32s(b, offset + 8)? as usize;
        ck(n <= 100000, "curve key limit")?;
        let mut keys: Vec<[f32;5]> = Vec::with_capacity(n);
        for i in 0..n {
            let p = base.checked_add(i * 20).ok_or("key offset overflow")?;
            let k = [
                fs32(b, p)?,
                fs32(b, p + 4)?,
                fs32(b, p + 8)?,
                fs32(b, p + 12)?,
                fs32(b, p + 16)?,
            ];
            if let Some(last) = keys.last() {
                ck(k[0] > (*last)[0], "unordered authored keys")?
            }
            keys.push(k);
        }
        Ok(Self {
            before: fs32(b, offset)?,
            keys,
        })
    }
    fn sample(&self, t: f32) -> f32 {
        let i = self.keys.partition_point(|k| k[0] <= t);
        if i == 0 {
            return self.before;
        }
        let k = self.keys[i - 1];
        if i == self.keys.len() {
            return k[4];
        }
        let d = t - k[0];
        ((k[1] * d + k[2]) * d + k[3]) * d + k[4]
    }
}
#[derive(Clone, Copy)]
enum Prop {
    Translation,
    Euler,
    Quaternion,
    Scale,
}
struct Track {
    node: usize,
    prop: Prop,
    curves: Vec<Scalar>,
}
struct Clip {
    tracks: Vec<Track>,
    pub start: f32,
    pub end: f32,
    looped: bool,
    ignored: usize,
}
impl Clip {
    fn apply(&self, local: &mut [Trs], seconds: f32) -> R<()> {
        ck(seconds.is_finite(), "nonfinite animation clock")?;
        let span = self.end - self.start;
        let t = self.start
            + if self.looped {
                seconds.rem_euclid(span)
            } else {
                seconds.clamp(0., span)
            };
        for track in &self.tracks {
            let cs = &track.curves;
            let x = cs[0].sample(t);
            let y = cs[1].sample(t);
            let z = cs[2].sample(t);
            let v = Vec3::new(x, y, z);
            ck(v.is_finite(), "nonfinite sampled body curve")?;
            let l = &mut local[track.node];
            match track.prop {
                Prop::Translation => l.t = v,
                Prop::Scale => l.s = v,
                Prop::Euler => {
                    l.q = Quat::from_euler(
                        EulerRot::YXZ,
                        y.to_radians(),
                        x.to_radians(),
                        z.to_radians(),
                    )
                }
                Prop::Quaternion => {
                    let w = cs[3].sample(t);
                    let q = Quat::from_xyzw(x, y, z, w);
                    ck(
                        q.is_finite() && q.length_squared() > 0.01,
                        "degenerate sampled quaternion",
                    )?;
                    l.q = q.normalize()
                }
            }
        }
        Ok(())
    }
}
pub struct RemoteBody {
    pub vertices: Vec<SkinIn>,
    pub uv: Vec<[f32; 2]>,
    pub tangents: Vec<[f32; 4]>,
    pub indices: Vec<u32>,
    nodes: Vec<Node>,
    joint_nodes: Vec<usize>,
    inverse_bind: Vec<Mat4>,
    clips: BTreeMap<String, Clip>,
    pub material_manifest: String,
    pub mesh_manifest_hash: String,
}
impl RemoteBody {
    pub fn load(root: &Path) -> R<Self> {
        let a = root.join("assets");
        let d = a.join("remote-player-body-fixture");
        let j = json(&d.join("manifest.json"))?;
        ck(
            j["schema"] == 1
                && j["source_player"] == WHO
                && j["source_renderer"] == "level3:4677"
                && j["source_mesh"] == "sharedassets1.assets:922"
                && j["source_material"] == "sharedassets1.assets:232"
                && j["source_root"] == ROOT,
            "unexpected private body source",
        )?;
        let m = &j["mesh"];
        ck(
            m["file"] == "body-lod0.skin"
                && m["vertex_stride"] == STRIDE as u64
                && m["bind_count"] == JOINTS as u64
                && m["source_blend_shapes"] == false,
            "unsupported source mesh format",
        )?;
        let n = nn(&m["vertex_count"])?;
        let c = nn(&m["index_count"])?;
        ck(
            (1..=500000).contains(&n) && c != 0 && c <= 3_000_000 && c % 3 == 0,
            "body mesh count limit",
        )?;
        let first = n * STRIDE;
        let bind = first + c * 4;
        ck(
            nn(&m["first_index"])? == first && nn(&m["bind_pose_stream"]["byte_offset"])? == bind,
            "source body stream layout",
        )?;
        let sec = arr(&m["sections"])?;
        ck(
            sec.len() == 1
                && sec[0]["slot"] == 0
                && sec[0]["first"] == 0
                && nn(&sec[0]["count"])? == c,
            "unexpected stock material sections",
        )?;
        let b = read(&d.join("body-lod0.skin"), bind + JOINTS * 64)?;
        ck(b.len() == bind + JOINTS * 64, "truncated body")?;
        let mut vertices = Vec::with_capacity(n);
        let mut uv = Vec::with_capacity(n);
        let mut tangents = Vec::with_capacity(n);
        for i in 0..n {
            let o = i * STRIDE;
            let mut ji = [0; 4];
            let mut ww = [0.; 4];
            let mut tt = [0.; 4];
            for k in 0..4 {
                ji[k] = u16s(&b, o + 48 + k * 2)? as u32;
                ww[k] = fs32(&b, o + 56 + k * 4)?;
                tt[k] = fs32(&b, o + 24 + k * 4)?;
                ck(
                    ji[k] < JOINTS as u32 && ww[k] >= 0.,
                    "invalid body influence",
                )?;
            }
            ck(
                (ww.iter().sum::<f32>() - 1.).abs() < 1e-4,
                "non-normalized body weights",
            )?;
            vertices.push(SkinIn {
                p: [fs32(&b, o)?, fs32(&b, o + 4)?, fs32(&b, o + 8)?, 1.],
                n: [fs32(&b, o + 12)?, fs32(&b, o + 16)?, fs32(&b, o + 20)?, 0.],
                joints: ji,
                weights: ww,
            });
            uv.push([fs32(&b, o + 40)?, fs32(&b, o + 44)?]);
            tangents.push(tt);
        }
        let mut indices = Vec::with_capacity(c);
        for i in 0..c {
            let idx = u32s(&b, first + i * 4)?;
            ck((idx as usize) < n, "body triangle outside mesh")?;
            indices.push(idx)
        }
        let mut inverse_bind = Vec::with_capacity(JOINTS);
        for i in 0..JOINTS {
            let mut col = [0.; 16];
            for r in 0..4 {
                for k in 0..4 {
                    col[k * 4 + r] = fs32(&b, bind + i * 64 + (r * 4 + k) * 4)?;
                }
            }
            let v = Mat4::from_cols_array(&col);
            ck(
                v.determinant().abs() > 1e-8 && v.is_finite(),
                "degenerate bind matrix",
            )?;
            inverse_bind.push(v);
        }
        let source = j["nodes"].as_object().ok_or("missing authored rig")?;
        ck(source.len() < 1024, "rig node limit")?;
        let mut ids = BTreeMap::new();
        let mut nodes = vec![];
        let mut joint_nodes = vec![];
        let bone_ids = arr(&j["bones"])?;
        ck(bone_ids.len() == JOINTS, "missing joint IDs")?;
        let mut seen = std::collections::BTreeSet::new();
        for bone in bone_ids {
            let s = st(bone)?;
            ck(seen.insert(s), "duplicate joint")?;
            joint_nodes.push(add(s, source, &mut ids, &mut nodes, 0)?)
        }
        let g = json(&a.join("original-player-animators.json"))?;
        let p = arr(&g["source_player_instances_and_bone_order"])?
            .iter()
            .find(|v| v["source_player"] == WHO)
            .ok_or("missing player authoring data")?;
        let r = arr(&p["skinned_renderers"])?
            .iter()
            .find(|v| v["player_field"] == "thisPlayerModel")
            .ok_or("missing original body binding")?;
        let authored = arr(&r["source_native_bone_order"])?;
        ck(authored.len() == JOINTS, "joint count mismatch")?;
        for i in 0..JOINTS {
            ck(
                authored[i]["transform"] == bone_ids[i]
                    && authored[i]["relative_path"] == j["relative_paths"][i]
                    && authored[i]["joint_index"] == i as u64,
                "body bind order disagrees with source",
            )?
        }
        let mat = json(&a.join("first-person-arms-fixture/manifest.json"))?;
        ck(
            mat["material"]["source_material_id"] == "sharedassets1.assets:232",
            "missing verified stock material",
        )?;
        let cl = json(&a.join("original-player-clip-curves/manifest.json"))?;
        let cb = read(
            &a.join("original-player-clip-curves/curves.bin"),
            16 * 1024 * 1024,
        )?;
        ck(
            cb.starts_with(b"LREANM01"),
            "unexpected original curve data",
        )?;
        let mut clips = BTreeMap::new();
        for id in [1323, 1365, 1364, 1348] {
            let key = format!("sharedassets3.assets:{id}");
            ck(
                arr(&g["remote_controller"]["all_native_clip_slots_in_order"])?
                    .iter()
                    .any(|v| v["ref"] == key),
                "clip not present in remote controller",
            )?;
            let c = arr(&cl["clips"])?
                .iter()
                .find(|v| v["source_id"] == key)
                .ok_or("missing source clip data")?;
            let base = nn(&c["descriptor_offset_bytes"])?;
            let start = f(&c["start_s"])?;
            let end = f(&c["end_s"])?;
            ck(end > start, "zero clip duration")?;
            let mut i = 0;
            let mut tracks = vec![];
            let mut ignored = 0;
            for binding in arr(&c["source_binding_order"])? {
                let (prop, dims) = match st(&binding["property"])? {
                    "localPosition" => (Prop::Translation, "xyz"),
                    "localEulerAngles" => (Prop::Euler, "xyz"),
                    "localRotation" => (Prop::Quaternion, "xyzw"),
                    "localScale" => (Prop::Scale, "xyz"),
                    _ => return Err("unknown curve property".into()),
                };
                ck(binding["axes"] == dims, "incomplete body curve")?;
                let tid = st(&binding["target_transform_by_actor"][WHO])?;
                if let Some(&node) = ids.get(tid) {
                    let mut curves = vec![];
                    for k in 0..dims.len() {
                        curves.push(Scalar::read(&cb, base + (i + k) * 12)?)
                    }
                    tracks.push(Track { node, prop, curves })
                } else {
                    ignored += 1
                }
                i += dims.len();
            }
            ck(
                i == nn(&c["scalar_channel_count"])? && !tracks.is_empty(),
                "body curve descriptor mismatch",
            )?;
            clips.insert(
                key,
                Clip {
                    tracks,
                    start,
                    end,
                    looped: c["source_muscle_timing_flags"]["m_LoopTime"] == true,
                    ignored,
                },
            );
        }
        Ok(Self {
            vertices,
            uv,
            tangents,
            indices,
            nodes,
            joint_nodes,
            inverse_bind,
            clips,
            material_manifest: "assets/first-person-arms-fixture/manifest.json".into(),
            mesh_manifest_hash: st(&m["sha256"])?.into(),
        })
    }
    pub fn clip_info(&self, id: &str) -> R<(f32, usize, usize)> {
        let c = self.clips.get(id).ok_or("unsupported authored body clip")?;
        Ok((c.end - c.start, c.tracks.len(), c.ignored))
    }
    pub fn palette(&self, pose: CrewPose, clip: &str, seconds: f32) -> R<Vec<Mat4>> {
        ck(
            pose.tick > 0
                && pose.yaw_cdeg.unsigned_abs() <= 18000
                && pose.pitch_cdeg.unsigned_abs() <= 9000,
            "invalid replicated pose",
        )?;
        let t = Vec3::from_array(pose.root_mm.map(|v| v as f32 / 1000.));
        let root = Mat4::from_rotation_translation(
            Quat::from_rotation_y((pose.yaw_cdeg as f32 * 0.01).to_radians()),
            t,
        );
        let mut locals = self.nodes.iter().map(|v| v.rest).collect::<Vec<_>>();
        self.clips
            .get(clip)
            .ok_or("unsupported authored body clip")?
            .apply(&mut locals, seconds)?;
        let mut world = vec![];
        for (i, n) in self.nodes.iter().enumerate() {
            let parent = n.parent.map_or(root, |p| world[p]);
            let m = parent * locals[i].matrix();
            ck(m.is_finite(), "invalid world body matrix")?;
            world.push(m)
        }
        self.joint_nodes
            .iter()
            .zip(&self.inverse_bind)
            .map(|(&i, b)| Ok(world[i] * *b))
            .collect()
    }
    pub fn cpu_skin(&self, palette: &[Mat4]) -> R<Vec<SkinOut>> {
        ck(palette.len() == JOINTS, "wrong body palette")?;
        self.vertices
            .iter()
            .map(|v| {
                let mut p = Vec4::ZERO;
                let mut n = Vec4::ZERO;
                for k in 0..4 {
                    let m = palette[v.joints[k] as usize];
                    p += (m * Vec4::from_array(v.p)) * v.weights[k];
                    n += (m * Vec4::from_array(v.n)) * v.weights[k];
                }
                ck(p.is_finite() && n.is_finite(), "nonfinite posed vertex")?;
                Ok(SkinOut {
                    p: p.to_array(),
                    n: n.to_array(),
                })
            })
            .collect()
    }
    /// Unity-to-renderer conversion, exactly once. Mirrored triangle winding must use indices_for_renderer().
    pub fn renderer_stream(s: &[SkinOut]) -> Vec<([f32; 3], [f32; 3])> {
        s.iter()
            .map(|v| {
                (
                    [-v.p[0], v.p[1], v.p[2]],
                    Vec3::new(-v.n[0], v.n[1], v.n[2])
                        .normalize_or_zero()
                        .to_array(),
                )
            })
            .collect()
    }
    pub fn indices_for_renderer(&self) -> Vec<u32> {
        let mut i = self.indices.clone();
        for t in i.chunks_exact_mut(3) {
            t.swap(1, 2)
        }
        i
    }
}
