//! The installed :6903 rig; an animation stream and Unity-world holder, never an eye-space offset.
use glam::{EulerRot, Mat4, Quat, Vec3};
use lre_original_arms_ik::{Binding, ChainStream, Joint, Parameters, Pose};
use lre_original_movement::{
    first_person::{RotationOp, update_rig},
    first_person_skin::{ArmSkin, BONES, Matrix},
};
use serde_json::Value as J;
use std::{collections::HashMap, path::Path};
type R<T> = Result<T, String>;
const WHO: &str = "level3:6903";
fn read(p: impl AsRef<Path>) -> R<J> {
    serde_json::from_slice(&std::fs::read(p).map_err(|e| e.to_string())?).map_err(|e| e.to_string())
}
fn s(j: &J) -> R<&str> {
    j.as_str().ok_or("missing source identity".into())
}
fn n(j: &J) -> R<f32> {
    j.as_f64()
        .filter(|x| x.is_finite())
        .map(|x| x as f32)
        .ok_or("invalid scalar".into())
}
fn u(j: &J) -> R<usize> {
    j.as_u64().map(|x| x as usize).ok_or("invalid index".into())
}
fn arr(j: &J) -> R<&Vec<J>> {
    j.as_array().ok_or("expected array".into())
}
fn vec(j: &J) -> R<Vec3> {
    Ok(Vec3::new(n(&j["x"])?, n(&j["y"])?, n(&j["z"])?))
}
fn q(j: &J) -> R<Quat> {
    let a = vec(j)?;
    Ok(Quat::from_xyzw(a.x, a.y, a.z, n(&j["w"])?).normalize())
}
fn euler(v: Vec3) -> Quat {
    Quat::from_euler(
        EulerRot::YXZ,
        v.y.to_radians(),
        v.x.to_radians(),
        v.z.to_radians(),
    )
}
fn matrix(v: Mat4) -> Matrix {
    v.transpose().to_cols_array_2d()
}
#[derive(Copy, Clone)]
struct Local(Vec3, Quat, Vec3);
#[derive(Copy, Clone)]
struct W(Mat4, Quat);
impl W {
    fn pose(self) -> Pose {
        Pose {
            position: self.0.w_axis.truncate().to_array(),
            rotation: self.1.to_array(),
        }
    }
}
const ROOT: usize = usize::MAX;
struct Rig {
    ids: HashMap<String, usize>,
    parent: Vec<usize>,
    rest: Vec<Local>,
    local: Vec<Local>,
    w: Vec<W>,
}
impl Rig {
    fn add(&mut self, src: &HashMap<&str, &J>, id: &str, depth: usize) -> R<usize> {
        if depth > 40 {
            return Err("cycle in source player hierarchy".into());
        }
        if let Some(&j) = self.ids.get(id) {
            return Ok(j);
        }
        let v = src
            .get(id)
            .ok_or(format!("missing original Transform {id}"))?;
        let par = if let Some(p) = v["m_Father"]["ref"].as_str() {
            self.add(src, p, depth + 1)?
        } else {
            ROOT
        };
        let l = Local(
            vec(&v["m_LocalPosition"])?,
            q(&v["m_LocalRotation"])?,
            vec(&v["m_LocalScale"])?,
        );
        let k = self.parent.len();
        self.ids.insert(id.into(), k);
        self.parent.push(par);
        self.rest.push(l);
        self.local.push(l);
        self.w.push(W(Mat4::IDENTITY, Quat::IDENTITY));
        Ok(k)
    }
    fn pw(&self, j: usize) -> W {
        let k = self.parent[j];
        if k == ROOT {
            W(Mat4::IDENTITY, Quat::IDENTITY)
        } else {
            self.w[k]
        }
    }
    fn update(&mut self) {
        for j in 0..self.local.len() {
            let p = self.pw(j);
            let l = self.local[j];
            self.w[j] = W(
                p.0 * Mat4::from_scale_rotation_translation(l.2, l.1, l.0),
                (p.1 * l.1).normalize(),
            );
        }
    }
    fn set_pos(&mut self, i: usize, p: Vec3) {
        self.local[i].0 = self.pw(i).0.inverse().transform_point3(p)
    }
    fn set_rot(&mut self, i: usize, q: Quat) {
        self.local[i].1 = (self.pw(i).1.conjugate() * q).normalize()
    }
}
struct Scalar {
    before: f32,
    keys: Vec<[f32; 5]>,
}
impl Scalar {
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
    fn load(bin: &[u8], off: usize) -> R<Self> {
        let word = |i: usize| -> R<u32> {
            let b = bin.get(i..i + 4).ok_or("bad curve offset")?;
            Ok(u32::from_le_bytes(b.try_into().unwrap()))
        };
        let base = word(off + 4)? as usize;
        let count = word(off + 8)? as usize;
        if count > 100_000 {
            return Err("excess key count".into());
        }
        let mut keys = vec![];
        for i in 0..count {
            let mut k = [0.; 5];
            for j in 0..5 {
                k[j] = f32::from_bits(word(base + i * 20 + j * 4)?);
            }
            if !k.iter().all(|v| v.is_finite()) {
                return Err("nonfinite cubic key".into());
            }
            keys.push(k);
        }
        Ok(Self {
            before: f32::from_bits(word(off)?),
            keys,
        })
    }
}
struct Track {
    idx: usize,
    prop: u8,
    cs: Vec<Scalar>,
}
struct Clip {
    tracks: Vec<Track>,
    duration: f32,
    looped: bool,
}
impl Clip {
    fn apply(&self, r: &mut Rig, t: f32, weight: f32) {
        let t = if self.looped {
            t.rem_euclid(self.duration)
        } else {
            t.clamp(0., self.duration)
        };
        for b in &self.tracks {
            let a = Vec3::new(b.cs[0].sample(t), b.cs[1].sample(t), b.cs[2].sample(t));
            let l = &mut r.local[b.idx];
            match b.prop {
                0 => l.0 = l.0.lerp(a, weight),
                1 => l.1 = l.1.slerp(euler(a), weight),
                2 => {
                    l.1 = l.1.slerp(
                        Quat::from_xyzw(a.x, a.y, a.z, b.cs[3].sample(t)).normalize(),
                        weight,
                    )
                }
                _ => l.2 = l.2.lerp(a, weight),
            }
        }
    }
}
struct Constraint {
    indices: Vec<usize>,
    target: usize,
    bind: Binding,
    p: Parameters,
}
use animator::playback::{LayerSample, Playback, Playing, Pose as Blend};
use lre_original_player_animator as animator;
fn blend(a: &[Local], b: &[Local], weight: f32) -> Vec<Local> {
    a.iter()
        .zip(b)
        .map(|(x, y)| {
            Local(
                x.0.lerp(y.0, weight),
                x.1.slerp(y.1, weight),
                x.2.lerp(y.2, weight),
            )
        })
        .collect()
}
fn mix_state(
    r: &mut Rig,
    clips: &[(String, Clip)],
    src: &[Local],
    state: &Playing,
) -> R<Vec<Local>> {
    let mut out = src.to_vec();
    let mut total = 0.;
    for x in &state.clips {
        if x.tree_weight <= 0. {
            continue;
        }
        let clip = &clips
            .iter()
            .find(|c| c.0 == x.source_id)
            .ok_or(format!("unsupported active source clip {}", x.source_id))?
            .1;
        r.local.clone_from_slice(src);
        clip.apply(r, x.time_seconds, 1.);
        total += x.tree_weight;
        out = blend(&out, &r.local, x.tree_weight / total);
    }
    Ok(out)
}
fn mix_pose(r: &mut Rig, clips: &[(String, Clip)], src: &[Local], p: &Blend) -> R<Vec<Local>> {
    match p {
        Blend::State(s) => mix_state(r, clips, src, s),
        Blend::Fade {
            from, to, progress, ..
        } => {
            let a = mix_pose(r, clips, src, from)?;
            let b = mix_state(r, clips, src, to)?;
            Ok(blend(&a, &b, *progress))
        }
    }
}
pub struct Driver {
    play: Playback<'static>,
    managed: animator::State,
    previous: bool,
    jump_active: bool,
    lever_active: bool,
    last_ladder: lre_original_ship_walk::LadderStage,
    ever: bool,
}
impl Driver {
    pub fn load(root: &Path) -> R<Self> {
        static C: std::sync::OnceLock<(std::path::PathBuf, animator::graph::Catalogue)> =
            std::sync::OnceLock::new();
        let path = root
            .join("assets/original-player-animators.json")
            .canonicalize()
            .map_err(|e| e.to_string())?;
        if C.get().is_none() {
            let c = animator::graph::Catalogue::load(&path)?;
            let _ = C.set((path.clone(), c));
        }
        let (file, c) = C.get().unwrap();
        if file != &path {
            return Err("cannot mix installations of the local Player graph".into());
        }
        Ok(Self {
            play: Playback::new(c)?,
            managed: Default::default(),
            previous: false,
            jump_active: false,
            lever_active: false,
            last_ladder: lre_original_ship_walk::LadderStage::Idle,
            ever: false,
        })
    }
    #[cfg(test)]
    pub fn advance(&mut self, held: bool, dt: f32, gait: &[animator::Write<'static>], jump_active: bool) -> R<Vec<LayerSample>> {
        self.advance_with_edges(held,dt,gait,jump_active,lre_original_ship_walk::LadderStage::Idle,false,true)
    }
    pub fn advance_live(&mut self, held: bool, dt:f32, gait:&[animator::Write<'static>], jump_active:bool, ladder:lre_original_ship_walk::LadderStage) -> R<Vec<LayerSample>> {
        self.advance_interaction(held,dt,gait,jump_active,ladder,false)
    }
    /// Only an authoritative accepted special-interaction phase may arm this trigger.
    /// Releasing/repressing the raw button during the animation cannot reset its clock.
    pub fn advance_interaction(&mut self, held: bool, dt:f32, gait:&[animator::Write<'static>], jump_active:bool, ladder:lre_original_ship_walk::LadderStage, lever_active:bool) -> R<Vec<LayerSample>> {
        self.advance_with_edges(held,dt,gait,jump_active,ladder,lever_active,false)
    }
    fn advance_with_edges(&mut self, held:bool,dt:f32,gait:&[animator::Write<'static>],jump_active:bool,ladder:lre_original_ship_walk::LadderStage,lever_active:bool,fixture_edges:bool)->R<Vec<LayerSample>>{
        let mut events = vec![];
        let item = animator::ItemAnimation::default();
        // Production transitions originate only in accepted item commands, including two distinct objects with the same held bool. Legacy focused animation fixtures specify a held edge directly.
        if fixture_edges && held != self.previous {
            if held && !self.ever {
                animator::item_begin(item, |x| events.push(x));
                animator::item_equip_slot(None, Some(item), |x| events.push(x));
                self.ever = true;
            } else {
                animator::item_slot_switch(
                    self.previous.then_some(item),
                    held.then_some(item),
                    |x| events.push(x),
                );
            }
            self.previous = held;
        }
        events.extend_from_slice(gait);
        if jump_active != self.jump_active {
            use animator::movement_edges::{jump_animation, JumpAnimationEvent::*};
            jump_animation(if jump_active {AcceptedCoroutineStart} else {CoroutineObservedLanding}, |w| events.push(w));
            self.jump_active = jump_active;
        }
        use lre_original_ship_walk::LadderStage;
        let edge=match (self.last_ladder,ladder) {
            (LadderStage::Idle,LadderStage::Entering)=>Some(animator::LadderEvent::Started),
            (LadderStage::Entering,LadderStage::Climbing)=>Some(animator::LadderEvent::SnapCompleted),
            (LadderStage::Climbing,LadderStage::Exiting(_))=>Some(animator::LadderEvent::ExitStarted),
            (LadderStage::Exiting(_),LadderStage::Idle)=>Some(animator::LadderEvent::ExitCompleted),
            (LadderStage::Climbing|LadderStage::Entering,LadderStage::Idle)=>Some(animator::LadderEvent::Cancelled),
            _=>None,
        };
        if let Some(e)=edge {self.managed.ladder(e,|w|events.push(w));}
        self.last_ladder=ladder;
        if lever_active && !self.lever_active {
            events.push(animator::Write::Reset("SA_PullLever"));
            events.push(animator::Write::Trigger("SA_PullLever"));
        }
        self.lever_active=lever_active;
        self.managed.layers(
            animator::LayerInput {
                dt,
                special:ladder!=LadderStage::Idle || lever_active,
                holding: held,
                ..Default::default()
            },
            |x| events.push(x),
        );
        for w in events {
            self.play.apply(w)?;
        }
        self.play.step(dt)
    }
}
pub struct RigStream {
    rig: Rig,
    clips: Vec<(String, Clip)>,
    constraints: Vec<Constraint>,
    bones: [usize; BONES],
    pub skin: ArmSkin,
    body: usize,
    cam: usize,
    meta: usize,
    arm: usize,
    target: usize,
    holder: usize,
    old_meta: Option<Quat>,
    pub idle_time: f32,
    pub special: bool,
}
pub struct Posed {
    pub vertices: Vec<super::obj::Vertex>,
    pub bounds: [Vec3; 2],
    /// Real skin joints in Unity world space, also used to verify locomotion independently of root translation.
    pub skin_joints: [Vec3; BONES],
    pub authored_stance_eye:Option<[f32;3]>,
    pub holder_pos: Vec3,
    pub holder_rot: Quat,
}
impl RigStream {
    pub fn load(root: &Path) -> R<Self> {
        let a = root.join("assets");
        let cl = read(a.join("original-player-clip-curves/manifest.json"))?;
        let src_scene = read(a.join("scene-graphs/level3.json"))?;
        let f = read(a.join("first-person-arms-fixture/manifest.json"))?;
        let idle = read(a.join("original-first-person-idle.json"))?;
        let src: HashMap<_, _> = arr(&src_scene["transforms"])?
            .iter()
            .map(|v| Ok((s(&v["id"])?, v)))
            .collect::<R<_>>()?;
        let pl = arr(&f["players"])?
            .iter()
            .find(|p| p["source_player"] == WHO)
            .ok_or("missing local player")?;
        if pl["renderer_source_id"] != "level3:4667"
            || pl["camera_source_id"] != "level3:3645"
            || pl["source_fields"]["localArmsMatchCamera"] != 0
        {
            return Err("changed source arm branch".into());
        }
        let mut r = Rig {
            ids: HashMap::new(),
            parent: vec![],
            rest: vec![],
            local: vec![],
            w: vec![],
        };
        let ids = &pl["typed_arm_and_camera_transforms"];
        let mut add = |k: &str| r.add(&src, s(&ids[k])?, 0);
        let (body, cam, meta, arm, target) = (
            add("player_body")?,
            add("camera_transform")?,
            add("arms_metarig")?,
            add("local_arms_transform")?,
            add("arms_rotation_target")?,
        );
        let holder = r.add(&src, "level3:2945", 0)?;
        let mut bones = [0; BONES];
        for (i, j) in arr(&pl["bones_in_original_index_order"])?
            .iter()
            .enumerate()
        {
            if u(&j["skin_joint_index"])? != i || i >= BONES {
                return Err("joint order".into());
            }
            bones[i] = r.add(&src, s(&j["transform_id"])?, 0)?;
        }
        let bin = std::fs::read(a.join("original-player-clip-curves/curves.bin"))
            .map_err(|e| e.to_string())?;
        if bin.get(..8) != Some(b"LREANM01")
            || cl["descriptor_stride_bytes"] != 12
            || cl["key_stride_bytes"] != 20
        {
            return Err("changed binary animation layout".into());
        }
        let mut clips = vec![];
        // A reachable controller transition must not terminate the ordinary client just
        // because its clip was not part of the first flashlight/locomotion smoke.
        let mut clip_ids = std::collections::HashSet::new();
        for c in arr(&cl["clips"])? {
            let name = s(&c["source_id"])?.to_owned();
            if !clip_ids.insert(name.clone()) || n(&c["start_s"])?!=0. || n(&c["end_s"])?<=0. {
                return Err(format!("invalid or duplicate source player clip {name}"));
            }
            let base = u(&c["descriptor_offset_bytes"])?;
            let mut i = 0;
            let mut tracks = vec![];
            for b in arr(&c["source_binding_order"])? {
                let tid = s(&b["target_transform_by_actor"][WHO])?;
                let idx = r.add(&src, tid, 0)?;
                let prop = match s(&b["property"])? {
                    "localPosition" => 0,
                    "localEulerAngles" => 1,
                    "localRotation" => 2,
                    "localScale" => 3,
                    x => return Err(format!("unhandled source binding {x}")),
                };
                let nat = if prop == 2 { "xyzw" } else { "xyz" };
                if b["axes"] != nat {
                    return Err("incomplete source channels".into());
                }
                let mut cs = vec![];
                for _ in nat.bytes() {
                    cs.push(Scalar::load(&bin, base + i * 12)?);
                    i += 1;
                }
                tracks.push(Track { idx, prop, cs })
            }
            if i != u(&c["scalar_channel_count"])? {
                return Err("unbound source curves".into());
            }
            clips.push((
                name,
                Clip {
                    tracks,
                    duration: n(&c["end_s"])? - n(&c["start_s"])?,
                    looped: c["source_muscle_timing_flags"]["m_LoopTime"] == true,
                },
            ))
        }
        let mut constraints = vec![];
        let layer = &idle["per_source_player_rig_builder"][WHO]["ordered_rig_layers"][1];
        if layer["source_id"] != "level3:7549" || layer["source_layer_active"] != true {
            return Err("changed native rig".into());
        }
        for c in arr(&layer["constraint_list"])? {
            let fields = &c["source_fields"];
            let weight = n(&fields["m_Weight"])?;
            if weight == 0. {
                continue;
            }
            let d = &fields["m_Data"];
            let root = r.add(&src, s(&d["m_Root"]["ref"])?, 0)?;
            let tip = r.add(&src, s(&d["m_Tip"]["ref"])?, 0)?;
            let target = r.add(&src, s(&d["m_Target"]["ref"])?, 0)?;
            let mut indices = vec![tip];
            while *indices.last().unwrap() != root {
                let k = r.parent[*indices.last().unwrap()];
                if k == ROOT || indices.len() > 20 {
                    return Err("disconnected source rig".into());
                }
                indices.push(k)
            }
            indices.reverse();
            r.update();
            let pos = indices
                .iter()
                .map(|&j| r.w[j].pose().position)
                .collect::<Vec<_>>();
            let b = Binding::bind(
                &pos,
                r.w[tip].1.to_array(),
                r.w[target].pose(),
                u(&d["m_MaintainTargetPositionOffset"])? != 0,
                u(&d["m_MaintainTargetRotationOffset"])? != 0,
            )?;
            constraints.push(Constraint {
                indices,
                target,
                bind: b,
                p: Parameters {
                    job_weight: weight * n(&layer["source_rig_fields"]["m_Weight"])?,
                    chain_weight: n(&d["m_ChainRotationWeight"])?,
                    tip_weight: n(&d["m_TipRotationWeight"])?,
                    max_iterations: u(&d["m_MaxIterations"])? as i32,
                    tolerance: n(&d["m_Tolerance"])?,
                },
            });
        }
        if constraints.len() != 2 {
            return Err("original 2 weighted constraints not verified".into());
        }
        let skin = ArmSkin::from_source_fixture(
            &std::fs::read(a.join("first-person-arms-fixture/arms.skin"))
                .map_err(|e| e.to_string())?,
        )
        .map_err(str::to_owned)?;
        Ok(Self {
            rig: r,
            clips,
            constraints,
            bones,
            skin,
            body,
            cam,
            meta,
            arm,
            target,
            holder,
            old_meta: None,
            idle_time: 0.,
            special: false,
        })
    }
    /// Source steady/base layer composition. Deliberately separate from deciding the actual animator state.
    pub fn sample(
        &mut self,
        body: Vec3,
        yaw: f32,
        eye: Vec3,
        dir: Vec3,
        dt: f32,
        stack: &[LayerSample],
    ) -> R<Posed> {
        if !body.is_finite() || !eye.is_finite() || !dir.is_normalized() || !dt.is_finite() {
            return Err("invalid real player pose".into());
        }
        let r = &mut self.rig;
        self.idle_time += dt;
        let mut layer = r.rest.clone();
        for x in stack {
            if x.weight <= 0. {
                continue;
            }
            let sampled = mix_pose(r, &self.clips, &layer, &x.pose)?;
            layer = blend(&layer, &sampled, x.weight);
        }
        r.local = layer;
        r.update();
        r.set_pos(self.body, body);
        r.set_rot(self.body, Quat::from_rotation_y(yaw));
        r.update();
        fn crouch(p:&Blend)->bool{match p{Blend::State(s)=>s.clips.iter().any(|c|c.tree_weight>0.&&matches!(c.source_id.as_str(),"sharedassets3.assets:1315"|"sharedassets3.assets:1316"|"sharedassets3.assets:1317")),Blend::Fade{from,to,..}=>crouch(from)||crouch(&Blend::State(to.clone()))}}
        let stance=stack.iter().any(|f|f.source_layer_name=="Base Layer"&&f.weight>0.&&crouch(&f.pose));let authored=r.w[self.cam].0.w_axis.truncate();let authored_stance_eye=stance.then(||(Quat::from_rotation_y(-yaw)*(authored-body)).to_array());let eye=if stance{authored}else{eye};
        let camera_q =
            Quat::from_mat4(&Mat4::look_to_lh(Vec3::ZERO, dir, Vec3::Y).inverse()).normalize();
        r.set_pos(self.cam, eye);
        r.set_rot(self.cam, camera_q);
        r.update();
        if let Some(local) = self.old_meta {
            r.local[self.meta].1 = local;
            r.update();
        }
        let orig = r.w[self.meta];
        let ops = update_rig(
            self.special,
            false,
            orig.0.w_axis.truncate().to_array(),
            (orig.1 * Vec3::Z).to_array(),
            dt,
        );
        if let Some(p) = ops.root_world_position {
            r.set_pos(self.arm, Vec3::from_array(p));
        }
        if let Some(RotationOp::LerpWorldToTarget { factor }) = ops.metarig_rotation {
            r.set_rot(
                self.meta,
                orig.1.lerp(r.w[self.target].1, factor).normalize(),
            );
        }
        if let Some(RotationOp::SetLocalEulerDegrees(e))=ops.metarig_rotation {
            r.local[self.meta].1=euler(Vec3::from_array(e));
        }
        self.old_meta = Some(r.local[self.meta].1);
        r.update();
        for c in &self.constraints {
            let p = r.pw(c.indices[0]);
            let mut st = ChainStream {
                parent_world: matrix(p.0),
                parent_rotation: p.1.to_array(),
                locals: c
                    .indices
                    .iter()
                    .map(|&j| {
                        let a = r.local[j];
                        Joint {
                            translation: a.0.to_array(),
                            rotation: a.1.to_array(),
                            scale: a.2.to_array(),
                        }
                    })
                    .collect(),
            };
            st.apply(&c.bind, r.w[c.target].pose(), c.p)?;
            for (&j, x) in c.indices.iter().zip(&st.locals) {
                r.local[j].1 = Quat::from_array(x.rotation)
            }
            r.update();
        }
        let mats = self.bones.map(|j| matrix(r.w[j].0));
        let vs = self.skin.skin_world_unity(&mats).map_err(str::to_owned)?;
        let mut lo = Vec3::splat(f32::INFINITY);
        let mut hi = -lo;
        let mir = Vec3::new(-1., 1., 1.);
        let vertices = vs
            .into_iter()
            .map(|a| {
                let p = Vec3::from_array(a.p) * mir;
                lo = lo.min(p);
                hi = hi.max(p);
                super::obj::Vertex {
                    pos: p.to_array(),
                    n: (Vec3::from_array(a.normal) * mir).to_array(),
                    uv: a.uv,
                }
            })
            .collect();
        Ok(Posed {
            vertices,authored_stance_eye,
            skin_joints: self.bones.map(|j|r.w[j].0.w_axis.truncate()),
            bounds: [lo, hi],
            holder_pos: r.w[self.holder].0.w_axis.truncate(),
            holder_rot: r.w[self.holder].1,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn accepted_lever_phase_drives_stock_trigger_once_and_reaches_original_duration() {
        use lre_original_ship_walk::LadderStage::Idle;
        let root=Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
        let mut drv=Driver::load(root).unwrap();
        let mut rig=RigStream::load(root).unwrap();
        let dt=1./60.;
        let mut moving_poses=Vec::new();
        let mut times=Vec::new();
        let mut baseline=None;
        for k in 0..240 {
            // Fifteen normal frames, then one accepted 1.67-second interaction.
            // The trigger stays active over every accepted frame, then stops.
            let accepted=(15..116).contains(&k);
            let stack=drv.advance_interaction(false,dt,&[],false,Idle,accepted).unwrap();
            let special=stack.iter().find(|l|l.source_layer_name=="SpecialAnimations").unwrap();
            let state=match &special.pose {Blend::State(s)=>s,Blend::Fade{to,..}=>to};
            assert!(special.weight.is_finite());
            rig.special=accepted;
            let pose=rig.sample(Vec3::ZERO,0.,Vec3::new(0.012,2.36,0.),Vec3::Z,dt,&stack).unwrap();
            if k==12{baseline=Some(pose.skin_joints);}
            if state.full_path=="SpecialAnimations.PullLever" {
                assert!(accepted);
                assert_eq!(state.clips[0].source_id,"sharedassets3.assets:1357");
                times.push(state.clips[0].time_seconds);
                if special.weight>0.9{
                    let base=baseline.as_ref().unwrap();
                    moving_poses.push(pose.skin_joints.iter().zip(base).filter(|(a,b)|a.distance(**b)>0.001).count());
                }
            }else if k<15 || k>=180{assert!(special.weight<0.02);}
        }
        assert!(times.len()>65 && times.windows(2).all(|v|v[1]>=v[0]),"one real accepted animation must not retrigger");
        assert!(*times.last().unwrap()>1.35,"missing original exit-time window");
        assert!(moving_poses.iter().any(|n|*n>10),"skin remains at rest");
        println!("PullLever :1357 frames {}, last={}s; maximum changed joints {}/{}",times.len(),times.last().unwrap(),moving_poses.iter().max().unwrap(),BONES);
    }
    #[test]
    fn every_authored_clip_binds_and_samples_original_actor() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
        let mut st=RigStream::load(root).unwrap();
        let bank=read(root.join("assets/original-player-clip-curves/manifest.json")).unwrap();
        let authored=arr(&bank["clips"]).unwrap();
        let expected=authored.iter().map(|c|s(&c["source_id"]).unwrap()).collect::<std::collections::BTreeSet<_>>();
        let actual=st.clips.iter().map(|(id,_)|id.as_str()).collect::<std::collections::BTreeSet<_>>();
        assert_eq!(expected,actual);
        assert_eq!(expected.len(),65,"unexpected edition of local clip fixture");
        for (id,clip) in &st.clips {
            assert!(!clip.tracks.is_empty(),"{id}");
            for phase in [0.,0.37,0.83] {
                st.rig.local.clone_from(&st.rig.rest);
                clip.apply(&mut st.rig,clip.duration*phase,1.);
                st.rig.update();
                assert!(st.bones.iter().all(|&j|st.rig.w[j].0.is_finite()),"{id} {phase}");
            }
        }
    }
    #[test]
    fn actual_idle_channels_match_independent_typed_stream_samples() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
        let st = RigStream::load(root).unwrap();
        let c = &st.clips.iter().find(|(id,_)|id=="sharedassets3.assets:1323").unwrap().1;
        let bank = read(root.join("assets/original-player-clip-curves/manifest.json")).unwrap();
        let bindings = arr(&arr(&bank["clips"])
            .unwrap()
            .iter()
            .find(|x| x["source_id"] == "sharedassets3.assets:1323")
            .unwrap()["source_binding_order"])
        .unwrap();
        let native = read(root.join("assets/original-first-person-idle.json")).unwrap();
        let mut total = 0;
        let mut maxerr = 0f32;
        for sample in arr(&native["exact_clip"]["pre_ik_generic_channel_samples"]).unwrap() {
            let t = n(&sample["time_s"]).unwrap();
            for (b, track) in bindings.iter().zip(&c.tracks) {
                let path = s(&b["source_path"]).unwrap();
                let prop = s(&b["property"]).unwrap();
                let m = &sample["positions_and_eulers_by_source_path"][path][prop];
                if m.is_null() {
                    continue;
                }
                for (axis, v) in s(&b["axes"]).unwrap().chars().zip(&track.cs) {
                    let reference = n(&m[axis.to_string()]).unwrap();
                    let e = (reference - v.sample(t)).abs();
                    maxerr = maxerr.max(e);
                    assert!(
                        e < 0.00015,
                        "source {path}/{prop}.{axis} time {t}: exported cubic vs independent typed {e}"
                    );
                    total += 1;
                }
            }
        }
        assert!(total >= 500);
        println!(
            "{} independently sampled original :6903 channel components; worst {}",
            total, maxerr
        );
    }
    #[test]
    fn local_ladder_uses_stock_edges_signed_clock_and_deforms_weighted_hands() {
        use lre_original_ship_walk::LadderStage::*;
        let root=Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
        let mut st=RigStream::load(root).unwrap();
        let mut d=Driver::load(root).unwrap();
        let dt=1./60.;
        let mut samples=vec![];
        for k in 0..100 {
            let ladder=if k<5 {Idle} else if k<36 {Entering} else {Climbing};
            let speed=if k<60 {1.} else if k<80 {0.} else {-1.};
            let frames=d.advance_live(false,dt,&[animator::Write::Float("animationSpeed",speed)],false,ladder).unwrap();
            let layer=frames.iter().find(|f| f.source_layer_name=="SpecialAnimations").unwrap();
            let p=match &layer.pose {Blend::State(s)=>s,Blend::Fade{to,..}=>to};
            st.special=ladder!=Idle;
            let posed=st.sample(Vec3::ZERO,0.,Vec3::new(0.012,2.36,0.),Vec3::Z,dt,&frames).unwrap();
            if k==28 {assert_eq!(p.full_path,"SpecialAnimations.EnterLadder");assert_eq!(p.clips[0].source_id,"sharedassets3.assets:1318");}
            if [45,55,62,72,86,94].contains(&k) {
                assert_eq!(p.full_path,"SpecialAnimations.ClimbLadder");assert_eq!(p.clips[0].source_id,"sharedassets3.assets:1305");
                samples.push((p.normalized_time,posed));
            }
        }
        let(a,b)=(&samples[0].1,&samples[1].1);
        let bones=a.skin_joints.iter().zip(b.skin_joints).filter(|(p,q)|p.distance(*q)>0.001).count();
        let verts=a.vertices.iter().zip(&b.vertices).filter(|(p,q)|Vec3::from_array(p.pos).distance(Vec3::from_array(q.pos))>0.001).count();
        assert!(samples[0].0<samples[1].0 && samples[2].0==samples[3].0 && samples[4].0>samples[5].0);
        println!("Original ClimbLadder :1305 signed +/0/- clock; fixed-root deformed bones={bones} vertices={verts}");
        assert!(bones>2 && verts>200);
    }
    #[test]
    fn empty_hands_sprint_moves_authored_bones_and_skin_at_fixed_camera_and_body() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
        let mut d=Driver::load(root).unwrap();
        let mut st=RigStream::load(root).unwrap();
        let mut controls=animator::State::default();
        let dt=1./60.;
        let mut snapshots=vec![];
        for k in 0..92 {
            let mut writes=vec![];
            controls.locomotion(animator::LocomotionInput { dt, move_input:[0.,1.], sprint:1., sprint_meter:1., ..Default::default()},|w|writes.push(w));
            let layers=d.advance(false,dt,&writes,false).unwrap();
            let p=st.sample(Vec3::ZERO,0.,Vec3::new(0.012,2.36,0.),Vec3::Z,dt,&layers).unwrap();
            if k==72 || k==82 {
                let b=layers.iter().find(|l|l.source_layer_name=="Base Layer").unwrap();
                assert!(matches!(&b.pose,Blend::State(s) if s.full_path=="Base Layer.Sprint" && s.clips.iter().any(|c|c.source_id=="sharedassets3.assets:1364" && c.tree_weight>0.)));
                snapshots.push(p);
            }
        }
        let (a,b)=(&snapshots[0],&snapshots[1]);
        let moved_bones=a.skin_joints.iter().zip(b.skin_joints).filter(|(p,q)|p.distance(*q)>0.001).count();
        let moved_vertices=a.vertices.iter().zip(&b.vertices).filter(|(p,q)|Vec3::from_array(p.pos).distance(Vec3::from_array(q.pos))>0.001).count();
        println!("Sprint :1364 same camera + same body: {moved_bones}/{} joints, {moved_vertices}/{} vertices moved >1mm",BONES,a.vertices.len());
        assert!(moved_bones>2 && moved_vertices>200);
    }
    #[test]
    fn source_hold_has_real_weighted_skin_and_tracks_world_body_not_screen() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
        let mut d = Driver::load(root).unwrap();
        let mut st = RigStream::load(root).unwrap();
        let dt = 1. / 60.;
        let body = Vec3::new(1.2, 0.3, -1.7);
        let eye = body + Vec3::new(0.012, 2.36, 0.);
        let mut pose = None;
        let mut last = vec![];
        for _ in 0..107 {
            last = d.advance(true, dt, &[], false).unwrap();
            pose = Some(st.sample(body, 0., eye, Vec3::Z, dt, &last).unwrap());
        }
        let a = pose.unwrap();
        let delta = Vec3::new(15., 3., -8.);
        let b = st
            .sample(body + delta, 0., eye + delta, Vec3::Z, 0., &last)
            .unwrap();
        assert_eq!(a.vertices.len(), 2863);
        assert!(a.holder_pos.distance(eye) < 1.6);
        assert!((b.holder_pos - a.holder_pos).distance(delta) < 0.0002);
        for (v, w) in a.vertices.iter().zip(b.vertices) {
            assert!(
                (Vec3::from_array(w.pos) - Vec3::from_array(v.pos))
                    .distance(delta * Vec3::new(-1., 1., 1.))
                    < 0.0003
            );
        }
    }
}
