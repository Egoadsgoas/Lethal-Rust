//! Bounded stock graph playback. Times and routes come from :1868, no Unity game process.
//! The caller evaluates these exact source clip requests against their real actor's rig;
//! no pose is invented here if a native graph feature lies outside the verified contract.
use crate::{
    graph::{Catalogue, Controller, Edge, Layer, Param, Parameters, SourceState},
    Write,
};
use std::collections::BTreeSet;

type R<T> = Result<T, String>;
const LAYERS: [&str; 4] = [
    "Base Layer",
    "EmotesNoArms",
    "HoldingItemsRightHand",
    "SpecialAnimations",
];

#[derive(Clone, Debug, PartialEq)]
pub struct ClipSample {
    pub source_id: String,
    pub time_seconds: f32,
    /// A looping source clock's period; multiply by Playing::normalized_time to preserve all crossings.
    pub loop_duration_s: Option<f64>,
    pub tree_weight: f32,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Playing {
    pub full_path_hash: u32,
    pub full_path: String,
    pub normalized_time: f64,
    pub clips: Vec<ClipSample>,
}
/// Frozen makes interruption compositing explicit. It is the captured source
/// recipe, NOT a continuing blend clock or a fabricated bind-pose substitute.
#[derive(Clone, Debug, PartialEq)]
pub enum Pose {
    State(Playing),
    Fade {
        from: Box<Pose>,
        to: Playing,
        progress: f32,
        source_frozen: bool,
    },
}
#[derive(Clone, Debug, PartialEq)]
pub struct LayerSample {
    pub source_layer: usize,
    pub source_layer_name: String,
    /// Base 1; other layer driven by managed SetLayerWeight. Mask application is external.
    pub weight: f32,
    pub pose: Pose,
    /// The active original serialized transition full-path hash, if blending.
    pub transition_full_path_hash: Option<u32>,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Key {
    Any(usize),
    State(usize, usize),
}
#[derive(Clone, Copy, Debug)]
struct Clock {
    state: usize,
    normalized: f64,
    ticks: u32,
}
impl Clock {
    fn new(state: usize, normalized: f64) -> Self {
        Self {
            state,
            normalized,
            ticks: 0,
        }
    }
    fn update(&mut self, rate: f64, seconds: f64) {
        self.normalized += rate * seconds;
        self.ticks = self.ticks.saturating_add(1);
    }
}
#[derive(Clone, Debug)]
struct Crossfade {
    key: Key,
    next: Clock,
    duration: f64,
    elapsed: f64,
    interrupted_from: Option<Box<Pose>>,
}
#[derive(Clone, Debug)]
struct Track<'a> {
    layer: &'a Layer,
    current: Clock,
    fade: Option<Crossfade>,
}

/// Scoped to the four source layers above and their supported states.
/// No retargeting, additive/higher-layer, AnimationEvents or remote replication.
#[derive(Clone, Debug)]
pub struct Playback<'a> {
    source: &'a Catalogue,
    params: Parameters,
    tracks: Vec<Track<'a>>,
}
impl<'a> Playback<'a> {
    pub fn new(source: &'a Catalogue) -> R<Self> {
        let c = &source.local_controller;
        let mut tracks = Vec::new();
        for name in LAYERS {
            let layer = c
                .layer(name)
                .ok_or_else(|| format!("source layer missing {name}"))?;
            let default = layer
                .states
                .get(layer.default_state_index)
                .ok_or("source default state missing")?;
            allowed(default)?;
            tracks.push(Track {
                layer,
                current: Clock::new(default.state_index, 0.),
                fade: None,
            });
        }
        Ok(Self {
            source,
            params: c.parameters()?,
            tracks,
        })
    }
    pub fn params(&self) -> &Parameters {
        &self.params
    }
    pub fn apply(&mut self, w: Write<'_>) -> R<()> {
        self.params.apply(w)
    }
    pub fn sample(&self) -> R<Vec<LayerSample>> {
        let mut out = Vec::new();
        for track in &self.tracks {
            out.push(track.sample(self.source, &self.params)?);
        }
        Ok(out)
    }
    /// One observed simulation frame. Failed graph selection never mutates
    /// clocks or consumes triggers. Frames larger than .25s are deliberately
    /// rejected rather than jumping over several starts, stops or exit windows.
    pub fn step(&mut self, seconds: f32) -> R<Vec<LayerSample>> {
        if !seconds.is_finite() || !(0. ..=0.25).contains(&seconds) {
            return Err("invalid/oversized Animator frame".into());
        }
        let mut tracks = self.tracks.clone();
        let mut out = Vec::new();
        let mut consumed = BTreeSet::<String>::new();
        for track in &mut tracks {
            for key in track.tick(self.source, &self.params, f64::from(seconds))? {
                if !consumed.insert(key.clone()) {
                    return Err(format!("shared trigger across paths not supported: {key}"));
                }
            }
            out.push(track.sample(self.source, &self.params)?);
        }
        for key in consumed {
            self.params.apply(Write::Reset(&key))?;
        }
        self.tracks = tracks;
        Ok(out)
    }
}

