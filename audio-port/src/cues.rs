//! Exact source selection + event scheduling for a bounded original landing/shop slice.
//! No audio device, networking, or modified game resources.
use crate::{Manifest, Result, Wave};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::io::Read;
use std::path::Path;

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Source {
    pub id: String,
    pub pitch: f32,
    pub source_volume: f32,
    pub object: String,
}
#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Alert {
    pub method: String,
    pub clip: String,
    pub source: Source,
    pub relative_to_closed_false_s: f32,
}
#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Actuator {
    pub method: String,
    pub receiver: String,
    pub animation_clip: String,
    pub animation_event_s: f64,
    pub animation_end_s: f64,
    pub clip: String,
    pub source: Source,
    pub randomize_pitch: bool,
    pub audible_noise: bool,
}
#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Node {
    pub play_synced_clip: i32,
    pub play_clip: Option<String>,
    pub name: String,
}
#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct CueManifest {
    pub schema: u32,
    pub ship_component: String,
    pub alert: Alert,
    pub actuator: Actuator,
    pub terminal: String,
    pub terminal_source: Source,
    pub synced: Vec<Option<String>>,
    pub nodes: BTreeMap<String, Node>,
    pub waves: BTreeMap<String, Wave>,
}
#[derive(Clone, Copy, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum CueKind {
    LandingAlert,
    DoorOpening,
    TerminalLocal,
    TerminalSynced,
}
#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct Cue {
    pub kind: CueKind,
    pub clip: String,
    pub source: String,
    pub available_locally: bool,
    /// The AudioSource pitch at event delivery, not sample-rate conversion.
    pub pitch: f32,
    pub source_volume: f32,
    pub one_shot_volume: f32,
    pub walkie_volume: Option<f32>,
    pub noise: Option<CueNoise>,
}
#[derive(Clone, Copy, Debug, Serialize, PartialEq)]
pub struct CueNoise {
    pub radius_m: f32,
    pub loudness: f32,
    pub noise_id: u16,
    pub in_closed_ship: bool,
}
pub struct CueBank {
    pub audio: Manifest,
    pub source: CueManifest,
}
fn pitch_ok(f: f32) -> Result<f32> {
    if f.is_finite() && (0.001..=4.0).contains(&f) {
        Ok(f)
    } else {
        Err("invalid observed source pitch".into())
    }
}
impl CueBank {
    pub fn load(private_dir: &Path) -> Result<Self> {
        let mut raw = Vec::new();
        std::fs::File::open(private_dir.join("cues-manifest.json"))
            .map_err(|e| e.to_string())?
            .take(2 * 1024 * 1024)
            .read_to_end(&mut raw)
            .map_err(|e| e.to_string())?;
        let source: CueManifest = serde_json::from_slice(&raw).map_err(|e| e.to_string())?;
        let mut audio = Manifest::from_file(&private_dir.join("audio-manifest.json"))?;
        if source.schema != 1
            || source.terminal != audio.terminal
            || source.ship_component != audio.start_of_round
            || source.actuator.animation_clip != "sharedassets3.assets:1272"
            || source.actuator.receiver != "level3:6998"
            || source.actuator.method != "PlayAudioAnimationEvent.PlayAudio2Oneshot"
            || source.alert.method
                != "StartOfRound.openingDoorsSequence.shipDoorAudioSource.PlayOneShot"
            || source.alert.relative_to_closed_false_s != -0.8
            || source.synced != audio.terminal_clips.synced_audios
            || !source.actuator.animation_event_s.is_finite()
            || !source.actuator.animation_end_s.is_finite()
            || !(0.0..=source.actuator.animation_end_s).contains(&source.actuator.animation_event_s)
            || source.nodes.is_empty()
        {
            return Err("unmatched original cue sources".into());
        }
        for s in [
            &source.alert.source,
            &source.actuator.source,
            &source.terminal_source,
        ] {
            pitch_ok(s.pitch)?;
            if !s.source_volume.is_finite() || !(0.0..=1.0).contains(&s.source_volume) {
                return Err("invalid original AudioSource level".into());
            }
        }
        for (id, new) in &source.waves {
            if let Some(old) = audio.waves.get(id) {
                if old.sha256 != new.sha256 || old.path != new.path {
                    return Err("conflicting private audio assets".into());
                }
            }
            audio.waves.insert(id.clone(), new.clone());
        }
        for id in [
            &source.alert.clip,
            &source.actuator.clip,
            source
                .synced
                .first()
                .and_then(Option::as_ref)
                .ok_or("missing original shop accepted clip")?,
            source
                .synced
                .get(1)
                .and_then(Option::as_ref)
                .ok_or("missing original shop rejected clip")?,
        ] {
            if !audio.waves.contains_key(id) {
                return Err("selected original cue not extracted".into());
            }
        }
        audio.verify()?;
        Ok(Self { audio, source })
    }
    fn cue(
        &self,
        kind: CueKind,
        clip: &str,
        src: &Source,
        pitch: f32,
        walkie_volume: Option<f32>,
        noise: Option<CueNoise>,
    ) -> Result<Cue> {
        Ok(Cue {
            kind,
            clip: clip.into(),
            source: src.id.clone(),
            available_locally: self.audio.waves.contains_key(clip),
            pitch: pitch_ok(pitch)?,
            source_volume: src.source_volume,
            one_shot_volume: 1.0,
            walkie_volume,
            noise,
        })
    }
}

