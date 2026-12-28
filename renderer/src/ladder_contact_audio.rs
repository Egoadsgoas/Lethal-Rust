//! Audio from the player's actual ClimbLadder actuator, not vertical velocity or recurring timers.
use super::{Bank, Pcm, R, local_metadata, read_limited};
use lre_original_audio::mixer::QueueResult;
use lre_original_player_animator::playback::{LayerSample, Pose};
use serde_json::{Value, json};
use std::path::Path;
const W: [(&str, &str); 7] = [
    (
        "sharedassets1.assets:2261",
        "1c4c6b67d4a955539c18d820d662806339a9e4fb686625ed8f4aeca3d699108f",
    ),
    (
        "sharedassets1.assets:2269",
        "8941a93e0c47a5b4dbd73da5b90294d8cffc6384447bf6982d8604edf23de840",
    ),
    (
        "sharedassets1.assets:2406",
        "d31c9b7c775e28e5ff5ac9d0a6608bbaa768d376499cf1bfb4f2f55fc9167cdb",
    ),
    (
        "sharedassets1.assets:1784",
        "0156af20ca473d10ea752a1a2246cd2a699e6ad4687889db5c80fe9a7fc3c54a",
    ),
    (
        "sharedassets1.assets:2319",
        "737061974ababe1156cae89e1a5169db900d6e00d0d7061007967fc36b380466",
    ),
    (
        "sharedassets1.assets:2165",
        "5682d03bd9fe8844cc6957cc0b8b0cdc7499d8cfa1d85fc303f2db7d5e86ea81",
    ),
    (
        "sharedassets3.assets:1794",
        "4830d6c00b0f896e57e0bb9a363177f59c8027894fc3a6b5686388c927ce9575",
    ),
];
pub const CUT: &str = W[6].0;
// Native :1305 one-second source clip: grip at frames 7,36; rung at 26,57.
const EVENTS: [(f64, usize); 4] = [
    (0.11666666716337204, 0),
    (0.4333333373069763, 1),
    (0.6000000238418579, 0),
    (0.949999988079071, 1),
];
#[derive(Default)]
struct Clock(Option<f64>);
impl Clock {
    fn update(&mut self, phase: Option<f64>) -> [u8; 2] {
        let mut n = [0; 2];
        let last = self.0;
        self.0 = phase.filter(|p| p.is_finite());
        let (Some(a), Some(b)) = (last, self.0) else {
            return n;
        };
        if (a - b).abs() > 1.01 {
            return n;
        }
        for (m, group) in EVENTS {
            let count = if b >= a {
                (b - m).floor() - (a - m).floor()
            } else {
                (a - m).ceil() - (b - m).ceil()
            };
            n[group] += count as u8;
        }
        n
    }
}
pub struct Fx {
    clock: Clock,
    rng: u64,
    y: Option<f32>,
    nz: [u64; 2],
    counts: [u64; 6],
    drops: u64,
}
pub fn load(dir: &Path, pcm: &mut Vec<(String, Pcm)>) -> R<Option<Fx>> {
    let dir = dir.join("ladder-fx");
    if !dir.try_exists().map_err(|e| e.to_string())? {
        return Ok(None);
    }
    for p in [&dir, &dir.join("wav")] {
        if !local_metadata(p)?.is_dir() {
            return Err("ladder audio is not a private directory".into());
        }
    }
    let mut staged = vec![];
    for (id, sha) in W {
        if pcm.iter().any(|(s, _)| s == id) {
            return Err("duplicate private source clip".into());
        }
        let raw = read_limited(
            &dir.join("wav")
                .join(format!("{}.wav", id.replace(':', "_"))),
            80000,
        )?;
        let w = Pcm::decode_pinned_source_pcm16(&raw, sha)?;
        if w.channels != 2 || w.rate != 48000 {
            return Err("unexpected private audio format".into());
        }
        staged.push((id.into(), w))
    }
    pcm.extend(staged);
    Ok(Some(Fx {
        clock: Clock::default(),
        rng: 0x660009ac,
        y: None,
        nz: [0; 2],
        counts: [0; 6],
        drops: 0,
    }))
}
impl Fx {
    pub fn observe(
        &mut self,
        b: &mut Bank,
        layers: &[LayerSample],
        climbing: bool,
        gain: f32,
        y: f32,
        trace: bool,
        spatial: impl FnOnce() -> R<([f32; 3], [f32; 3], f32)>,
    ) -> R<(u64, u64)> {
        let phase = climbing
            .then(|| {
                layers
                    .iter()
                    .find(|l| l.source_layer_name == "SpecialAnimations" && l.weight > 0.)
            })
            .flatten()
            .and_then(|l| {
                let s = match &l.pose {
                    Pose::State(s) => s,
                    Pose::Fade { to, .. } => to,
                };
                let clip = s
                    .clips
                    .iter()
                    .find(|c| c.source_id == "sharedassets3.assets:1305" && c.tree_weight > 0.)?;
                Some(s.normalized_time * clip.loop_duration_s?)
            });
        let events = self.clock.update(phase);
        let prev = self.y;
        self.y = phase.map(|_| y);
        if !prev.is_some_and(|p| (p - y).abs() > 1e-6) {
            return Ok((0, 0));
        }
        if events == [0, 0] {
            return Ok((0, 0));
        }
        let (offset, right, blocked) = spatial()?;
        let (mut ok, mut drop) = (0, 0);
        for (group, n) in events.into_iter().enumerate() {
            for _ in 0..n {
                self.rng ^= self.rng << 13;
                self.rng ^= self.rng >> 7;
                self.rng ^= self.rng << 17;
                let i = group * 3 + ((self.rng >> 32) * 3 >> 32) as usize;
                let c = b
                    .clips
                    .prepare(W[i].0, 1., gain)?
                    .spatial(offset, right, 5.38634, blocked, 0.)?
                    .trace_voice(trace.then_some(12 + group))?;
                match b.mixer.push(c, None)? {
                    QueueResult::Queued { .. } => {
                        ok += 1;
                        self.counts[i] += 1
                    }
                    QueueResult::DroppedCapacity => {
                        drop += 1;
                        self.drops += 1
                    }
                }
            }
        }
        Ok((ok, drop))
    }
    pub fn samples(&mut self, ns: [u32; 2]) {
        for (i, n) in ns.into_iter().enumerate() {
            self.nz[i] += u64::from(n)
        }
    }
    pub fn report(&self) -> Value {
        json!({"receiver":"level3:7656","emitter":"level3:4474","clip":"sharedassets3.assets:1305","grips":self.counts[..3].iter().sum::<u64>(),"rungs":self.counts[3..].iter().sum::<u64>(),"nonzero_samples":self.nz,"selected_sources":self.counts,"dropped":self.drops})
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn movement_pause_reverse_wrap_cancel() {
        let mut c = Clock::default();
        assert_eq!(c.update(Some(0.)), [0, 0]);
        assert_eq!(c.update(Some(0.5)), [1, 1]);
        assert_eq!(c.update(Some(0.5)), [0, 0]);
        assert_eq!(c.update(Some(0.2)), [0, 1]);
        assert_eq!(c.update(Some(1.2)), [2, 2]);
        assert_eq!(c.update(None), [0, 0]);
        assert_eq!(c.update(Some(8.9)), [0, 0]);
        assert_eq!(c.update(Some(7.9)), [2, 2]);
    }
    #[test]
    fn endpoint_not_played_twice_on_direction_change() {
        let mut c = Clock::default();
        c.update(Some(0.));
        assert_eq!(c.update(Some(EVENTS[0].0)), [1, 0]);
        assert_eq!(c.update(Some(EVENTS[0].0)), [0, 0]);
        assert_eq!(c.update(Some(0.)), [0, 0]);
    }
}