fn allowed(s: &SourceState) -> R<()> {
    // Bounded scope, not state selection or fallback (edges/destination remain from the graph).
    match s.full_path.as_str() {
        "Base Layer.Idle1"
        | "Base Layer.Walk"
        | "Base Layer.Sprint"
        | "Base Layer.WalkSideways"
        | "Base Layer.Jump"
        | "Base Layer.JumpLand"
        | "Base Layer.FallNoJump"
        | "Base Layer.CrouchDown"
        | "Base Layer.CrouchWalk"
        | "Base Layer.CrouchIdle"
        | "EmotesNoArms.New State"
        | "EmotesNoArms.Dance1"
        | "EmotesNoArms.Dance2"
        | "HoldingItemsRightHand.New State 0"
        | "HoldingItemsRightHand.GrabOneHandedItem"
        | "HoldingItemsRightHand.ThrowOneHandedItem"
        | "HoldingItemsRightHand.chooseHoldAnimation"
        | "HoldingItemsRightHand.HoldOneHandedItem"
        | "SpecialAnimations.New State"
        | "SpecialAnimations.EnterLadder"
        | "SpecialAnimations.ClimbLadder"
        | "SpecialAnimations.SpawnPlayer"
        | "SpecialAnimations.PullLever" => Ok(()),
        p => Err(format!(
            "stock Animator state not in validated playback scope: {p}"
        )),
    }
}

