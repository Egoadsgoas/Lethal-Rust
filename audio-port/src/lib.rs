//! Original audio intent selection only; opening a sound device is the caller's choice.
pub mod cues;
pub mod pcm;
pub mod event_stream;
pub mod mixer;
pub mod source_events;
pub mod voice;
#[cfg(windows)]
pub mod local_voice_codec;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::io::Read;
use std::path::{Component, Path, PathBuf};
pub type Result<T> = std::result::Result<T, String>;
#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Manifest {
    pub schema: u32,
    pub start_of_round: String,
    pub surface_source: String,
    pub terminal: String,
    pub surfaces: Vec<Surface>,
    pub terminal_clips: TerminalClips,
    pub waves: BTreeMap<String, Wave>,
    #[serde(default)]
    pub ship_collider_tags: BTreeMap<String, ColliderTag>,
}
#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct ColliderTag {
    pub game_object: String,
    pub tag: Option<String>,
    pub raw: Option<u32>,
    pub name: String,
}
#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Surface {
    pub index: usize,
    pub tag: String,
    pub clips: Vec<String>,
    pub hit: Option<String>,
    pub jump_land: Vec<String>,
}
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TerminalClips {
    pub enter_terminal_s_f_x: String,
    pub leave_terminal_s_f_x: String,
    pub code_broadcast_s_f_x: String,
    pub keyboard_clips: Vec<String>,
    pub synced_audios: Vec<Option<String>>,
}
#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Wave {
    pub path: String,
    pub sample_frames: usize,
    pub sample_rate: u32,
    pub channels: u16,
    pub bits: u16,
    pub bytes: u64,
    pub sha256: String,
}
impl Manifest {
    pub fn from_file(path: &Path) -> Result<Self> {
        let mut raw = Vec::new();
        std::fs::File::open(path)
            .map_err(|e| e.to_string())?
            .take(2 * 1024 * 1024)
            .read_to_end(&mut raw)
            .map_err(|e| e.to_string())?;
        let x: Self = serde_json::from_slice(&raw).map_err(|e| e.to_string())?;
        x.verify()?;
        Ok(x)
    }
    pub fn verify(&self) -> Result<()> {
        if self.schema != 1 || self.surfaces.len() < 13 {
            return Err("missing original surface table".into());
        }
        for (i, s) in self.surfaces.iter().enumerate() {
            if s.index != i
                || s.tag.is_empty()
                || s.clips.is_empty()
                || s.clips.iter().any(|id| !self.waves.contains_key(id))
            {
                return Err(format!("invalid original surface {i}"));
            }
        }
        if self.terminal_clips.keyboard_clips.is_empty() {
            return Err("missing original keyboard clips".into());
        }
        for id in self.terminal_clips.keyboard_clips.iter().chain([
            &self.terminal_clips.enter_terminal_s_f_x,
            &self.terminal_clips.leave_terminal_s_f_x,
            &self.terminal_clips.code_broadcast_s_f_x,
        ]) {
            if !self.waves.contains_key(id) {
                return Err("unavailable terminal sample".into());
            }
        }
        for w in self.waves.values() {
            if !(w.path.is_ascii()
                && w.path.ends_with(".wav")
                && Path::new(&w.path).components().count() == 1
                && matches!(
                    Path::new(&w.path).components().next(),
                    Some(Component::Normal(_))
                )
                && w.bytes <= 4 * 1024 * 1024
                && w.bytes >= 44
                && w.bits == 16
                && matches!(w.channels, 1 | 2)
                && w.sample_frames > 0
                && w.sample_rate >= 8000)
            {
                return Err("invalid wave metadata".into());
            }
        }
        Ok(())
    }
    pub fn local_wave_path(&self, manifest_dir: &Path, id: &str) -> Result<PathBuf> {
        let (base, target) = self
            .waves
            .get(id)
            .map(|w| {
                let base = manifest_dir.join("wav");
                let target = base.join(&w.path);
                (base, target)
            })
            .ok_or("no exported sample for original asset")?;
        let base = base.canonicalize().map_err(|e| e.to_string())?;
        let p = target.canonicalize().map_err(|e| e.to_string())?;
        if p.parent() != Some(base.as_path()) {
            return Err("audio sample escaped its private owner-local directory".into());
        }
        Ok(p)
    }
    pub fn collider_tag(&self, original_id: &str) -> Option<&str> {
        self.ship_collider_tags.get(original_id)?.tag.as_deref()
    }
}
#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq)]
pub struct FootState {
    pub surface: usize,
    pub previous_clip: usize,
    pub standing_on_terrain: bool,
    pub scrap_jiggle_delay: f32,
}
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(default)]
pub struct Ground {
    /// Original raycast result with caller applying walkable mask and ignoring triggers.
    pub hit: bool,
    pub tag: Option<String>,
    pub terrain: bool,
    pub in_ship_phase: bool,
    pub check_terrain_only: bool,
    pub level_id: i32,
    pub weights: Vec<f32>,
}
#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Gate {
    Local,
    RemoteEvent,
    JustSound,
}
#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct FootInput {
    pub gate: Gate,
    pub owner: bool,
    pub testing: bool,
    pub controlled: bool,
    pub climbing: bool,
    pub special_animation: bool,
    pub sprint_flag: bool,
    pub animator_sprinting: bool,
    pub owner_slip: f32,
    pub remote_slip: f32,
    pub holding: bool,
    pub in_ship_room: bool,
    pub doors_closed: bool,
    pub ground: Ground,
    pub position: [f32; 3],
    /// The engine provides exactly these two original-range draws; no claim about Unity RNG sequence.
    pub clip_draw: usize,
    pub pitch_draw: f32,
}
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
pub struct Noise {
    pub position: [f32; 3],
    pub range: f32,
    pub loudness: f32,
    pub inside_closed_ship: bool,
    pub id: i32,
}
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
pub struct OneShot {
    pub clip: String,
    pub index: usize,
    pub pitch: f32,
    pub volume: f32,
    pub walkie_volume: Option<f32>,
    pub noise: Option<Noise>,
}
pub fn material(db: &Manifest, st: &mut FootState, g: &Ground) -> Result<()> {
    if !g.hit {
        return Ok(());
    }
    if g.terrain && !g.in_ship_phase {
        st.standing_on_terrain = true;
        if g.check_terrain_only {
            return Ok(());
        }
        if g.weights.is_empty() {
            return Err("no original terrain cell weights supplied".into());
        }
        let (mut i, mut max) = (0, 0.0);
        for (j, &w) in g.weights.iter().enumerate() {
            if max < w {
                max = w;
                i = j;
            }
        }
        st.surface = if i == if g.level_id == 2 { 2 } else { 1 } {
            5
        } else {
            4
        };
        return Ok(());
    }
    st.standing_on_terrain = false;
    let cur = db
        .surfaces
        .get(st.surface)
        .ok_or("current surface out of range")?;
    let tag = g.tag.as_deref().ok_or("collider tag not resolved")?;
    if st.surface != 12 && cur.tag == tag {
        return Ok(());
    }
    if let Some(i) = db.surfaces.iter().position(|s| s.tag == tag) {
        st.surface = i;
    }
    Ok(())
}
pub fn footstep(db: &Manifest, st: &mut FootState, in_: &FootInput) -> Result<Option<OneShot>> {
    let gate_id = match in_.gate {
        Gate::Local => {
            if in_.climbing
                || in_.special_animation
                || !(in_.testing || (in_.owner && in_.controlled))
            {
                return Ok(None);
            }
            Some(6)
        }
        Gate::RemoteEvent => {
            if in_.climbing || in_.special_animation || in_.owner || !in_.controlled {
                return Ok(None);
            }
            Some(7)
        }
        Gate::JustSound => None,
    };
    let noise = gate_id.map(|id| Noise {
        position: in_.position,
        range: if in_.sprint_flag { 22.0 } else { 17.0 },
        loudness: if in_.sprint_flag { 0.6 } else { 0.4 },
        inside_closed_ship: in_.in_ship_room && in_.doors_closed,
        id,
    });
    if (in_.owner && in_.owner_slip > 0.5) || (!in_.owner && in_.remote_slip > 0.0) {
        st.surface = 12;
    } else {
        if in_.ground.check_terrain_only {
            let mut observed = in_.ground.clone();
            observed.check_terrain_only = false;
            material(db, st, &observed)?;
        } else {
            material(db, st, &in_.ground)?;
        }
    }
    let s = db.surfaces.get(st.surface).ok_or("surface out of range")?;
    if in_.clip_draw >= s.clips.len() || !(0.93..=1.07).contains(&in_.pitch_draw) {
        return Err("draw outside original footstep ranges".into());
    }
    let index = if in_.clip_draw == st.previous_clip {
        (in_.clip_draw + 1) % s.clips.len()
    } else {
        in_.clip_draw
    };
    let sprint = if in_.owner {
        in_.sprint_flag
    } else {
        in_.animator_sprinting
    };
    if in_.holding {
        st.scrap_jiggle_delay = 0.25
    }
    let volume = if sprint { 0.9 } else { 0.6 };
    st.previous_clip = index;
    Ok(Some(OneShot {
        clip: s.clips[index].clone(),
        index,
        pitch: in_.pitch_draw,
        volume,
        walkie_volume: Some(volume),
        noise,
    }))
}
#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum TerminalEvent {
    Enter,
    Leave,
    Broadcast,
}
pub fn terminal_clip(db: &Manifest, event: TerminalEvent, pitch: f32) -> OneShot {
    let clip = match event {
        TerminalEvent::Enter => &db.terminal_clips.enter_terminal_s_f_x,
        TerminalEvent::Leave => &db.terminal_clips.leave_terminal_s_f_x,
        TerminalEvent::Broadcast => &db.terminal_clips.code_broadcast_s_f_x,
    };
    OneShot {
        clip: clip.clone(),
        index: 0,
        pitch,
        volume: 1.,
        walkie_volume: None,
        noise: None,
    }
}
#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct KeyInput {
    pub terminal_in_use: bool,
    pub dependencies_ready: bool,
    pub key_down: bool,
    pub delta: f32,
    pub index: usize,
    pub pitch: f32,
    pub volume: f32,
    pub spatial_blend: f32,
    pub position: [f32; 3],
}
/// Narrow keyboard-audio portion of Update, then original PlayRandomClip defaults.
pub fn keyboard(db: &Manifest, seconds: &mut f32, c: &KeyInput) -> Result<Option<OneShot>> {
    if !c.dependencies_ready || !c.terminal_in_use {
        return Ok(None);
    }
    let mut shot = None;
    if c.key_down && *seconds > 0.07 {
        let clip = db
            .terminal_clips
            .keyboard_clips
            .get(c.index)
            .ok_or("keyboard draw outside original array length")?;
        if !(0.94..=1.06).contains(&c.pitch) || !((1.0f32 - 0.18)..=1.).contains(&c.volume) {
            return Err("draw outside original PlayRandomClip ranges".into());
        }
        *seconds = 0.;
        shot = Some(OneShot {
            clip: clip.clone(),
            index: c.index,
            pitch: c.pitch,
            volume: c.volume,
            walkie_volume: Some(0.85),
            noise: if c.spatial_blend > 0.0 {
                Some(Noise {
                    position: c.position,
                    range: 4.,
                    loudness: 0.5,
                    inside_closed_ship: true,
                    id: 0,
                })
            } else {
                None
            },
        });
    }
    *seconds += c.delta;
    Ok(shot)
}