#[derive(Default, Debug)]
pub struct LandingAudio {
    last_visit: Option<u64>,
    active: Option<Visit>,
}
#[derive(Debug)]
struct Visit {
    id: u64,
    alert_dispatched: bool,
    actuator_passed: bool,
    observed_clip: Option<f64>,
}
#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
pub struct DoorFrameAudio<'a> {
    pub visit: u64,
    pub clip: &'a str,
    pub clip_seconds: f64,
    /// The real AudioSource component Start and current frame times, from one scene clock.
    pub actor_started_s: f32,
    pub actor_now_s: f32,
    /// Live pitch value. Defaults to serialized AudioSource pitch if not overridden by mixer state.
    pub source_pitch: Option<f32>,
    pub random_pitch: Option<f32>,
}
impl LandingAudio {
    /// Request IDs are monotonic within this process. Duplicate and stale callbacks do not create a new audio visit.
    pub fn begin(&mut self, visit: u64) -> bool {
        if self.last_visit.is_some_and(|last| last >= visit) {
            return false;
        }
        self.last_visit = Some(visit);
        self.active = Some(Visit {
            id: visit,
            alert_dispatched: false,
            actuator_passed: false,
            observed_clip: None,
        });
        true
    }
    pub fn cancel(&mut self, visit: u64) -> bool {
        if self.active.as_ref().is_some_and(|x| x.id == visit) {
            self.active = None;
            true
        } else {
            false
        }
    }
    /// Call directly at the original after-.05 checkpoint, before the .8 wait. No parallel wall clock.
    pub fn original_pre_open(
        &mut self,
        assets: &CueBank,
        visit: u64,
        source_pitch: Option<f32>,
    ) -> Result<Option<Cue>> {
        let Some(v) = self.active.as_mut().filter(|x| x.id == visit) else {
            return Ok(None);
        };
        if v.alert_dispatched || v.observed_clip.is_some() {
            return Ok(None);
        }
        let a = &assets.source.alert;
        let c = assets.cue(
            CueKind::LandingAlert,
            &a.clip,
            &a.source,
            source_pitch.unwrap_or(a.source.pitch),
            None,
            None,
        )?;
        v.alert_dispatched = true;
        Ok(Some(c))
    }
    /// Consume the already applied, landed ShipDoorOpen collision/render frame. Read scene age
    /// at this cue's dispatch frame (not app uptime); the early cue is skipped once, never deferred.
    pub fn from_door_frame(
        &mut self,
        assets: &CueBank,
        f: DoorFrameAudio<'_>,
    ) -> Result<Option<Cue>> {
        let Some(v) = self.active.as_mut().filter(|x| x.id == f.visit) else {
            return Ok(None);
        };
        let a = &assets.source.actuator;
        if f.clip != a.animation_clip {
            return Ok(None);
        }
        if !(0.0..=a.animation_end_s).contains(&f.clip_seconds)
            || !f.actor_started_s.is_finite()
            || !f.actor_now_s.is_finite()
        {
            return Err("invalid source door frame or scene clock".into());
        }
        if v.observed_clip.is_some_and(|t| t >= f.clip_seconds) {
            return Ok(None);
        }
        if v.actuator_passed || f.clip_seconds < a.animation_event_s {
            v.observed_clip = Some(f.clip_seconds);
            return Ok(None);
        }
        if f.actor_now_s - f.actor_started_s < 2.0 {
            v.observed_clip = Some(f.clip_seconds);
            v.actuator_passed = true;
            return Ok(None);
        }
        let pitch = if a.randomize_pitch {
            let draw = f
                .random_pitch
                .ok_or("original door random pitch is required")?;
            if !(0.6..=1.4).contains(&draw) {
                return Err("original door random pitch out of range".into());
            }
            draw
        } else {
            f.source_pitch.unwrap_or(a.source.pitch)
        };
        let noise = a.audible_noise.then_some(CueNoise {
            radius_m: 10.0,
            loudness: 0.65,
            noise_id: 546,
            in_closed_ship: false,
        });
        let cue = assets.cue(
            CueKind::DoorOpening,
            &a.clip,
            &a.source,
            pitch,
            Some(1.0),
            noise,
        )?;
        v.observed_clip = Some(f.clip_seconds);
        v.actuator_passed = true;
        Ok(Some(cue))
    }
}

