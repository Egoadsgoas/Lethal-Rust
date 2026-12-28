//! Optional local data. Only explicitly named files in a flat user-owned folder are read.
use super::media_device::HZ;
use lre_original_audio::{
    event_stream::Sender,
    mixer::{Channels, Mixer, OutputSpec, PreparedClips, QueueResult},
    pcm::Pcm,
};
use lre_original_player_animator::markers::{Marker, Timeline};
use serde::Deserialize;
use std::{collections::BTreeMap, fs, io::Read, path::Path, sync::Arc};

#[path="contact_audio.rs"] pub mod contact;
type R<T> = Result<T, String>;
fn one() -> f32 {
    1.
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Profile {
    schema: u32,
    #[serde(default)]
    output: bool,
    #[serde(default)]
    master: f32,
    #[serde(default)]
    categories: BTreeMap<String, f32>,
    #[serde(default)]
    sounds: BTreeMap<String, Sound>,
    #[serde(default)]
    tracks: BTreeMap<String, Vec<Marker>>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Sound {
    file: String,
    category: String,
    #[serde(default = "one")]
    pitch: f32,
    #[serde(default = "one")]
    gain: f32,
    #[serde(default)]
    priority: u8,
    #[serde(default = "one")]
    near: f32,
    #[serde(default)]
    blocked: f32,
    #[serde(default)]
    room: f32,
}
pub struct Bank {
    sounds: BTreeMap<String, Sound>,
    pub clips: Arc<PreparedClips>,
    pub mixer: Mixer,
}
impl Bank {
    pub fn play(
        &mut self,
        event: &str,
        position: Option<[f32; 3]>,
        listener: [f32; 3],
        right: [f32; 3],
    ) -> R<Option<QueueResult>> {
        let Some(s) = self.sounds.get(event) else {
            return Ok(None);
        };
        let cmd = self
            .clips
            .prepare(&s.file, s.pitch, s.gain)?
            .priority(s.priority);
        let cmd = match position {
            Some(p) => cmd.spatial(
                std::array::from_fn(|i| p[i] - listener[i]),
                right,
                s.near,
                s.blocked,
                s.room,
            )?,
            None => cmd.room(s.room)?,
        };
        self.mixer.push(cmd, None).map(Some)
    }
}
pub struct Pack {
    pub contact: Option<contact::Contact>,
    pub bank: Option<Bank>,
    pub timeline: Timeline,
    pub enable_device: bool,
    pub source_master:f32,
}

pub(super) fn local_metadata(path: &Path) -> R<fs::Metadata> {
    let m = path
        .symlink_metadata()
        .map_err(|e| format!("{}: {e}", path.display()))?;
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if m.file_attributes() & 0x400 != 0 {
            return Err("media reparse point".into());
        }
    }
    if m.is_symlink() {
        return Err("media symlink".into());
    }
    Ok(m)
}
pub(super) fn read_limited(path: &Path, limit: u64) -> R<Vec<u8>> {
    let m = local_metadata(path)?;
    if !m.is_file() || m.len() > limit {
        return Err("invalid or oversized media file".into());
    }
    let mut bytes = vec![];
    fs::File::open(path)
        .map_err(|e| e.to_string())?
        .take(limit + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    if bytes.len() as u64 != m.len() {
        return Err("media file changed during read".into());
    }
    Ok(bytes)
}
pub(super) fn valid_file(name: &str) -> bool {
    let Some(stem) = name.strip_suffix(".wav") else {
        return false;
    };
    if stem.is_empty()
        || stem.len() > 100
        || !stem
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || c == b'_' || c == b'-')
    {
        return false;
    }
    let id = stem.to_ascii_uppercase();
    !matches!(id.as_str(), "CON" | "PRN" | "NUL" | "AUX")
        && !(id.len() == 4
            && (id.starts_with("COM") || id.starts_with("LPT"))
            && id.as_bytes()[3].is_ascii_digit())
}
pub fn load(root: &Path, hidden: bool) -> R<Option<Pack>> {
    let dir = root.join("user-media");
    if !dir.try_exists().map_err(|e| e.to_string())? {
        return Ok(None);
    }
    if !local_metadata(&dir)?.is_dir() {
        return Err("expected user-media directory".into());
    }
    let cfg = read_limited(&dir.join("events.json"), 1024 * 1024)?;
    let p: Profile = serde_json::from_slice(&cfg).map_err(|e| e.to_string())?;
    let original=contact::load(root,&p)?;
    // The existing QA scripts request a device-free run. Never let an
    // environment setting enable playback against the user's preference.
    let muted = hidden || std::env::var_os("LRE_MEDIA_DEVICE").as_deref()==Some(std::ffi::OsStr::new("0"));
    prepare_sources(p, muted, |name, limit| {
        read_limited(&dir.join(name), limit)
    }, original)
    .map(Some)
}
#[cfg(test)]
fn prepare(p: Profile, hidden: bool, read: impl FnMut(&str, u64) -> R<Vec<u8>>) -> R<Pack> { prepare_sources(p, hidden, read,None) }
fn prepare_sources(mut p: Profile, hidden: bool, mut read: impl FnMut(&str, u64) -> R<Vec<u8>>, source:Option<contact::Bundle>) -> R<Pack> {
    let unit = |v: f32| (0.0..=1.0).contains(&v);
    if p.schema != 1
        || !unit(p.master)
        || p.sounds.len() > 4096
        || p.categories.iter().any(|(k, &v)| k.is_empty() || !unit(v))
    {
        return Err("invalid profile version, size or gain".into());
    }
    let mut validator = Sender::new(1, 1)?;
    for marker in p.tracks.values().flatten() {
        validator.emit(0, &marker.event, None)?;
    }
    let timeline = Timeline::new(p.tracks)?;
    let enable_device = !hidden && p.output && p.master > 0.;
    if p.sounds.is_empty() && source.is_none() {
        return Ok(Pack {
            bank: None,
            contact:None,
            timeline,
            enable_device,
            source_master:p.master,
        });
    }
    let mut files = BTreeMap::new();
    let mut budget = 64 * 1024 * 1024u64;
    for (event, sound) in &mut p.sounds {
        validator.emit(0, event, None)?;
        if !valid_file(&sound.file)
            || !unit(sound.gain)
            || !unit(sound.blocked)
            || !unit(sound.room)
            || !sound.near.is_finite()
            || sound.near <= 0.
            || !(0.001..=4.0).contains(&sound.pitch)
        {
            return Err(format!("invalid sound at {event}"));
        }
        sound.gain *= p
            .categories
            .get(&sound.category)
            .ok_or_else(|| format!("unknown category at {event}"))?;
        if !files.contains_key(&sound.file) {
            if files.len() == 512 {
                return Err("audio bank capacity".into());
            }
            let bytes = read(&sound.file, budget)?;
            budget = budget
                .checked_sub(bytes.len() as u64)
                .ok_or("audio budget exceeded")?;
            files.insert(
                sound.file.clone(),
                Pcm::decode(&bytes).map_err(|e| format!("{}: {e}", sound.file))?,
            );
        }
    }
    let contact=source.map(|(contact,pcm)|{files.extend(pcm);contact});
    let clips = PreparedClips::from_pcm(files.into_iter().collect())?;
    let mut mixer = Mixer::new(
        clips.clone(),
        OutputSpec {
            rate: HZ,
            channels: Channels::Stereo,
            voice_limit: 32,
        },
    )?;
    mixer.set_master(p.master)?;
    Ok(Pack {
        contact,
        bank: Some(Bank {
            sounds: p.sounds,
            clips,
            mixer,
        }),
        timeline,
        enable_device,
        source_master:p.master,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejects_path_aliases_and_devices() {
        for name in [
            "..\\x.wav",
            "../x.wav",
            "/x.wav",
            "C:x.wav",
            "CON.wav",
            "lpt4.wav",
            "NUL.wav",
            "x.WAV",
            ".wav",
            "q.wav:stream",
            "x.a.wav",
        ] {
            assert!(!valid_file(name), "{name}");
        }
        assert!(valid_file("bell-2_new.wav"));
    }
    #[test]
    fn config_errors_cannot_open_an_audio_device_or_read_unlisted_files() {
        for profile in [
            r#"{"schema":1,"master":1.1}"#,
            r#"{"schema":1,"tracks":{"a":[{"seconds":1,"event":"bad/name"}]}}"#,
            r#"{"schema":1,"sounds":{"a":{"category":"unknown","file":"a.wav"}}}"#,
            r#"{"schema":1,"categories":{"a":1},"sounds":{"a":{"category":"a","file":"../x.wav"}}}"#,
        ] {
            assert!(
                prepare(
                    serde_json::from_str(profile).unwrap(),
                    false,
                    |_, _| panic!()
                )
                .is_err()
            );
        }
    }
    #[test]
    fn smoke_forces_memory_sink_and_reuses_one_file_for_two_cues() {
        let mut reads = 0;
        let profile = r#"{"schema":1,"output":true,"master":1,"categories":{"fx":0.5},
            "sounds":{"a":{"file":"a.wav","category":"fx"},"b":{"file":"a.wav","category":"fx"}}}"#;
        let pack=prepare(serde_json::from_str(profile).unwrap(),true,|_,_| {
            reads+=1;
            Ok(b"RIFF\x26\0\0\0WAVEfmt \x10\0\0\0\x01\0\x01\0\x80\xbb\0\0\0\x77\x01\0\x02\0\x10\0data\x02\0\0\0\0\x20".to_vec())
        }).unwrap();
        assert_eq!(reads, 1);
        assert!(!pack.enable_device);
        let mut bank = pack.bank.unwrap();
        assert_eq!(bank.sounds["a"].gain, 0.5);
        assert!(
            bank.play("missing", None, [0.; 3], [1., 0., 0.])
                .unwrap()
                .is_none()
        );
        assert_eq!(bank.mixer.active_voices(), 0);
    }
}
