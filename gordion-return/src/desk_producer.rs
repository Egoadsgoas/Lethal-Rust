//! Sole-local Gordion desk producers. No calls to Unity, audio devices, or RPC transport.
//! The caller owns authoritative input, loaded world queries, carried object transfer and its frame clock.
use crate::desk_link::DeskReceiptMailbox;
use lre_original_company_sale as sale;
use serde_json::Value;
use std::{num::NonZeroU64, sync::Arc};

const BELL_PICK: &str = "level7:2943";
const BELL_TRIGGER: &str = "level7:3273";
const BELL_ACTUATOR: &str = "level7:3338";
const BELL_AUDIO: &str = "level7:3124";
const LISTENER_BOX: &str = "level7:2915";
const LISTENER_OWNER: &str = "level7:171";
const CONTROLLER: &str = "sharedassets7.assets:114";
const MOOD: &str = "sharedassets3.assets:34524";
const CLOSE: &str = "sharedassets7.assets:80";
const OPEN: &str = "sharedassets7.assets:81";
const PICK_MASK: u32 = 1_073_742_656;
const NOISE_MASK: u32 = 8_912_896;
const MAX_REACH: f32 = 3.0;
const WAKE_LEVEL: f32 = 5.;
type Vec3 = [f32; 3];
pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    InvalidSourceAsset,
    UnsupportedMood,
    NoActiveLocalVisit,
    InvalidFrameDelta,
    ActorNotEligible,
    WrongFirstHit,
    UnsupportedPostWakeBell,
    TriggerCoolingDown,
    WorldUnverified,
    UnsupportedIdleOrJudgement,
    UnexpectedGraphState,
    Sale(sale::Reject),
}

