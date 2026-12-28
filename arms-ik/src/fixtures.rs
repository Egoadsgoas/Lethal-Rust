//! Owner-local fixture adapter for the verified original player's pre-IK scene/t0 data.
use crate::{Binding, ChainStream, Frame, Joint, Parameters, Pose, Result, M, Q, V};
use serde::de::DeserializeOwned;
use serde_json::Value;
use std::path::Path;
const SERIALIZED: &str = "source_scene_authored";
const IDLE_T0: &str = "source_only_GenericIdle1_t0";
#[derive(Clone, Debug)]
pub struct AuthoredCase {
    pub constraint: String,
    pub joints: [String; 3],
    pub target_id: String,
    pub sample: &'static str,
    pub stream: ChainStream,
    pub target: Pose,
    pub binding: Binding,
    pub parameters: Parameters,
    pub observed_world: [M; 3],
}
impl AuthoredCase {
    pub fn evaluate(&self) -> Result<Frame> {
        self.stream
            .clone()
            .apply(&self.binding, self.target, self.parameters)
    }
    pub fn pre_ik_error(&self) -> f32 {
        let (actual, _) = self.stream.world();
        actual
            .iter()
            .zip(self.observed_world)
            .flat_map(|(a, b)| a.iter().flatten().copied().zip(b.into_iter().flatten()))
            .map(|(a, b)| (a - b).abs())
            .fold(0., f32::max)
    }
}
fn read(path: &Path) -> Result<Value> {
    serde_json::from_slice(&std::fs::read(path).map_err(|e| e.to_string())?)
        .map_err(|e| e.to_string())
}
fn typed<T: DeserializeOwned>(v: &Value) -> Result<T> {
    serde_json::from_value(v.clone()).map_err(|e| e.to_string())
}
fn a<'a>(v: &'a Value, k: &str) -> Result<&'a Vec<Value>> {
    v[k].as_array()
        .ok_or_else(|| format!("missing original array {k}"))
}
fn s<'a>(v: &'a Value, k: &str) -> Result<&'a str> {
    v[k].as_str()
        .ok_or_else(|| format!("missing original identifier {k}"))
}
fn f(v: &Value, k: &str) -> Result<f32> {
    v[k].as_f64()
        .map(|x| x as f32)
        .filter(|x| x.is_finite())
        .ok_or_else(|| format!("invalid original coordinate {k}"))
}
fn xyz(v: &Value) -> Result<V> {
    Ok([f(v, "x")?, f(v, "y")?, f(v, "z")?])
}
fn xyzw(v: &Value) -> Result<Q> {
    Ok([f(v, "x")?, f(v, "y")?, f(v, "z")?, f(v, "w")?])
}
fn pose(v: &Value) -> Result<Pose> {
    Ok(Pose {
        position: typed(&v["position_unity"])?,
        rotation: typed(&v["rotation_xyzw"])?,
    })
}
fn truth(v: &Value) -> Result<bool> {
    match (v.as_i64(), v.as_bool()) {
        (Some(0), _) => Ok(false),
        (Some(1), _) => Ok(true),
        (_, Some(b)) => Ok(b),
        _ => Err("invalid original Boolean".into()),
    }
}

