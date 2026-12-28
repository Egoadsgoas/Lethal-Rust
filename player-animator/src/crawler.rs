//! Stock Crawler/Thumper Animator bindings. This does not spawn AI, move an
//! agent, perform damage, or choose behaviour; it mirrors authorised writes
//! and returns source graph selections from already known actor state.
use crate::{
    graph::{Clip, Controller, Edge, Parameters, SourceState},
    Write,
};
use serde::Deserialize;
use std::path::Path;

type R<T> = Result<T, String>;

#[derive(Clone, Debug, Deserialize)]
pub struct CrawlerGraph {
    schema: u32,
    pub source_type: String,
    pub source_animator_id: String,
    pub animator_root_transform: String,
    source_prefab: Pointer,
    source_ai: AiBinding,
    source_animator: NativeAnimator,
    pub controller: Controller,
    pub clips: Vec<Clip>,
    enemy_behaviours: Vec<Behaviour>,
}
#[derive(Clone, Debug, Deserialize)]
struct Pointer {
    r#ref: String,
}
#[derive(Clone, Debug, Deserialize)]
struct AiBinding {
    source_script_id: String,
    source_creature_animator_pointer: Pointer,
    native_script_identity: Script,
}
#[derive(Clone, Debug, Deserialize)]
struct Script {
    assembly: String,
    class: String,
}
#[derive(Clone, Debug, Deserialize)]
struct NativeAnimator {
    #[serde(rename = "m_Controller")]
    controller: Pointer,
    #[serde(rename = "m_Avatar")]
    avatar: Option<Pointer>,
    #[serde(rename = "m_ApplyRootMotion")]
    apply_root_motion: bool,
}
#[derive(Clone, Debug, Deserialize)]
struct Behaviour {
    name: String,
    #[serde(rename = "parameterString")]
    parameter: String,
}
impl CrawlerGraph {
    pub fn load(path: impl AsRef<Path>) -> R<Self> {
        let file = std::fs::File::open(path).map_err(|e| e.to_string())?;
        let out: Self =
            serde_json::from_reader(std::io::BufReader::new(file)).map_err(|e| e.to_string())?;
        if out.schema != 1
            || out.source_type != "sharedassets1.assets:17481"
            || out.source_prefab.r#ref != "sharedassets1.assets:7687"
            || out.source_ai.source_script_id != "sharedassets1.assets:19016"
            || out.source_ai.native_script_identity.class != "CrawlerAI"
            || out.source_ai.native_script_identity.assembly != "Assembly-CSharp"
            || out.source_animator_id != "sharedassets1.assets:16682"
            || out.source_ai.source_creature_animator_pointer.r#ref != out.source_animator_id
            || out.source_animator.controller.r#ref != out.controller.source_id
            || out.controller.source_id != "sharedassets1.assets:2500"
            || out.source_animator.avatar.is_some()
            || out.source_animator.apply_root_motion
        {
            return Err("wrong original Crawler typed source chain".into());
        }
        let [base] = out.controller.native_layer_order.as_slice() else {
            return Err("Crawler needs exactly one source base layer".into());
        };
        if base.layer_index != 0
            || base.name != "Base Layer"
            || base.states.len() != 8
            || base.default_state_index != 0
            || out.clips.len() != 8
            || out.enemy_behaviours.len() != 2
            || out.enemy_behaviours[0].name != "searching"
            || out.enemy_behaviours[1].name != "chasing"
            || out.enemy_behaviours.iter().any(|b| !b.parameter.is_empty())
        {
            return Err(
                "source Crawler behaviour or graph changed; do not infer chase animation parameter"
                    .into(),
            );
        }
        out.controller.parameters()?;
        for (i, s) in base.states.iter().enumerate() {
            if i != s.state_index {
                return Err("original Crawler state index mismatch".into());
            }
            for p in s
                .blend_trees
                .iter()
                .flat_map(|t| t.nodes.iter())
                .filter_map(|n| n.clip_pointer.as_ref())
            {
                if !out.clips.iter().any(|c| c.source_id == p.r#ref) {
                    return Err("unbound original Crawler clip".into());
                }
            }
            out.controller
                .validate_edges(base, &s.outgoing_in_source_order)?;
        }
        out.controller
            .validate_edges(base, &base.any_state_in_source_order)?;
        Ok(out)
    }
    pub fn parameters(&self) -> R<Parameters> {
        self.controller.parameters()
    }
    pub fn default_state(&self) -> &SourceState {
        &self.controller.native_layer_order[0].states[0]
    }
    /// Deterministic stock pending edge with current-state hash and an explicit
    /// authoritative exit-marker result. Works for a settled source branch only;
    /// does not pretend to predict an Animator clock or an active interruption.
    pub fn select<'a>(
        &'a self,
        params: &Parameters,
        current_hash: u32,
        mut authored_exit_reached: impl FnMut(&Edge) -> bool,
    ) -> R<Option<Goto<'a>>> {
        let l = &self.controller.native_layer_order[0];
        let (_, s) = self
            .controller
            .state_by_hash(current_hash)
            .ok_or("unknown source Crawler state hash")?;
        for (e, any) in l
            .any_state_in_source_order
            .iter()
            .map(|e| (e, true))
            .chain(s.outgoing_in_source_order.iter().map(|e| (e, false)))
        {
            let id = e
                .destination_state_index
                .ok_or("source Crawler selector transition not implemented")?;
            if any && id == s.state_index && !e.native.allow_self {
                continue;
            }
            if !e.conditions_pass(params)? || (e.native.has_exit_time && !authored_exit_reached(e))
            {
                continue;
            }
            return Ok(Some(Goto {
                edge: e,
                destination: &l.states[id],
                any_state: any,
            }));
        }
        Ok(None)
    }
}
#[derive(Clone, Copy, Debug)]
pub struct Goto<'a> {
    pub edge: &'a Edge,
    pub destination: &'a SourceState,
    pub any_state: bool,
}