#[derive(Clone, Copy)]
struct Motion {
    rate: f64,
    period: Option<f64>,
}
fn motion(cat: &Catalogue, c: &Controller, s: &SourceState, p: &Parameters) -> R<Motion> {
    allowed(s)?;
    let choice = s.clips(p)?;
    // Extra parameter-driven time/mirror/offset, and per-child duration modifiers,
    // are not recreated by the port. No silent fallback when present.
    if s.native_fields.mirror
        || s.native_fields.time_param_id != 0
        || s.native_fields.mirror_param_id != 0
        || s.native_fields.cycle_offset_param_id != 0
        || s.native_fields.cycle_offset != 0.
        || s.blend_trees.iter().flat_map(|t| t.nodes.iter()).any(|n| {
            n.clip_pointer.is_some()
                && (n.native.mirror || n.native.cycle_offset != 0. || n.native.duration_scale != 1.)
        })
    {
        return Err(format!(
            "source state uses unimplemented motion modifiers: {}",
            s.full_path
        ));
    }
    let mut period = None;
    // Check ALL children (including zero-weight alternatives), so changing one
    // parameter never silently switches the normalization period.
    for n in s.blend_trees.iter().flat_map(|t| t.nodes.iter()) {
        if let Some(r) = &n.clip_pointer {
            let clip = cat.clip(&r.r#ref).ok_or("missing source clip")?;
            let d = f64::from(clip.authored_end_s) - f64::from(clip.authored_begin_s);
            if !d.is_finite()
                || d <= 0.
                || period.is_some_and(|p: f64| (p - d).abs() > 1e-8)
                || clip.timing_flags.cycle_offset != 0.
                || clip.timing_flags.mirror
                || s.native_fields.looping != clip.timing_flags.looping
            {
                return Err(format!(
                    "unproved stock state/clip period or timing: {} {}",
                    s.full_path, clip.source_id
                ));
            }
            period = Some(d);
        }
    }
    if choice.is_empty() && period.is_some() {
        return Err("unsupported nonempty source motion resolution".into());
    }
    let speed = f64::from(c.effective_state_speed(s, p)?);
    if !speed.is_finite() {
        return Err("invalid authored state speed".into());
    }
    Ok(Motion {
        rate: period.map_or(0., |len| speed / len),
        period,
    })
}
fn playing(
    cat: &Catalogue,
    c: &Controller,
    s: &SourceState,
    clock: Clock,
    p: &Parameters,
) -> R<Playing> {
    let choice = s.clips(p)?;
    if !choice.is_empty() {
        motion(cat, c, s, p)?;
    }
    let phase = if s.native_fields.looping {
        clock.normalized.rem_euclid(1.)
    } else {
        clock.normalized.clamp(0., 1.)
    };
    let mut clips = Vec::new();
    for (id, weight) in choice {
        let clip = cat.clip(id).ok_or("source clip vanished")?;
        let t = f64::from(clip.authored_begin_s)
            + phase * (f64::from(clip.authored_end_s) - f64::from(clip.authored_begin_s));
        clips.push(ClipSample {
            source_id: id.into(),
            time_seconds: t as f32,
            loop_duration_s: clip.timing_flags.looping.then_some(
                f64::from(clip.authored_end_s) - f64::from(clip.authored_begin_s),
            ),
            tree_weight: weight,
        });
    }
    Ok(Playing {
        full_path: s.full_path.clone(),
        full_path_hash: s.full_path_hash_u32,
        normalized_time: clock.normalized,
        clips,
    })
}

impl<'a> Track<'a> {
    fn state(&self, clock: Clock) -> &'a SourceState {
        &self.layer.states[clock.state]
    }
    fn sample(&self, cat: &Catalogue, p: &Parameters) -> R<LayerSample> {
        let c = &cat.local_controller;
        let current = playing(cat, c, self.state(self.current), self.current, p)?;
        let pose = if let Some(f) = &self.fade {
            let source_frozen = f.interrupted_from.is_some();
            Pose::Fade {
                from: f
                    .interrupted_from
                    .clone()
                    .unwrap_or_else(|| Box::new(Pose::State(current))),
                to: playing(cat, c, self.state(f.next), f.next, p)?,
                progress: (f.elapsed / f.duration).clamp(0., 1.) as f32,
                source_frozen,
            }
        } else {
            Pose::State(current)
        };
        Ok(LayerSample {
            source_layer: self.layer.layer_index,
            source_layer_name: self.layer.name.clone(),
            weight: if self.layer.layer_index == 0 {
                1.
            } else {
                p.weight(&self.layer.name).unwrap_or(0.)
            },
            pose,
            transition_full_path_hash: self
                .fade
                .as_ref()
                .map(|fade| self.find(fade.key).native.full_path_hash),
        })
    }
    fn find(&self, key: Key) -> &'a Edge {
        match key {
            Key::Any(i) => &self.layer.any_state_in_source_order[i],
            Key::State(s, i) => &self.layer.states[s].outgoing_in_source_order[i],
        }
    }
    fn queue(&self) -> R<Vec<(Key, Clock)>> {
        let c = self.current;
        let mut q = (0..self.layer.any_state_in_source_order.len())
            .map(|i| (Key::Any(i), c))
            .collect::<Vec<_>>();
        let mut add_state = |o: Clock| {
            q.extend(
                (0..self.state(o).outgoing_in_source_order.len())
                    .map(|i| (Key::State(o.state, i), o)),
            );
        };
        match self.fade.as_ref() {
            None => add_state(c),
            Some(f) => match self.find(f.key).native.interruption_source {
                0 => {}
                1 => add_state(c),
                2 => add_state(f.next),
                3 => {
                    add_state(c);
                    add_state(f.next);
                }
                4 => {
                    add_state(f.next);
                    add_state(c);
                }
                v => return Err(format!("unproved source interruption mode {v}")),
            },
        }
        Ok(q)
    }
    fn pick(&self, cat: &Catalogue, p: &Parameters, dt: f64) -> R<Option<(Key, f64)>> {
        for (key, clock) in self.queue()? {
            let active = self.fade.as_ref().map(|f| f.key);
            let edge = self.find(key);
            if Some(key) == active && (!matches!(key, Key::Any(_)) || !edge.native.allow_self) {
                if edge.native.ordered_interruption {
                    break;
                }
                continue;
            }
            let dest = edge.destination_state_index;
            if matches!(key, Key::Any(_))
                && !edge.native.allow_self
                && (dest == Some(self.current.state)
                    || self
                        .fade
                        .as_ref()
                        .is_some_and(|f| dest == Some(f.next.state)))
            {
                continue;
            }
            if !edge.conditions_pass(p)? {
                continue;
            }
            let motion = if edge.native.has_exit_time {
                Some(motion(cat, &cat.local_controller, self.state(clock), p)?)
            } else {
                None
            };
            let Some(at) = edge_exit_at(edge, self.state(clock), clock, motion, dt)? else {
                continue;
            };
            return Ok(Some((key, at)));
        }
        Ok(None)
    }
    fn run_clocks(&mut self, cat: &Catalogue, p: &Parameters, seconds: f64) -> R<()> {
        if seconds <= 0. {
            return Ok(());
        }
        let now = motion(cat, &cat.local_controller, self.state(self.current), p)?;
        if let Some(f) = &self.fade {
            let next = motion(cat, &cat.local_controller, self.state(f.next), p)?;
            let f = self.fade.as_mut().expect("checked above");
            f.next.update(next.rate, seconds);
            f.elapsed += seconds;
        }
        self.current.update(now.rate, seconds);
        Ok(())
    }
    fn tick(&mut self, cat: &Catalogue, p: &Parameters, dt: f64) -> R<Vec<String>> {
        if dt == 0. {
            return Ok(Vec::new());
        }
        // Never allow an interruption after a fade would already be complete.
        let evaluation_window = self
            .fade
            .as_ref()
            .map_or(dt, |f| dt.min(f.duration - f.elapsed));
        let chosen = self.pick(cat, p, evaluation_window)?;
        let mut tick_remaining = dt;
        let mut consumed = Vec::new();
        if let Some((id, at)) = chosen {
            self.run_clocks(cat, p, at)?;
            tick_remaining -= at;
            let edge = self.find(id);
            if !edge.native.fixed_duration
                || !edge.native.duration.is_finite()
                || edge.native.duration < 0.
                || !edge.native.offset.is_finite()
                || !(0. ..=1.).contains(&edge.native.offset)
            {
                return Err("authored edge duration/offset mode not supported".into());
            }
            let dest = edge
                .destination_state_index
                .ok_or("source selector/exit state needs its own scheduler")?;
            let next = Clock::new(dest, f64::from(edge.native.offset));
            motion(cat, &cat.local_controller, self.state(next), p)?;
            if edge.native.duration == 0. {
                self.current = next;
                self.fade = None;
            } else {
                let frozen = if self.fade.is_some() {
                    let new_pose = self.sample(cat, p)?.pose;
                    if pose_depth(&new_pose) >= 8 {
                        return Err("excessive source graph interruption depth".into());
                    }
                    Some(Box::new(new_pose))
                } else {
                    None
                };
                self.fade = Some(Crossfade {
                    key: id,
                    next,
                    duration: f64::from(edge.native.duration),
                    elapsed: 0.,
                    interrupted_from: frozen,
                });
            }
            for c in &edge.conditions_in_source_order {
                if c.native.mode == 1 {
                    if let Some(k) = &c.parameter {
                        if p.param(k) == Some(Param::Trigger(true)) {
                            consumed.push(k.clone());
                        }
                    }
                }
            }
        }
        // At most one selected edge in a frame; normalized time after completion
        // advances from the actual destination clock, never from zero again.
        if let Some(f) = &self.fade {
            let until = (f.duration - f.elapsed).max(0.);
            let segment = tick_remaining.min(until);
            self.run_clocks(cat, p, segment)?;
            tick_remaining -= segment;
            if let Some(f) = self
                .fade
                .as_ref()
                .filter(|f| f.elapsed >= f.duration - 1e-12)
            {
                self.current = f.next;
                self.fade = None;
            }
        }
        self.run_clocks(cat, p, tick_remaining)?;
        Ok(consumed)
    }
}
fn pose_depth(p: &Pose) -> usize {
    match p {
        Pose::State(_) => 1,
        Pose::Fade { from, .. } => 1 + pose_depth(from),
    }
}