#[derive(Clone, Debug, Serialize, PartialEq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum NodeAudio {
    Silent,
    Duplicate,
    Immediate { cue: Cue },
    WaitForDelivery { transition: u64, index: i32 },
}
/// Local request ledger; these are not RPC packets. A transaction ID belongs to an
/// actual loaded node, not a keypress or typed "confirm". IDs increase per process.
#[derive(Default, Debug)]
pub struct ShopAudio {
    highest: Option<u64>,
    pending: BTreeMap<u64, i32>,
}
impl ShopAudio {
    pub fn node_loaded(
        &mut self,
        assets: &CueBank,
        transition: u64,
        node: &str,
        current_pitch: Option<f32>,
    ) -> Result<NodeAudio> {
        if self.highest.is_some_and(|n| n >= transition) {
            return Ok(NodeAudio::Duplicate);
        }
        let n = assets
            .source
            .nodes
            .get(node)
            .ok_or("unknown loaded source TerminalNode")?;
        let src = &assets.source.terminal_source;
        let act = if n.play_synced_clip != -1 {
            if usize::try_from(n.play_synced_clip)
                .ok()
                .and_then(|i| assets.source.synced.get(i))
                .is_none()
            {
                return Err("invalid original terminal synced clip index".into());
            }
            if self.pending.len() >= 32 {
                return Err("original terminal has too many pending audio intents".into());
            }
            self.pending.insert(transition, n.play_synced_clip);
            NodeAudio::WaitForDelivery {
                transition,
                index: n.play_synced_clip,
            }
        } else if let Some(clip) = &n.play_clip {
            NodeAudio::Immediate {
                cue: assets.cue(
                    CueKind::TerminalLocal,
                    clip,
                    src,
                    current_pitch.unwrap_or(src.pitch),
                    None,
                    None,
                )?,
            }
        } else {
            NodeAudio::Silent
        };
        self.highest = Some(transition);
        Ok(act)
    }
    pub fn cancel_delivery(&mut self, transition: u64) -> bool {
        self.pending.remove(&transition).is_some()
    }
    /// A standalone host can call this on its explicit local delivery; no packet or Steam use.
    /// An original-equivalent delivery without a local player consumes the intent silently.
    pub fn deliver(
        &mut self,
        assets: &CueBank,
        transition: u64,
        index: i32,
        has_local_player: bool,
        current_pitch: Option<f32>,
    ) -> Result<Option<Cue>> {
        let Some(&exp) = self.pending.get(&transition) else {
            return Ok(None);
        };
        if exp != index {
            return Err("delivered wrong original terminal audio index".into());
        }
        let source = &assets.source.terminal_source;
        let clip = assets.source.synced[index as usize].as_ref();
        let shot = match (has_local_player, clip) {
            (true, Some(clip)) => Some(assets.cue(
                CueKind::TerminalSynced,
                clip,
                source,
                current_pitch.unwrap_or(source.pitch),
                None,
                None,
            )?),
            _ => None,
        };
        self.pending.remove(&transition);
        Ok(shot)
    }
}