impl From<sale::Reject> for Error {
    fn from(value: sale::Reject) -> Self {
        Self::Sale(value)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PickRay {
    pub eye: Vec3,
    pub forward: Vec3,
    pub reach_m: f32,
    pub mask: u32,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PickHit<'a> {
    pub collider_source_id: &'a str,
    pub layer: u8,
    pub game_object_source_id: &'a str,
    pub tag: &'a str,
    pub distance_m: f32,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NoiseSphere {
    pub source_audio_id: &'static str,
    pub position: Vec3,
    pub radius_m: f32,
    pub layer_mask: u32,
    pub loudness: f32,
    pub noise_id: i32,
}
/// Exactly one runtime-owned scene/collider view for this frame.
/// Never return the desired collider through a nearer stock-mask occluder. Use the actual project
/// QueryTriggerInteraction.UseGlobal, and the still-loaded scene including dynamic props/other worlds.
/// The noise query must honor OverlapSphereNonAlloc and interface ownership, not the pick collider.
pub trait WorldQueries {
    fn scoped_to_company_visit(&self, visit: NonZeroU64) -> bool;
    fn first_stock_hover(&self, ray: PickRay) -> Result<Option<PickHit<'_>>>;
    fn desk_noise_listener_received(
        &self,
        noise: NoiseSphere,
        collider: &str,
        owner: &str,
    ) -> Result<bool>;
}

/// Snapshot of the real owner's input/PlayerControllerB/InteractTrigger gate for this single press.
/// The upper layer checks Interact_performed and InteractTriggerUseConditionsMet (not just a mouse
/// edge). This producer additionally enforces stock actual physics, identity, hand count and cooldown.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BellPress {
    pub eye: Vec3,
    pub forward: Vec3,
    pub original_player_action_eligible: bool,
    pub two_handed: bool,
    pub hangar_doors_closed: bool,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BellEffect {
    pub animator_trigger: (&'static str, &'static str),
    pub source_sound: (&'static str, &'static str),
    pub noise: NoiseSphere,
    pub listener_received: bool,
    pub opened_source_door: bool,
    pub native_door_open_sfx: Option<(&'static str, &'static str)>,
}

#[derive(Clone)]
struct Track {
    initial: f32,
    keys: Vec<(f32, [f32; 4])>,
}
impl Track {
    fn sample(&self, t: f32) -> f32 {
        if let Some((at, [a, b, c, d])) = self.keys.iter().rev().find(|(at, _)| *at <= t) {
            let dt = t - at;
            ((a * dt + b) * dt + c) * dt + d
        } else {
            self.initial
        }
    }
}
#[derive(Clone)]
struct Clip {
    end_s: f32,
    counter: [Track; 3],
}
impl Clip {
    fn local_counter(&self, clip_s: f32) -> Vec3 {
        self.counter.each_ref().map(|t| t.sample(clip_s))
    }
}
#[derive(Clone)]
pub struct ProducerSource {
    bank: sale::Source,
    bell_position: Vec3,
    counter_position: Vec3,
    cooldown: f32,
    loudness: f32,
    distance_limit: f32,
    sensitivity: f32,
    clips: [Clip; 3],
    open_blend_s: f32,
    hook_blend_s: f32,
    event_s: f32,
}
fn bad<T>() -> Result<T> {
    Err(Error::InvalidSourceAsset)
}
fn n(v: &Value) -> Result<f32> {
    let v = v.as_f64().ok_or(Error::InvalidSourceAsset)? as f32;
    if v.is_finite() {
        Ok(v)
    } else {
        bad()
    }
}
fn vec3(v: &Value) -> Result<Vec3> {
    Ok([n(&v[0])?, n(&v[1])?, n(&v[2])?])
}
fn literal(v: &Value, expected: &[(&str, i64)]) -> bool {
    expected.iter().all(|(k, x)| v[*k] == *x)
}
impl ProducerSource {
    pub fn from_extracted(gameplay: &Value, fixture: &Value, inspect: &Value) -> Result<Self> {
        let bank = sale::Source::from_extracted(gameplay, fixture)?;
        let d = &fixture["desk"];
        let b = &fixture["bell"];
        let bell = &b["press_interaction"];
        let anim = &d["window_hook_animator"];
        let actuator = &b["actuator"];
        let af = &actuator["native_fields"];
        let mood = &d["initial_mood_source"];
        let p = &fixture["player_interaction_authority"];
        let ev = &bell["persistent_event"];
        if inspect["schema"] != 1
            || inspect["TimeOfDay"]["source_id"] != "level3:7069"
            || inspect["TimeOfDay"]["typed_class"] != "TimeOfDay"
            || !inspect["TimeOfDay"]["currentCompanyMood"].is_null()
            || inspect["TimeOfDay"]["CommonCompanyMoods"]
                != serde_json::json!([
                    MOOD,
                    "sharedassets3.assets:34525",
                    "sharedassets3.assets:34523"
                ])
            || inspect["PhysicsManager"]["source_id"] != "globalgamemanagers:10"
            || inspect["PhysicsManager"]["m_QueriesHitTriggers"] != true
            || inspect["PhysicsManager"]["m_QueriesHitBackfaces"] != false
            || inspect["Bell"]["source_id"] != BELL_TRIGGER
            || inspect["Bell"]["typed_class"] != "InteractTrigger"
            || n(&inspect["Bell"]["currentCooldownValue"])? != 0.
            || inspect["Bell"]["RandomChanceTrigger"] != 0
            || inspect["NoiseReceiver"]["source_id"] != LISTENER_BOX
            || inspect["NoiseReceiver"]["game_object_id"] != LISTENER_OWNER
            || inspect["NoiseReceiver"]["typed_kind"] != "BoxCollider"
            || inspect["NoiseReceiver"]["enabled"] != true
            || inspect["NoiseReceiver"]["isTrigger"] != false
            || d["source_host"]["object_id"] != LISTENER_OWNER
            || d["native_fields"]["doorOpen"] != 0
            || n(&d["native_fields"]["timeSinceAttacking"])? != 0.
            || n(&d["native_fields"]["timesHearingNoise"])? != 0.
            || d["native_fields"]["deskAudio"]["ref"] != "level7:3146"
            || d["native_fields"]["doorOpenSFX"]["ref"] != "sharedassets7.assets:104"
            || d["native_fields"]["currentMood"]["ref"] != MOOD
            || mood["source_id"] != MOOD
            || mood["typed_script"]["class"] != "CompanyMood"
            || n(&mood["native_fields"]["startingPatience"])? != 3.
            || !literal(
                &mood["native_fields"],
                &[("mustBeWokenUp", 1), ("desiresSilence", 1)],
            )
            || n(&mood["native_fields"]["sensitivity"])? != 0.7
            || bell["source_id"] != BELL_TRIGGER
            || bell["source_host"]["object_id"] != "level7:248"
            || bell["source_host"]["transform_id"] != "level7:1122"
            || bell["box"]["source_id"] != BELL_PICK
            || bell["box"]["layer"] != 9
            || bell["source_game_object_tag"] != 20001
            || ev["m_Target"]["ref"] != BELL_ACTUATOR
            || ev["m_MethodName"] != "TriggerAnimation"
            || !literal(ev, &[("m_Mode", 0), ("m_CallState", 2)])
            || !literal(
                &bell["fields"],
                &[
                    ("interactable", 1),
                    ("holdInteraction", 0),
                    ("oneHandedItemAllowed", 1),
                    ("twoHandedItemAllowed", 0),
                    ("interactCooldown", 1),
                    ("triggerOnce", 0),
                    ("specialCharacterAnimation", 0),
                    ("allowUseWhileInAnimation", 0),
                    ("isLadder", 0),
                ],
            )
            || n(&bell["fields"]["cooldownTime"])? != 0.4
            || actuator["source_id"] != BELL_ACTUATOR
            || actuator["typed_script"]["class"] != "AnimatedObjectTrigger"
            || !literal(
                af,
                &[
                    ("makeAudibleNoise", 1),
                    ("isBool", 0),
                    ("boolValue", 0),
                    ("triggerByChance", 0),
                    ("playAudiosInSequence", 0),
                ],
            )
            || af["m_GameObject"]["ref"] != "level7:248"
            || af["triggerAnimator"]["ref"] != "level7:3154"
            || af["animationString"] != "press"
            || af["thisAudioSource"]["ref"] != BELL_AUDIO
            || !af["playWhileTrue"].is_null()
            || n(&af["noiseLoudness"])? != 1.25
            || af["boolFalseAudios"]
                .as_array()
                .is_none_or(|a| a.len() != 1)
            || af["boolFalseAudios"][0]["ref"] != "sharedassets7.assets:94"
            || b["native_audio_source"]["ref"] != BELL_AUDIO
            || b["native_audio_source"]["fields"]["m_GameObject"]["ref"] != "level7:248"
            || b["no_direct_sale_event"] != true
            || p["original_scene_player_id"] != "level3:6903"
            || n(&p["native_grab_distance_m"])? != MAX_REACH
            || p["stock_managed_interactableObjectsMask"] != PICK_MASK
            || anim["source_animator_id"] != sale::DESK_ANIMATOR
            || anim["source_owner"]["object_id"] != LISTENER_OWNER
            || anim["animator_fields"]["m_GameObject"]["ref"] != LISTENER_OWNER
            || anim["animator_fields"]["m_Controller"]["ref"] != CONTROLLER
            || anim["animator_fields"]["m_Enabled"] != 1
            || anim["animator_fields"]["m_CullingMode"] != 0
            || anim["animator_fields"]["m_UpdateMode"] != 0
        {
            return bad();
        }

        // :3124 AudioSource and :2943 Bell BoxCollider own the same GO/Transform.
        // Use the owning Transform matrix position, not BoxCollider.center.
        let m = &bell["source_host"]["worldMatrixUnityRowMajor"];
        let bell_position = [n(&m[0][3])?, n(&m[1][3])?, n(&m[2][3])?];
        let counter_position = vec3(&d["source_pick_ray_host"]["box"]["world_position_unity"])?;
        let graph = &anim["controller"];
        let params = graph["parameters_in_source_order"]
            .as_array()
            .ok_or(Error::InvalidSourceAsset)?;
        let layers = graph["native_layer_order"]
            .as_array()
            .ok_or(Error::InvalidSourceAsset)?;
        if graph["source_id"] != CONTROLLER
            || params.len() != 3
            || layers.len() != 1
            || layers[0]["default_state_index"] != 0
            || layers[0]["any_state_in_source_order"]
                .as_array()
                .is_none_or(|a| !a.is_empty())
        {
            return bad();
        }
        for (i, (name, id, type_id)) in [
            ("doorOpen", 332116098_u64, 4),
            ("GrabItems", 1016018137, 9),
            ("GrabbingItems", 3590813715, 4),
        ]
        .into_iter()
        .enumerate()
        {
            if params[i]["name"] != name
                || params[i]["native"]["m_ID"] != id
                || params[i]["native"]["m_Type"] != type_id
                || params[i]["default"] != false
            {
                return bad();
            }
        }
        let states = layers[0]["states"]
            .as_array()
            .ok_or(Error::InvalidSourceAsset)?;
        if states.len() != 4 {
            return bad();
        }
        let check_edge = |from: usize,
                          order: usize,
                          to: usize,
                          cond: &[(u64, u64)],
                          duration: f32|
         -> Result<f32> {
            let e = &states[from]["outgoing_in_source_order"][order]["native"];
            let cs = e["m_ConditionConstantArray"]
                .as_array()
                .ok_or(Error::InvalidSourceAsset)?;
            if cs.len() != cond.len()
                || e["m_DestinationState"] != to
                || e["m_HasExitTime"] != false
                || e["m_HasFixedDuration"] != true
                || e["m_InterruptionSource"] != 0
                || n(&e["m_TransitionOffset"])? != 0.
                || n(&e["m_TransitionDuration"])? != duration
            {
                return bad();
            }
            for (row, (param, mode)) in cs.iter().zip(cond) {
                if row["data"]["m_EventID"] != *param || row["data"]["m_ConditionMode"] != *mode {
                    return bad();
                }
            }
            n(&e["m_TransitionDuration"])
        };
        let open_blend_s = check_edge(0, 0, 2, &[(332116098, 1)], 0.07)?;
        let hook_blend_s = check_edge(2, 0, 1, &[(3590813715, 1)], 0.1)?;
        check_edge(2, 1, 0, &[(332116098, 2)], 0.07)?;
        check_edge(1, 0, 0, &[(3590813715, 2), (332116098, 2)], 0.1)?;
        check_edge(1, 1, 3, &[(1016018137, 1)], 0.1)?;
        for (i, (role, clip, pathhash, outgoing)) in [
            ("DoorClose", CLOSE, 3_200_450_114_u64, 1),
            ("HookSwoop", sale::HOOK_CLIP, 276_668_591, 2),
            ("DoorOpen", OPEN, 8_864_718, 2),
            ("HookSwoop 0", sale::HOOK_CLIP, 231_544_130, 2),
        ]
        .into_iter()
        .enumerate()
        {
            let s = &states[i];
            let tree = &s["blend_trees"][0];
            let nodes = tree["nodes"].as_array().ok_or(Error::InvalidSourceAsset)?;
            if s["state_index"] != i
                || s["name"] != role
                || s["full_path_hash_u32"] != pathhash
                || s["outgoing_in_source_order"].as_array().map(Vec::len) != Some(outgoing)
                || nodes.len() != 1
                || nodes[0]["clip_pointer"]["ref"] != clip
                || nodes[0]["native"]["m_ChildIndices"]
                    .as_array()
                    .is_none_or(|a| !a.is_empty())
                || n(&s["native_fields"]["m_Speed"])? != 1.
                || s["native_fields"]["m_Loop"] != false
                || s["native_fields"]["m_WriteDefaultValues"] != true
                || !literal(
                    &s["native_fields"],
                    &[
                        ("m_SpeedParamID", 0),
                        ("m_TimeParamID", 0),
                        ("m_CycleOffsetParamID", 0),
                        ("m_MirrorParamID", 0),
                    ],
                )
            {
                return bad();
            }
        }
        let initial_tf = d["source_pick_ray_host"]["source_host"]["ancestry"]
            .as_array()
            .and_then(|a| a.last())
            .ok_or(Error::InvalidSourceAsset)?;
        if initial_tf["id"] != "level7:1390" || initial_tf["object_id"] != "level7:517" {
            return bad();
        }
        let read_clip = |id: &str, expected_end: f32| -> Result<Clip> {
            let row = &anim["clips"][id];
            if row["source_id"] != id
                || n(&row["start_s"])? != 0.
                || n(&row["end_s"])? != expected_end
                || row["source_clip_settings"]["m_LoopTime"] != false
            {
                return bad();
            }
            let events = row["source_events"]
                .as_array()
                .ok_or(Error::InvalidSourceAsset)?;
            if id == sale::HOOK_CLIP {
                if events.len() != 1
                    || events[0]["functionName"] != sale::SELL_EVENT
                    || n(&events[0]["time"])? != sale::SELL_EVENT_S
                    || !events[0]["objectReferenceParameter"].is_null()
                {
                    return bad();
                }
            } else if !events.is_empty() {
                return bad();
            }
            let rows = row["tracks"].as_array().ok_or(Error::InvalidSourceAsset)?;
            let mut tracks = Vec::new();
            for axis in ["x", "y", "z"] {
                let hits = rows
                    .iter()
                    .filter(|v| {
                        v["transform_id"] == "level7:1390"
                            && v["property"] == "localPosition"
                            && v["axis"] == axis
                    })
                    .collect::<Vec<_>>();
                if id != sale::HOOK_CLIP {
                    // :80/:81 have NO :1390 channel. Preserve the verified scene Transform default
                    // (all four authored states have WriteDefaultValues). Never infer a zero offset.
                    let samples = anim["samples"][id]
                        .as_array()
                        .ok_or(Error::InvalidSourceAsset)?;
                    let initial = n(&initial_tf["localPosition"][axis])?;
                    if !hits.is_empty() || samples.len() != 2 {
                        return bad();
                    }
                    for row in samples {
                        if n(
                            &row["transforms"]["level7:1390"]["source_sample_local_transform"]
                                ["localPosition"][axis],
                        )? != initial
                        {
                            return bad();
                        }
                    }
                    tracks.push(Track {
                        initial,
                        keys: vec![],
                    });
                    continue;
                }
                let [tr] = hits.as_slice() else {
                    return bad();
                };
                if tr["exact_colliders_on_target_go"][0] != sale::DESK_COLLIDER {
                    return bad();
                }
                let keys = tr["keys"].as_array().ok_or(Error::InvalidSourceAsset)?;
                let mut out = Vec::new();
                for k in keys {
                    let t = n(&k["time"])?;
                    if !(0. ..=expected_end).contains(&t)
                        || out.last().is_some_and(|(prev, _)| *prev >= t)
                    {
                        return bad();
                    }
                    let c = &k["coefficients"];
                    out.push((t, [n(&c[0])?, n(&c[1])?, n(&c[2])?, n(&c[3])?]));
                }
                tracks.push(Track {
                    initial: n(&tr["source_before_first_key_value"])?,
                    keys: out,
                });
            }
            Ok(Clip {
                end_s: expected_end,
                counter: tracks.try_into().map_err(|_| Error::InvalidSourceAsset)?,
            })
        };
        let clips = [
            read_clip(CLOSE, 16. / 60.)?,
            read_clip(OPEN, 16. / 60.)?,
            read_clip(sale::HOOK_CLIP, 1.8)?,
        ];
        // Static ray/AABB is legitimate only until :82 starts moving InteractCube.
        let mut static_pos = None;
        for clip in &clips[..2] {
            let p = clip.local_counter(0.);
            if static_pos.is_some_and(|q| q != p)
                || clip.counter.iter().any(|t| {
                    t.keys
                        .iter()
                        .any(|(_, abc)| abc != &[0., 0., 0., t.initial])
                })
            {
                return bad();
            }
            static_pos = Some(p);
        }
        Ok(Self {
            bank,
            bell_position,
            counter_position,
            clips,
            open_blend_s,
            hook_blend_s,
            cooldown: n(&bell["fields"]["cooldownTime"])?,
            sensitivity: n(&mood["native_fields"]["sensitivity"])?,
            loudness: n(&af["noiseLoudness"])?,
            distance_limit: 9.,
            event_s: n(&anim["clips"][sale::HOOK_CLIP]["source_events"][0]["time"])?,
        })
    }

    /// actual_mood is the live TimeOfDay.currentCompanyMood initialized by stock SetCompanyMood.
    /// The authored desk's inspector default alone is not authoritative.
    pub fn start(
        self: Arc<Self>,
        a: sale::Authority<'_>,
        actual_mood: &str,
        observed_quotas_met: i32,
    ) -> Result<DeskProducer> {
        if actual_mood != MOOD || observed_quotas_met > 0 {
            return Err(Error::UnsupportedMood);
        }
        let desk = self.bank.open_desk(a)?;
        Ok(DeskProducer {
            source: self,
            desk,
            visit: a.visit,
            cooldown: 0.,
            heard: 0.,
            stage: Stage::Closed,
            attack_age: 0.,
            idle_open: 0.,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Closed,
    Opening,
    Open,
    Hook,
    Paid,
}
enum Stage {
    Closed,
    Opening { elapsed: f32 },
    Open { elapsed: f32 },
    Hook { hook: sale::Hook, elapsed: f32 },
    Paid { elapsed: f32 },
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DeskCursor {
    pub phase: Phase,
    pub animator: &'static str,
    pub state_hash: u32,
    pub clip: &'static str,
    pub clip_s: f32,
    pub blend_duration_s: f32,
    /// Unblended current authored InteractCube local translation. No transform/collider is updated
    /// here. Until physical binding is added, no placement is accepted once :82 starts.
    pub source_counter_local_position: Vec3,
}

pub struct ProducedSale {
    pub receipt: sale::Receipt,
    pub event_s: f32,
    pub previous_clip_s: f32,
    pub sampled_clip_s: f32,
}
pub struct DeskProducer {
    source: Arc<ProducerSource>,
    desk: sale::Desk,
    visit: NonZeroU64,
    cooldown: f32,
    heard: f32,
    stage: Stage,
    attack_age: f32,
    idle_open: f32,
}
impl DeskProducer {
    fn check(&self, a: sale::Authority<'_>) -> Result<()> {
        if self.visit != a.visit
            || a.original_level_pptr != sale::DESTINATION
            || a.original_desk_receiver_pptr != sale::DESK_RECEIVER
            || !a.landed_and_active
            || !a.is_server
            || !a.local_client_is_host
            || a.connected_players != 1
        {
            return Err(Error::NoActiveLocalVisit);
        }
        Ok(())
    }
    pub fn cooldown(&self) -> f32 {
        self.cooldown
    }
    pub fn wake_noise_total(&self) -> f32 {
        self.heard
    }
    pub fn grab_timer(&self) -> f32 {
        self.desk.grab_timer()
    }
    pub fn authored_event_s(&self) -> f32 {
        self.source.event_s
    }
    pub fn cursor(&self) -> DeskCursor {
        let (phase, clip, idx, hash, t, blend) = match self.stage {
            Stage::Closed => (Phase::Closed, CLOSE, 0, 3_200_450_114, self.attack_age, 0.),
            Stage::Opening { elapsed } => (
                Phase::Opening,
                OPEN,
                1,
                8_864_718,
                elapsed,
                self.source.open_blend_s,
            ),
            Stage::Open { elapsed } => (
                Phase::Open,
                OPEN,
                1,
                8_864_718,
                elapsed,
                self.source.open_blend_s,
            ),
            Stage::Hook { elapsed, .. } => (
                Phase::Hook,
                sale::HOOK_CLIP,
                2,
                276_668_591,
                elapsed,
                self.source.hook_blend_s,
            ),
            Stage::Paid { elapsed } => (
                Phase::Paid,
                sale::HOOK_CLIP,
                2,
                276_668_591,
                elapsed,
                self.source.hook_blend_s,
            ),
        };
        let clip_s = t.min(self.source.clips[idx].end_s);
        DeskCursor {
            phase,
            animator: sale::DESK_ANIMATOR,
            state_hash: hash,
            clip,
            clip_s,
            blend_duration_s: blend,
            source_counter_local_position: self.source.clips[idx].local_counter(clip_s),
        }
    }
    pub fn place_committed(
        &mut self,
        a: sale::Authority<'_>,
        p: sale::PlacementCommit<'_>,
    ) -> Result<()> {
        self.check(a)?;
        if matches!(self.stage, Stage::Hook { .. } | Stage::Paid { .. }) {
            return Err(Error::UnexpectedGraphState);
        }
        self.desk.place_committed(a, p)?;
        // This scope lives only on SilentCalm, no AddObjectToDesk fast auto-open. A wake total >= 5
        // has already produced OpenShutDoor below (and reset this total), so don't synthesize a request.
        Ok(())
    }
    pub fn press_bell(
        &mut self,
        a: sale::Authority<'_>,
        world: &impl WorldQueries,
        press: BellPress,
    ) -> Result<BellEffect> {
        self.press_bell_for_native(a,world,press,false)
    }
    pub fn native_listener_distance(&self)->f32{
      self.source.counter_position.into_iter().zip(self.source.bell_position).map(|(x,y)|(x-y)*(x-y)).sum::<f32>().sqrt()
    }
    pub fn native_counter_count(&self)->usize{self.desk.waiting_count()}
    pub fn native_restart_idle(&mut self){self.idle_open=0.;}
    pub fn native_start_attack_clock(&mut self){self.attack_age=0.;self.idle_open=0.;}
    pub fn native_close_silent_calm(&mut self){if matches!(self.stage,Stage::Open{..}|Stage::Opening{..}){self.stage=Stage::Closed;self.heard=0.;self.idle_open=0.;}}
    pub fn native_advance_attack(&mut self,dt:f32){self.advance_unrelated_clocks(dt);}
    pub fn press_bell_for_native(&mut self,a:sale::Authority<'_>,world:&impl WorldQueries,press:BellPress,actual_rig_ready:bool)->Result<BellEffect>{
        self.check(a)?;
        if !world.scoped_to_company_visit(self.visit) {
            return Err(Error::WorldUnverified);
        }
        if !press.original_player_action_eligible || press.two_handed {
            return Err(Error::ActorNotEligible);
        }
        if self.cooldown >= 0. {
            return Err(Error::TriggerCoolingDown);
        }
        if !matches!(self.stage, Stage::Closed) && !(actual_rig_ready&&matches!(self.stage,Stage::Open{..}|Stage::Opening{..})) {
            // The real post-wake bell can lower patience and may initiate attack. Never silently no-op.
            return Err(Error::UnsupportedPostWakeBell);
        }
        if !press
            .eye
            .into_iter()
            .chain(press.forward)
            .all(f32::is_finite)
            || press.forward.into_iter().all(|v| v == 0.)
        {
            return Err(Error::WrongFirstHit);
        }
        let ray = PickRay {
            eye: press.eye,
            forward: press.forward,
            reach_m: MAX_REACH,
            mask: PICK_MASK,
        };
        let hit = world.first_stock_hover(ray)?.ok_or(Error::WrongFirstHit)?;
        if hit.collider_source_id != BELL_PICK
            || hit.layer != 9
            || hit.game_object_source_id != "level7:248"
            || hit.tag != "InteractTrigger"
            || !(0. ..=MAX_REACH).contains(&hit.distance_m)
        {
            return Err(Error::WrongFirstHit);
        }

        let noise = NoiseSphere {
            source_audio_id: BELL_AUDIO,
            position: self.source.bell_position,
            radius_m: if press.hangar_doors_closed { 9. } else { 18. },
            layer_mask: NOISE_MASK,
            loudness: self.source.loudness,
            noise_id: 400,
        };
        let overlap = world.desk_noise_listener_received(noise, LISTENER_BOX, LISTENER_OWNER)?;
        let distance = self
            .source
            .counter_position
            .into_iter()
            .zip(noise.position)
            .map(|(x, y)| (x - y) * (x - y))
            .sum::<f32>()
            .sqrt();
        let accepted = overlap && distance <= self.source.distance_limit && noise.loudness > 0.4;

        self.cooldown = self.source.cooldown;
        let mut opened_source_door = false;
        if accepted && matches!(self.stage,Stage::Closed) {
            // :3320.DetectNoise -> SetTimesHeardNoiseServerRpc in one verified local host session
            // (StartOfRound.connectedPlayersAmount + 1 == 1); delivery drives the actual Animator bool.
            self.heard += self.source.sensitivity * (noise.loudness + 0.3) / 1.;
            if self.heard >= WAKE_LEVEL {
                self.heard = 0.;
                opened_source_door = true;
                self.stage = Stage::Opening { elapsed: 0. };
            }
        }
        Ok(BellEffect {
            animator_trigger: ("level7:3154", "press"),
            source_sound: (BELL_AUDIO, "sharedassets7.assets:94"),
            noise,
            listener_received: accepted,
            opened_source_door,
            native_door_open_sfx: opened_source_door
                .then_some(("level7:3146", "sharedassets7.assets:104")),
        })
    }

    /// A single scaled local frame: managed Update -> owned authored controller cursor.
    /// The owning world supplies real visit/account/buying-rate; cannot inject a clip, time cursor
    /// or door flag. Keep this isolated until player input, dynamic world and authoritative clock exist.
    ///
    /// Frame-boundary transition model: a newly selected state enters at t=0 on the current accepted
    /// update; subsequent frames advance at the verified m_Speed. Unity's internal animator frame
    /// scheduling, blend weights, visible poses/audio and network latency are not promised equal.
    pub fn update(
        &mut self,
        a: sale::Authority<'_>,
        dt: f32,
        buying_rate_now: f32,
        accounts: &mut sale::Accounts,
    ) -> Result<Option<ProducedSale>> {
        self.check(a)?;
        if !dt.is_finite() || !(0. ..=0.25).contains(&dt) {
            return Err(Error::InvalidFrameDelta);
        }
        if let Stage::Hook { hook, elapsed } = self.stage {
            let sample = (elapsed + dt).min(self.source.clips[2].end_s);
            if elapsed < self.source.event_s && self.source.event_s <= sample {
                // Both the native graph's clip binding and its unique Animator event were validated
                // together; no caller can pass a cursor or force spurious pre-event payments.
                let event_s = self.source.event_s;
                let receipt = self.desk.pay(
                    a,
                    sale::AnimationEvent {
                        hook,
                        animator_pptr: sale::DESK_ANIMATOR,
                        clip_pptr: sale::HOOK_CLIP,
                        receiver_pptr: sale::DESK_RECEIVER,
                        original_method: sale::SELL_EVENT,
                        authored_time_s: event_s,
                        previous_clip_s: elapsed,
                        sampled_clip_s: sample,
                    },
                    buying_rate_now,
                    accounts,
                )?;
                self.stage = Stage::Paid { elapsed: sample };
                self.advance_unrelated_clocks(dt);
                return Ok(Some(ProducedSale {
                    receipt,
                    event_s,
                    previous_clip_s: elapsed,
                    sampled_clip_s: sample,
                }));
            }
            self.stage = Stage::Hook {
                hook,
                elapsed: sample,
            };
        } else if let Stage::Paid { elapsed } = self.stage {
            // Accept sample progression to the source endpoint, no judgement or second sweep.
            self.stage = Stage::Paid {
                elapsed: (elapsed + dt).min(self.source.clips[2].end_s),
            };
        } else {
            let open = matches!(self.stage, Stage::Opening { .. } | Stage::Open { .. });
            let has_props = self.desk.waiting_count() != 0;
            if open && !has_props && self.attack_age + dt > 25. {
                // SilentCalm source Update empty-counter patience path. Stop before changing
                // accounts or inventing a warning/attack/close result.
                let idle_next = self.idle_open + dt;
                if idle_next > 8. / 0.4 {
                    return Err(Error::UnsupportedIdleOrJudgement);
                }
                self.idle_open = idle_next;
            }
            let begin = self.desk.advance_wait(
                a,
                sale::ObservedDoor {
                    door_open: open,
                    attacking: false,
                    in_grabbing_animation: false,
                },
                dt,
            )?;
            if let Some(hook) = begin {
                if !matches!(self.stage, Stage::Open { .. }) {
                    return Err(Error::UnexpectedGraphState); // unreachable with stock timer / proof window
                }
                // :3320.TakeItemsOffCounterOnServer -> local TakeObjectsClientRpc
                // makes GrabbingItems true; :114 order index 0 from DoorOpen selects HookSwoop.
                self.stage = Stage::Hook { hook, elapsed: 0. };
            } else {
                match self.stage {
                    Stage::Opening { elapsed } => {
                        let after = elapsed + dt;
                        self.stage = if after >= self.source.open_blend_s {
                            Stage::Open {
                                elapsed: after.min(self.source.clips[1].end_s),
                            }
                        } else {
                            Stage::Opening { elapsed: after }
                        };
                    }
                    Stage::Open { elapsed } => {
                        self.stage = Stage::Open {
                            elapsed: (elapsed + dt).min(self.source.clips[1].end_s),
                        }
                    }
                    _ => {}
                }
            }
        }
        self.advance_unrelated_clocks(dt);
        Ok(None)
    }
    fn advance_unrelated_clocks(&mut self, dt: f32) {
        if self.cooldown >= 0. {
            self.cooldown -= dt;
        }
        self.attack_age += dt;
    }
    /// Existing local accounting mailbox remains separate from the event producer. A paid receipt
    /// is not proof of dispatch completion or actual registry despawn.
    pub fn acknowledge_local_desk_frame(
        &mut self,
        m: &mut DeskReceiptMailbox,
        a: sale::Authority<'_>,
        delivered: bool,
        accounts: sale::Accounts,
    ) -> crate::Result<()> {
        self.check(a).map_err(|e| format!("{e:?}"))?;
        if !matches!(self.stage, Stage::Paid { .. }) {
            return Err("no source :82 payment produced on this visit".into());
        }
        m.acknowledge_local_desk_frame(&mut self.desk, a, delivered, accounts)
    }
}