fn edge_exit_at(
    edge: &Edge,
    state: &SourceState,
    clock: Clock,
    info: Option<Motion>,
    dt: f64,
) -> R<Option<f64>> {
    if !edge.native.has_exit_time {
        return Ok(Some(0.));
    }
    let threshold = f64::from(edge.native.exit_time);
    let motion = info.ok_or("missing original clock for timed edge")?;
    if motion.period.is_none() || !threshold.is_finite() || threshold < 0. || motion.rate < 0. {
        return Err(format!(
            "unsupported timed source edge in {}",
            state.full_path
        ));
    }
    if motion.rate == 0. || dt <= 0. {
        return Ok(None);
    }
    // Unity documents exitTime zero cannot fire on the first evaluation.
    // The audited CrouchDown :1315 is nonlooping; allow the start marker on
    // its next evaluation even if it entered through an in-progress fade.
    if threshold == 0. && !state.native_fields.looping {
        return Ok((clock.ticks > 0).then_some(0.));
    }
    let phase = clock.normalized;
    let target = if state.native_fields.looping && threshold < 1. {
        let first = phase.floor() + threshold;
        if first < phase && !(threshold == 0. && clock.ticks == 1) {
            first + 1.
        } else {
            first
        }
    } else {
        threshold
    };
    if target < phase {
        return Ok(None);
    }
    let at = (target - phase) / motion.rate;
    Ok((at <= dt).then_some(at))
}
