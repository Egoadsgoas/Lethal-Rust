//! Fixed-capacity receive bus. Stable participant IDs keep filter history
//! independent of arrival order. Only already-decoded samples enter this API.
use super::{MixParams, Route, Speaker, FRAME, RATE};
use crate::mixer::Room;

pub const MAX_SPEAKERS: usize = 16;
#[derive(Clone, Copy)]
pub struct DecodedVoice<'a> {
    pub id: u64,
    pub samples: &'a [f32; FRAME],
    pub params: MixParams,
}
#[derive(Default, Debug)]
pub struct VoiceStats {
    pub audible: usize,
    pub peak: f32,
    pub gain: f32,
}
#[derive(Default)]
struct Channel {
    id: Option<u64>,
    filter: Speaker,
    world: bool,
}
pub struct VoiceMixer {
    channels: [Channel; MAX_SPEAKERS],
    room: Room,
    wet: bool,
    gain: f32,
}
impl Default for VoiceMixer {
    fn default() -> Self {
        Self {
            channels: std::array::from_fn(|_| Channel::default()),
            room: Room::new(RATE),
            wet: false,
            gain: 1.,
        }
    }
}
impl VoiceMixer {
    pub fn reset(&mut self) {
        self.channels.fill_with(Channel::default);
        self.room.clear();
        self.wet = false;
        self.gain = 1.;
    }
    pub fn mix(
        &mut self,
        frames: &[DecodedVoice<'_>],
        indoor: bool,
        out: &mut [[f32; 2]; FRAME],
    ) -> Result<VoiceStats, &'static str> {
        out.fill([0.; 2]);
        if frames.len() > MAX_SPEAKERS
            || frames
                .iter()
                .enumerate()
                .any(|(i, f)| frames[..i].iter().any(|g| g.id == f.id))
        {
            self.reset();
            return Err("duplicate speaker or receive capacity exceeded");
        }
        let mut clear_room = !indoor && self.wet;
        for c in &mut self.channels {
            if let Some(id) = c.id {
                if !frames.iter().any(|f| {
                    f.id == id
                        && f.params.route != Route::Silent
                        && f.params.volume > 0.
                        && (f.params.route == Route::World) == c.world
                }) {
                    *c = Channel::default();
                    clear_room = true;
                }
            }
        }
        let wet = indoor
            && frames
                .iter()
                .any(|f| f.params.route == Route::World && f.params.volume > 0.);
        if clear_room || (!wet && self.wet) {
            self.room.clear();
        }
        self.wet = wet;
        let mut stats = VoiceStats::default();
        let mut send = [[0f64; 2]; FRAME];
        let mut block = [[0f32; 2]; FRAME];
        for f in frames {
            if f.params.route == Route::Silent || f.params.volume <= 0. {
                continue;
            }
            let i = self
                .channels
                .iter()
                .position(|c| c.id == Some(f.id))
                .or_else(|| self.channels.iter().position(|c| c.id.is_none()))
                .ok_or("voice channel capacity")?;
            self.channels[i].id = Some(f.id);
            self.channels[i].world = f.params.route == Route::World;
            if let Err(e) = self.channels[i]
                .filter
                .render(f.params, f.samples, &mut block)
            {
                self.reset();
                out.fill([0.; 2]);
                return Err(e);
            }
            stats.audible += 1;
            for j in 0..FRAME {
                for ear in 0..2 {
                    out[j][ear] += block[j][ear];
                    if wet && f.params.route == Route::World {
                        send[j][ear] += 0.4 * f64::from(block[j][ear]);
                    }
                }
            }
        }
        for (frame, input) in out.iter_mut().zip(send) {
            if wet {
                let mut stereo = frame.map(f64::from);
                self.room.mix(input, &mut stereo);
                *frame = stereo.map(|x| x as f32);
            }
            stats.peak = stats.peak.max(frame[0].abs()).max(frame[1].abs());
        }
        self.gain = (self.gain + 0.04).min(1.).min(0.98 / stats.peak.max(0.001));
        stats.gain = self.gain;
        for x in out.iter_mut().flatten() {
            *x *= self.gain;
        }
        Ok(stats)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn voice(id: u64, samples: &[f32; FRAME]) -> DecodedVoice<'_> {
        DecodedVoice {
            id,
            samples,
            params: MixParams {
                route: Route::World,
                pan: 0.,
                volume: 1.,
                highpass: None,
                lowpass: None,
            },
        }
    }
    #[test]
    fn bounded_sum_and_reject_duplicates() {
        let mut mixer = VoiceMixer::default();
        let samples = [1.; FRAME];
        let voices: [_; MAX_SPEAKERS] = std::array::from_fn(|i| voice(i as u64, &samples));
        let mut out = [[0.; 2]; FRAME];
        let stats = mixer.mix(&voices, true, &mut out).unwrap();
        assert_eq!(stats.audible, 16);
        assert!(stats.gain < 1. && out.iter().flatten().all(|v| v.abs() <= 0.981));
        assert!(mixer.mix(&[voices[0]; 2], true, &mut out).is_err());
        assert_eq!(out, [[0.; 2]; FRAME]);
    }
    #[test]
    fn world_reflection_never_leaks_into_radio_or_silence() {
        let mut mixer = VoiceMixer::default();
        let mut impulse = [0.; FRAME];
        impulse[0] = 1.;
        let mut out = [[0.; 2]; FRAME];
        let mut f = voice(4, &impulse);
        mixer.mix(&[f], true, &mut out).unwrap();
        assert!(out[800..].iter().flatten().any(|v| v.abs() > 0.001));
        f.params.route = Route::Radio;
        mixer.mix(&[f], true, &mut out).unwrap();
        assert!(out[1..].iter().flatten().all(|&x| x == 0.));
        mixer.mix(&[], true, &mut out).unwrap();
        assert_eq!(out, [[0.; 2]; FRAME]);
    }
}