/// CrawlerAI.CalculateAgentSpeed before it updates velocity. Exact zero stuns
/// and leaves the previous speedMultiplier untouched. No attack or navigation is executed.
pub fn speed_writes(
    stun_normalized_timer: f32,
    average_velocity: f32,
    mut emit: impl FnMut(Write<'static>),
) {
    if stun_normalized_timer >= 0. {
        emit(Write::Bool("stunned", true));
    } else {
        emit(Write::Bool("stunned", false));
        emit(Write::Float(
            "speedMultiplier",
            (average_velocity / 12. * 2.5).clamp(0.1, 6.),
        ));
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CrawlerEvent {
    /// Callback executed by the stock client (after RPC authority checks).
    HitPlayer { in_special: bool },
    Damaged {
        already_dead: bool,
        in_special: bool,
    },
    /// The original timed sequence already accepted its target. This signal
    /// never fabricates a target or starts a special action.
    EatPlayerAccepted,
    /// Lowercase stunned is the only one of the source's three spellings
    /// actually declared in this controller. Absent string keys are not set.
    DeadAccepted,
}
pub fn event_writes(event: CrawlerEvent, mut emit: impl FnMut(Write<'static>)) {
    match event {
        CrawlerEvent::HitPlayer { in_special: false } => emit(Write::Trigger("HitPlayer")),
        CrawlerEvent::Damaged {
            already_dead: false,
            in_special: false,
        } => emit(Write::Trigger("HurtEnemy")),
        CrawlerEvent::EatPlayerAccepted => emit(Write::Trigger("EatPlayer")),
        CrawlerEvent::DeadAccepted => {
            emit(Write::Bool("stunned", false));
            emit(Write::Trigger("KillEnemy"));
            emit(Write::Bool("Dead", true));
        }
        _ => {}
    }
}