pub fn load(asset_dir: &Path) -> Result<Vec<AuthoredCase>> {
    let root = read(&asset_dir.join("original-first-person-idle-chain-inputs.json"))?;
    let idle = read(&asset_dir.join("original-first-person-idle.json"))?;
    if root["schema"] != 1
        || root["skin_rig_pose_player"] != "level3:6900"
        || root["checked_original_scalar_channels"] != 204
    {
        return Err("unmatched authored arm inputs".into());
    }
    let rig = a(&idle, "coverage_by_source_player")?
        .iter()
        .find(|row| row["source_rig_player"] == "level3:6900")
        .ok_or("missing bound arm RigBuilder")?;
    let raw = a(rig, "source_chain_constraints")?;
    let pinned = [
        (
            "level3:7609",
            ["level3:2908", "level3:3108", "level3:3002"],
            "level3:3473",
            1.,
        ),
        (
            "level3:7778",
            ["level3:3331", "level3:3444", "level3:3386"],
            "level3:3208",
            1.,
        ),
        (
            "level3:7957",
            ["level3:2908", "level3:3108", "level3:3002"],
            "level3:2801",
            0.,
        ),
    ];
    let mut out = Vec::new();
    for (id, joints, target_id, weight) in pinned {
        let chain = a(&root, "chains")?
            .iter()
            .find(|r| r["source_constraint"] == id)
            .ok_or("missing exact source chain")?;
        let native = raw
            .iter()
            .find(|r| r["source_id"] == id)
            .ok_or("chain metadata not in original bound rig")?;
        let fields = &native["source_fields"];
        let d = &fields["m_Data"];
        let refs: [String; 3] = typed(&chain["root_to_tip_transform_ids"])?;
        let t = s(chain, "target_transform_id")?;
        if refs.map(|x| x.to_string()) != joints.map(String::from)
            || t != target_id
            || d["m_Root"]["ref"] != joints[0]
            || d["m_Tip"]["ref"] != joints[2]
            || d["m_Target"]["ref"] != t
            || f(chain, "source_weight")? != weight
            || f(fields, "m_Weight")? != weight
            || native["source_component_enabled"] != true
            || f(d, "m_ChainRotationWeight")? != 1.
            || f(d, "m_TipRotationWeight")? != 1.
            || d["m_MaxIterations"] != 15
            || f(d, "m_Tolerance")? != 0.0001
            || truth(&d["m_MaintainTargetPositionOffset"])?
            || truth(&d["m_MaintainTargetRotationOffset"])?
        {
            return Err(format!("authored ChainIK contract changed for {id}"));
        }
        let sources = &chain["sources"];
        let bind_positions = joints
            .map(|j| pose(&sources[j][SERIALIZED]).map(|x| x.position))
            .into_iter()
            .collect::<Result<Vec<_>>>()?;
        let bind = Binding::bind(
            &bind_positions,
            pose(&sources[joints[2]][SERIALIZED])?.rotation,
            pose(&sources[t][SERIALIZED])?,
            false,
            false,
        )?;
        for (i, l) in bind.lengths[..2].iter().enumerate() {
            let expected = chain["measured_start_link_lengths_m"][SERIALIZED][i]
                .as_f64()
                .ok_or("missing authored measured length")? as f32;
            if (*l - expected).abs() > 4.0e-6 {
                return Err(format!("serialized chain length disagreement {id}"));
            }
        }
        for sample in [SERIALIZED, IDLE_T0] {
            let root_sample = &sources[joints[0]][sample];
            let mut locals = Vec::new();
            let mut observed = Vec::new();
            for j in joints {
                let v = &sources[j][sample];
                let chain_nodes = a(v, "ancestry_transform_ids")?;
                if chain_nodes.last().and_then(Value::as_str) != Some(j) {
                    return Err("unexpected authored ancestry tip".into());
                }
                let src = &v["source_local_trs"];
                if src["id"] != j {
                    return Err("local authored transform belongs to another joint".into());
                }
                locals.push(Joint {
                    translation: xyz(&src["localPosition"])?,
                    rotation: xyzw(&src["localRotation"])?,
                    scale: xyz(&src["localScale"])?,
                });
                observed.push(typed(&v["world_matrix_unity_row_major"])?);
            }
            for (i, j) in joints.iter().enumerate().skip(1) {
                let trail = a(&sources[*j][sample], "ancestry_transform_ids")?;
                if trail.len() < 2 || trail[trail.len() - 2] != joints[i - 1] {
                    return Err("non-contiguous original arm chain".into());
                }
            }
            let hit = AuthoredCase {
                constraint: id.into(),
                joints: joints.map(String::from),
                target_id: t.into(),
                sample,
                stream: ChainStream {
                    parent_world: typed(&root_sample["parent_world_matrix_unity_row_major"])?,
                    parent_rotation: typed(&root_sample["parent_rotation_xyzw"])?,
                    locals,
                },
                target: pose(&sources[t][sample])?,
                binding: bind.clone(),
                parameters: Parameters {
                    job_weight: weight,
                    ..Parameters::default_constraint()
                },
                observed_world: observed
                    .try_into()
                    .map_err(|_| "invalid observed matrices count")?,
            };
            if hit.pre_ik_error() > 1.0e-5 {
                return Err(format!(
                    "original {id} {sample} pre-IK world transforms do not match"
                ));
            }
            out.push(hit);
        }
    }
    Ok(out)
}
