//! Typed bridge to the independently extracted original Animator graph.
//! It provides source candidates, not an approximate Mecanim scheduler.
use crate::Write;
use serde::Deserialize;
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};

type R<T> = Result<T, String>;
fn need(ok: bool, what: impl FnOnce() -> String) -> R<()> {
    if ok {
        Ok(())
    } else {
        Err(what())
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Param {
    Bool(bool),
    Float(f32),
    Int(i32),
    Trigger(bool),
}

#[derive(Clone, Debug)]
pub struct Parameters {
    cells: BTreeMap<String, Param>,
    layer_names: BTreeSet<String>,
    weights: BTreeMap<String, f32>,
}
impl Parameters {
    pub fn param(&self, name: &str) -> Option<Param> {
        self.cells.get(name).copied()
    }
    pub fn weight(&self, name: &str) -> Option<f32> {
        self.weights.get(name).copied()
    }
    pub fn apply(&mut self, w: Write<'_>) -> R<()> {
        let (key, value) = match w {
            Write::Bool(k, v) => (k, Param::Bool(v)),
            Write::Float(k, v) if v.is_finite() => (k, Param::Float(v)),
            Write::Int(k, v) => (k, Param::Int(v)),
            Write::Trigger(k) => (k, Param::Trigger(true)),
            Write::Reset(k) => (k, Param::Trigger(false)),
            Write::Layer(k, v) if v.is_finite() && (0.0..=1.0).contains(&v) => {
                need(self.layer_names.contains(k), || {
                    format!("unknown original layer {k}")
                })?;
                self.weights.insert(k.to_owned(), v);
                return Ok(());
            }
            _ => return Err(format!("invalid original Animator write {w:?}")),
        };
        let original = self
            .cells
            .get_mut(key)
            .ok_or_else(|| format!("unknown original Animator parameter {key}"))?;
        need(
            std::mem::discriminant(original) == std::mem::discriminant(&value),
            || format!("original Animator type mismatch {key} {original:?} vs {value:?}"),
        )?;
        *original = value;
        Ok(())
    }
}

#[derive(Clone, Debug, Deserialize)]
pub struct Catalogue {
    schema: u32,
    pub local_controller: Controller,
    pub remote_controller: Controller,
    pub unique_serialized_clip_headers: Vec<Clip>,
}
#[derive(Clone, Debug, Deserialize)]
pub struct Clip {
    pub source_id: String,
    pub sample_rate_hz: f32,
    pub authored_begin_s: f32,
    pub authored_end_s: f32,
    pub timing_flags: ClipFlags,
}
#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct ClipFlags {
    #[serde(rename = "m_LoopTime")]
    pub looping: bool,
    #[serde(rename = "m_CycleOffset")]
    pub cycle_offset: f32,
    #[serde(rename = "m_Mirror")]
    pub mirror: bool,
}
#[derive(Clone, Debug, Deserialize)]
pub struct Controller {
    pub source_id: String,
    pub native_layer_order: Vec<Layer>,
    parameters_in_source_order: Vec<RawParameter>,
}
#[derive(Clone, Debug, Deserialize)]
struct RawParameter {
    name: String,
    native_type_name: String,
    default: serde_json::Value,
    native: ParamNative,
}
#[derive(Clone, Copy, Debug, Deserialize)]
struct ParamNative {
    #[serde(rename = "m_ID")]
    id: u32,
}
#[derive(Clone, Debug, Deserialize)]
pub struct Layer {
    pub layer_index: usize,
    pub name: String,
    pub default_state_index: usize,
    pub states: Vec<SourceState>,
    pub any_state_in_source_order: Vec<Edge>,
}
#[derive(Clone, Debug, Deserialize)]
pub struct SourceState {
    pub state_index: usize,
    pub full_path: String,
    pub full_path_hash_u32: u32,
    pub native_fields: StateNative,
    pub blend_trees: Vec<BlendTree>,
    pub outgoing_in_source_order: Vec<Edge>,
}
#[derive(Clone, Copy, Debug, Deserialize)]
pub struct StateNative {
    #[serde(rename = "m_Mirror")]
    pub mirror: bool,
    #[serde(rename = "m_TimeParamID")]
    pub time_param_id: u32,
    #[serde(rename = "m_MirrorParamID")]
    pub mirror_param_id: u32,
    #[serde(rename = "m_CycleOffsetParamID")]
    pub cycle_offset_param_id: u32,
    #[serde(rename = "m_Speed")]
    pub speed: f32,
    #[serde(rename = "m_SpeedParamID")]
    pub speed_param_id: u32,
    #[serde(rename = "m_Loop")]
    pub looping: bool,
    #[serde(rename = "m_CycleOffset")]
    pub cycle_offset: f32,
}
#[derive(Clone, Debug, Deserialize)]
pub struct Edge {
    pub serialized_index: usize,
    pub native: EdgeNative,
    pub destination_state_index: Option<usize>,
    pub destination_state_path: Option<String>,
    pub conditions_in_source_order: Vec<Condition>,
}
#[derive(Clone, Copy, Debug, Deserialize)]
pub struct EdgeNative {
    #[serde(rename = "m_FullPathID")]
    pub full_path_hash: u32,
    #[serde(rename = "m_ID")]
    pub short_hash: u32,
    #[serde(rename = "m_HasExitTime")]
    pub has_exit_time: bool,
    #[serde(rename = "m_ExitTime")]
    pub exit_time: f32,
    #[serde(rename = "m_TransitionDuration")]
    pub duration: f32,
    #[serde(rename = "m_HasFixedDuration")]
    pub fixed_duration: bool,
    #[serde(rename = "m_TransitionOffset")]
    pub offset: f32,
    #[serde(rename = "m_InterruptionSource")]
    pub interruption_source: u32,
    #[serde(rename = "m_OrderedInterruption")]
    pub ordered_interruption: bool,
    #[serde(rename = "m_CanTransitionToSelf")]
    pub allow_self: bool,
}
#[derive(Clone, Debug, Deserialize)]
pub struct Condition {
    pub parameter: Option<String>,
    pub native: ConditionNative,
}
#[derive(Clone, Copy, Debug, Deserialize)]
pub struct ConditionNative {
    #[serde(rename = "m_ConditionMode")]
    pub mode: u32,
    #[serde(rename = "m_EventID")]
    pub param_id: u32,
    #[serde(rename = "m_EventThreshold")]
    pub threshold: f32,
}
#[derive(Clone, Debug, Deserialize)]
pub struct BlendTree {
    pub nodes: Vec<Node>,
}
#[derive(Clone, Debug, Deserialize)]
pub struct Node {
    pub serialized_node: usize,
    pub native: NodeNative,
    pub clip_pointer: Option<ClipRef>,
    pub blend_parameter: Option<String>,
}
#[derive(Clone, Debug, Deserialize)]
pub struct ClipRef {
    pub r#ref: String,
}
#[derive(Clone, Debug, Deserialize)]
pub struct NodeNative {
    #[serde(rename = "m_BlendType")]
    pub blend_type: u32,
    #[serde(rename = "m_ChildIndices")]
    pub children: Vec<usize>,
    #[serde(rename = "m_Blend1dData")]
    pub blend_1d: Thresholds,
    #[serde(rename = "m_Duration")]
    pub duration_scale: f32,
    #[serde(rename = "m_CycleOffset")]
    pub cycle_offset: f32,
    #[serde(rename = "m_Mirror")]
    pub mirror: bool,
}
#[derive(Clone, Debug, Deserialize)]
pub struct Thresholds {
    pub data: ThresholdValues,
}
#[derive(Clone, Debug, Deserialize)]
pub struct ThresholdValues {
    #[serde(rename = "m_ChildThresholdArray")]
    pub children: Vec<f32>,
}

impl Catalogue {
    pub fn load(path: impl AsRef<Path>) -> R<Self> {
        let file = std::fs::File::open(path).map_err(|e| e.to_string())?;
        let out: Self =
            serde_json::from_reader(std::io::BufReader::new(file)).map_err(|e| e.to_string())?;
        need(out.schema == 1, || {
            format!("unsupported original Animator schema {}", out.schema)
        })?;
        need(
            out.local_controller.source_id == "sharedassets3.assets:1868"
                && out.remote_controller.source_id == "sharedassets3.assets:1869",
            || "wrong original local/remote AnimatorController".into(),
        )?;
        for c in [&out.local_controller, &out.remote_controller] {
            c.parameters()?;
            for (n, l) in c.native_layer_order.iter().enumerate() {
                need(
                    l.layer_index == n && l.default_state_index < l.states.len(),
                    || format!("invalid source layer {n}"),
                )?;
                for (i, s) in l.states.iter().enumerate() {
                    need(s.state_index == i, || {
                        format!("invalid original state index {n}/{i}")
                    })?;
                    for t in &s.blend_trees {
                        for (ni, node) in t.nodes.iter().enumerate() {
                            need(
                                node.serialized_node == ni
                                    && node
                                        .native
                                        .children
                                        .iter()
                                        .all(|ci| *ci < t.nodes.len() && *ci != ni),
                                || format!("invalid original blend tree {n}/{i}/{ni}"),
                            )?;
                            if let Some(p) = &node.clip_pointer {
                                need(out.clip(&p.r#ref).is_some(), || {
                                    format!("unresolved original clip {}", p.r#ref)
                                })?;
                            }
                        }
                    }
                    c.validate_edges(l, &s.outgoing_in_source_order)?;
                }
                c.validate_edges(l, &l.any_state_in_source_order)?;
            }
        }
        let remote_has_edge = out.remote_controller.native_layer_order.iter().any(|l| {
            !l.any_state_in_source_order.is_empty()
                || l.states
                    .iter()
                    .any(|s| !s.outgoing_in_source_order.is_empty())
        });
        need(!remote_has_edge, || {
            "unexpected edges in source remote controller".into()
        })?;
        Ok(out)
    }
    pub fn clip(&self, r: &str) -> Option<&Clip> {
        self.unique_serialized_clip_headers
            .iter()
            .find(|c| c.source_id == r)
    }
}
impl Controller {
    pub fn parameters(&self) -> R<Parameters> {
        let mut cells = BTreeMap::new();
        for p in &self.parameters_in_source_order {
            let mismatch = || format!("unsupported raw original parameter {}", p.name);
            let default = match p.native_type_name.as_str() {
                "bool" => Param::Bool(p.default.as_bool().ok_or_else(mismatch)?),
                "trigger" => Param::Trigger(p.default.as_bool().ok_or_else(mismatch)?),
                "float" => Param::Float(
                    p.default
                        .as_f64()
                        .filter(|x| x.is_finite())
                        .ok_or_else(mismatch)? as f32,
                ),
                "int" => Param::Int(
                    i32::try_from(p.default.as_i64().ok_or_else(mismatch)?)
                        .map_err(|_| mismatch())?,
                ),
                _ => return Err(mismatch()),
            };
            need(cells.insert(p.name.clone(), default).is_none(), || {
                format!("duplicate Animator parameter {}", p.name)
            })?;
        }
        Ok(Parameters {
            cells,
            layer_names: self
                .native_layer_order
                .iter()
                .map(|l| l.name.clone())
                .collect(),
            weights: BTreeMap::new(),
        })
    }
    pub fn layer(&self, name: &str) -> Option<&Layer> {
        self.native_layer_order.iter().find(|l| l.name == name)
    }
    /// Runtime resolves remote state by proven serialized full-path hash, not local index.
    pub fn state_by_hash(&self, hash: u32) -> Option<(usize, &SourceState)> {
        self.native_layer_order.iter().find_map(|l| {
            l.states
                .iter()
                .find(|s| s.full_path_hash_u32 == hash)
                .map(|s| (l.layer_index, s))
        })
    }
    pub fn effective_state_speed(&self, s: &SourceState, p: &Parameters) -> R<f32> {
        if s.native_fields.speed_param_id == 0 {
            return Ok(s.native_fields.speed);
        }
        let key = self
            .parameters_in_source_order
            .iter()
            .find(|p| p.native.id == s.native_fields.speed_param_id)
            .ok_or_else(|| format!("missing speed Animator parameter for {}", s.full_path))?;
        match p.param(&key.name) {
            Some(Param::Float(f)) => Ok(s.native_fields.speed * f),
            _ => Err(format!(
                "nonfloat speed Animator parameter for {}",
                s.full_path
            )),
        }
    }
    pub(crate) fn validate_edges(&self, l: &Layer, edges: &[Edge]) -> R<()> {
        for (i, e) in edges.iter().enumerate() {
            need(e.serialized_index == i, || {
                format!("edge order differs for {}", l.name)
            })?;
            if let Some(dest) = e.destination_state_index {
                need(
                    l.states
                        .get(dest)
                        .is_some_and(|s| Some(&s.full_path) == e.destination_state_path.as_ref()),
                    || format!("incorrect original edge index/path in {}", l.name),
                )?;
            }
            for c in &e.conditions_in_source_order {
                if let Some(name) = &c.parameter {
                    need(
                        self.parameters_in_source_order
                            .iter()
                            .any(|p| p.native.id == c.native.param_id && p.name == *name),
                        || format!("incorrect original Animator parameter hash {name}"),
                    )?;
                }
            }
        }
        Ok(())
    }
}
impl Layer {
    pub fn state(&self, path: &str) -> Option<&SourceState> {
        self.states.iter().find(|s| s.full_path == path)
    }
}
impl Edge {
    /// Only conditions, not exit-time, graph queue arbitration, transition
    /// interruption, self-transition or blending. Unresolved expressions fail closed.
    pub fn conditions_pass(&self, params: &Parameters) -> R<bool> {
        for c in &self.conditions_in_source_order {
            let k = c
                .parameter
                .as_deref()
                .ok_or("unnamed transition condition")?;
            let value = params
                .param(k)
                .ok_or_else(|| format!("missing original transition parameter {k}"))?;
            let t = c.native.threshold;
            let yes = match (c.native.mode, value) {
                (1, Param::Bool(x) | Param::Trigger(x)) => x,
                (2, Param::Bool(x) | Param::Trigger(x)) => !x,
                (3, Param::Float(x)) => x > t,
                (4, Param::Float(x)) => x < t,
                (6, Param::Int(x)) if t.fract() == 0. => x == t as i32,
                (7, Param::Int(x)) if t.fract() == 0. => x != t as i32,
                _ => {
                    return Err(format!(
                        "condition {} mode {} not proved for {value:?}",
                        k, c.native.mode
                    ))
                }
            };
            if !yes {
                return Ok(false);
            }
        }
        Ok(true)
    }
}
impl SourceState {
    /// Resolves only one clip or the original ordered 1D direct-child threshold
    /// layout proved for the v81 walking tree. Nested/2D does not fall back.
    pub fn clips<'a>(&'a self, params: &Parameters) -> R<Vec<(&'a str, f32)>> {
        let [tree] = self.blend_trees.as_slice() else {
            if self.blend_trees.is_empty() {
                return Ok(Vec::new());
            }
            return Err(format!(
                "unproved original blend graph for {}",
                self.full_path
            ));
        };
        let root = tree.nodes.first().ok_or("missing motion tree root")?;
        if let Some(p) = &root.clip_pointer {
            need(
                root.native.children.is_empty() && tree.nodes.len() == 1,
                || "unexpected motion clip handoff".into(),
            )?;
            return Ok(vec![(&p.r#ref, 1.)]);
        }
        let indexes = &root.native.children;
        let thresholds = &root.native.blend_1d.data.children;
        need(
            root.native.blend_type == 0
                && indexes.len() == thresholds.len()
                && !indexes.is_empty()
                && thresholds
                    .windows(2)
                    .all(|p| p[0].is_finite() && p[1].is_finite() && p[0] < p[1]),
            || format!("not a proven original 1D tree {}", self.full_path),
        )?;
        let parameter = root
            .blend_parameter
            .as_deref()
            .ok_or("1D tree missing original parameter")?;
        let Some(Param::Float(v)) = params.param(parameter) else {
            return Err(format!("incorrect 1D float {parameter}"));
        };
        let child = |i: usize| {
            let node = tree.nodes.get(indexes[i]).ok_or("missing original child")?;
            if !node.native.children.is_empty() {
                return Err("nested 1D tree not supported");
            }
            node.clip_pointer
                .as_ref()
                .map(|p| p.r#ref.as_str())
                .ok_or("unresolved child motion")
        };
        let hi = thresholds.partition_point(|x| *x < v);
        if hi == 0 {
            return Ok(vec![(child(0)?, 1.)]);
        }
        if hi == thresholds.len() {
            return Ok(vec![(child(hi - 1)?, 1.)]);
        }
        let a = thresholds[hi - 1];
        let b = thresholds[hi];
        if v == b {
            return Ok(vec![(child(hi)?, 1.)]);
        }
        let weight = (v - a) / (b - a);
        Ok(vec![(child(hi - 1)?, 1. - weight), (child(hi)?, weight)])
    }
}
