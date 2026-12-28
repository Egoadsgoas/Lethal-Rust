//! Device-independent PCM consumer. No device I/O, synchronization lock or
//! allocation in a validated, preallocated caller's render callback.
use crate::{cues::CueBank, pcm::Pcm, Result};
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::{
    atomic::{AtomicU64, Ordering},
    Arc,
};

const MAX_DECODED_BYTES: usize = 64 * 1024 * 1024;
const MAX_CLIPS: usize = 512;
const MAX_VOICES: usize = 64;
const PHASES: usize = 64;
const TAPS: usize = 32;
const MAX_RATE: u32 = 192_000;
const MIN_RATE: u32 = 8_000;
const BANDS: [f64; 17] = [
    1., 1.125, 1.25, 1.5, 2., 2.5, 3., 4., 6., 8., 12., 16., 24., 32., 48., 64., 96.,
];
static NEXT_BANK: AtomicU64 = AtomicU64::new(1);

/// One readonly, bounded bank of decoded PCM. Load before sound callback;
/// dropping it, or the mixer holding it, likewise belongs off the sound thread.
#[derive(Debug)]
pub struct PreparedClips {
    ids: BTreeMap<String, usize>,
    pcm: Vec<Pcm>,
    bytes: usize,
    generation: u64,
}
impl PreparedClips {
    /// Prepare user clips off the audio thread, e.g. after calling Pcm::decode.
    /// All PCM fields are public, so validate even manually constructed buffers.
    pub fn from_pcm(clips: Vec<(String, Pcm)>) -> Result<Arc<Self>> {
        if clips.is_empty() || clips.len() > MAX_CLIPS {
            return Err("invalid number of PCM clips".into());
        }
        let mut ids = BTreeMap::new();
        let mut pcm = Vec::with_capacity(clips.len());
        let mut bytes = 0usize;
        for (mut id, mut clip) in clips {
            if id.is_empty() || id.len() > 1024 || id.trim().is_empty() {
                return Err("invalid PCM clip ID".into());
            }
            if !(MIN_RATE..=MAX_RATE).contains(&clip.rate)
                || !matches!(clip.channels, 1 | 2)
                || clip.interleaved.is_empty()
                || clip.interleaved.len() % usize::from(clip.channels) != 0
            {
                return Err("invalid PCM buffer layout or sample rate".into());
            }
            let size = clip
                .interleaved
                .len()
                .checked_mul(2)
                .ok_or("PCM size overflow")?;
            bytes = bytes
                .checked_add(size)
                .filter(|&n| n <= MAX_DECODED_BYTES)
                .ok_or("PCM bank exceeds memory limit")?;
            // Don't retain oversized scratch capacity supplied by the decoder.
            id.shrink_to_fit();
            clip.interleaved.shrink_to_fit();
            if ids.insert(id, pcm.len()).is_some() {
                return Err("duplicate PCM clip ID".into());
            }
            pcm.push(clip);
        }
        Ok(Arc::new(Self {
            ids,
            pcm,
            bytes,
            generation: NEXT_BANK.fetch_add(1, Ordering::Relaxed),
        }))
    }

    pub fn from_original(bank: &CueBank, owner_local_dir: &Path) -> Result<Arc<Self>> {
        let count = bank.audio.waves.len();
        if count == 0 || count > MAX_CLIPS {
            return Err("unreviewed size of the original audio bank".into());
        }
        let mut ids = BTreeMap::new();
        let mut pcm = Vec::with_capacity(count);
        let mut bytes = 0usize;
        for (id, w) in &bank.audio.waves {
            let count_bytes = w
                .sample_frames
                .checked_mul(usize::from(w.channels))
                .and_then(|n| n.checked_mul(2))
                .ok_or("PCM byte count overflow")?;
            bytes = bytes
                .checked_add(count_bytes)
                .ok_or("PCM bank byte count overflow")?;
            if bytes > MAX_DECODED_BYTES
                || !(MIN_RATE..=MAX_RATE).contains(&w.sample_rate)
                || count_bytes as u64 >= w.bytes
            {
                return Err("decoded original audio would exceed agreed bounds".into());
            }
            let decoded = Pcm::load(&bank.audio, owner_local_dir, id)?;
            ids.insert(id.clone(), pcm.len());
            pcm.push(decoded);
        }
        Ok(Arc::new(Self {
            ids,
            pcm,
            bytes,
            generation: NEXT_BANK.fetch_add(1, Ordering::Relaxed),
        }))
    }
    pub fn len(&self) -> usize {
        self.pcm.len()
    }
    pub fn is_empty(&self) -> bool {
        self.pcm.is_empty()
    }
    pub fn decoded_bytes(&self) -> usize {
        self.bytes
    }
    pub fn sample(&self, id: &str) -> Option<&Pcm> {
        self.pcm.get(*self.ids.get(id)?)
    }
    pub fn prepare(&self, clip: &str, pitch: f32, gain: f32) -> Result<MixCommand> {
        if !pitch.is_finite()
            || !(0.001..=4.0).contains(&pitch)
            || !gain.is_finite()
            || !(0. ..=1.).contains(&gain)
        {
            return Err("invalid one-shot pitch or gain".into());
        }
        let slot = *self.ids.get(clip).ok_or("unknown PCM clip ID")?;
        Ok(MixCommand {
            generation: self.generation,
            slot,
            pitch,
            gain,
            priority: 0,
            emitter: None, trace_lane: None,
            point: None,
            room: 0.,
        })
    }
}
/// Small fixed handoff metadata only (no disk work, sound, lock, or heap allocation).
/// It is intentionally not Clone or Copy; move it once from the source timing adapter.
#[derive(Debug)]
pub struct MixCommand {
    generation: u64,
    slot: usize,
    pitch: f32,
    gain: f32,
    priority: u8,
    emitter: Option<u64>, trace_lane: Option<usize>,
    point: Option<Point>,
    room: f32,
}

#[derive(Debug)]
struct Point {
    blend:f64,
    pan: f64,
    level: f64,
    blocked: f64,
}

impl MixCommand {
    /// At admission a higher priority may displace a lower one. Ties never steal.
    pub fn priority(mut self, priority: u8) -> Self {
        self.priority = priority;
        self
    }

    /// Set a post-attenuation room send, preserving the direct signal.
    pub fn room(mut self, room: f32) -> Result<Self> {
        if !(0.0..=1.0).contains(&room) {
            return Err("room send must be between zero and one".into());
        }
        self.room = room;
        Ok(self)
    }

    /// Place a one-shot at a fixed source-minus-listener offset. Stereo files
    /// fold to a point. Gain is constant within 'near' and inverse-distance beyond.
    /// A blocked path (0 to 1) reduces both loudness and high frequencies.
    pub fn spatial(
        mut self,
        offset: [f32; 3],
        listener_right: [f32; 3],
        near: f32,
        blocked: f32,
        room: f32,
    ) -> Result<Self> {
        if !offset.iter().chain(&listener_right).all(|x| x.is_finite())
            || !near.is_finite()
            || near <= 0.
            || !(0.0..=1.0).contains(&blocked)
        {
            return Err("invalid spatial audio parameters".into());
        }
        // Compute norms in f64 so even extreme finite f32 coordinates stay finite.
        let dot = |a: [f32; 3], b: [f32; 3]| {
            a.into_iter()
                .zip(b)
                .map(|(x, y)| f64::from(x) * f64::from(y))
                .sum::<f64>()
        };
        let right = dot(listener_right, listener_right).sqrt();
        if right == 0. {
            return Err("listener right vector is zero".into());
        }
        let distance = dot(offset, offset).sqrt();
        let pan = if distance == 0. {
            0.
        } else {
            (dot(offset, listener_right) / (distance * right)).clamp(-1., 1.)
        };
        let blocked = f64::from(blocked);
        let near = f64::from(near);
        self.point = Some(Point {
            blend:1.,
            pan,
            level: (near / distance.max(near)) * (1. - 0.65 * blocked),
            blocked,
        });
        self.room(room)
    }

    /// A shared moving source with stock linear attenuation; tracing is opt-in and device independent.
    pub fn moving_linear(mut self, id:u64, lane:Option<usize>, offset:[f32;3], right:[f32;3], near:f32, far:f32)->Result<Self>{
        if id==0 || !far.is_finite() || far<=near || lane.is_some_and(|l|l>=4) {return Err("invalid moving emitter bounds".into());}
        self=self.spatial(offset,right,near,0.,0.)?;
        let d=offset.iter().map(|x|f64::from(*x).powi(2)).sum::<f64>().sqrt();
        self.point.as_mut().unwrap().level=(1.-(d-f64::from(near))/f64::from(far-near)).clamp(0.,1.);
        self.emitter=Some(id);self.trace_lane=lane;Ok(self)
    }
    pub fn stereo_blend(mut self,blend:f32,attenuation:f32)->Result<Self>{
        if !(0. ..=1.).contains(&blend)||!(0. ..=1.).contains(&attenuation){return Err("invalid source blend".into())}
        let p=self.point.as_mut().ok_or("missing source point")?;p.blend=f64::from(blend);p.level=f64::from(attenuation);Ok(self)
    }
    pub fn trace_voice(mut self,lane:Option<usize>)->Result<Self>{if lane.is_some_and(|x|x>=14){return Err("invalid trace lane".into())}self.trace_lane=lane;Ok(self)}
    pub fn pitch(&self) -> f32 {
        self.pitch
    }
    pub fn gain(&self) -> f32 {
        self.gain
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Channels {
    Mono,
    Stereo,
}
impl Channels {
    pub fn count(self) -> usize {
        match self {
            Self::Mono => 1,
            Self::Stereo => 2,
        }
    }
}
#[derive(Clone, Copy, Debug)]
pub struct OutputSpec {
    pub rate: u32,
    pub channels: Channels,
    pub voice_limit: usize,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum QueueResult {
    Queued {
        effective_frame: u64,
    },
    /// No slot is available with strictly lower priority than the new shot.
    DroppedCapacity,
}
/// Admission of a persistent, explicitly authored ambient/music emitter.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LoopResult {
    Started { effective_frame: u64 },
    AlreadyActive,
    DroppedCapacity,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RenderStats {
    pub frames: usize,
    pub clipped_samples: usize,
    pub voices_finished: usize,
    /// Per-voice nonzero signal contributions after spatialization, gain and active master; only tagged QA voices.
    pub traced_nonzero: [u32;8],
    /// Independently traced music/speech lanes; old effect counters keep their stable shape.
    pub traced_arrivals: [u32;2],
    pub traced_company_desk:[u32;2],
    pub traced_ladder:[u32;2],
}

#[derive(Debug)]
struct Kernels(Vec<f32>);
impl Kernels {
    fn new() -> Self {
        let mut data = Vec::with_capacity(BANDS.len() * (PHASES + 1) * TAPS);
        for &band in &BANDS {
            // Fixed conservative cutoff per (upper) decimation band. Build once;
            // render interpolates phase taps and does not compute trig.
            let cutoff = if band == 1. { 1. } else { 0.92 / band };
            for i in 0..=PHASES {
                let frac = i as f64 / PHASES as f64;
                let mut row = [0.; TAPS];
                for (j, p) in row.iter_mut().enumerate() {
                    let x = (j as f64 - (TAPS / 2) as f64 + 1.) - frac;
                    let r = (x / (TAPS as f64 * 0.5)).abs();
                    let window = if r >= 1. {
                        0.
                    } else {
                        // Symmetric Blackman window.
                        0.42 + 0.5 * (std::f64::consts::PI * r).cos()
                            + 0.08 * (std::f64::consts::TAU * r).cos()
                    };
                    let phase = std::f64::consts::PI * cutoff * x;
                    *p = cutoff * window * if phase == 0. { 1. } else { phase.sin() / phase };
                }
                let sum = row.iter().sum::<f64>();
                data.extend(row.into_iter().map(|n| (n / sum) as f32));
            }
        }
        Self(data)
    }
    fn get(&self, band: usize, phase: usize) -> &[f32] {
        let s = (band * (PHASES + 1) + phase) * TAPS;
        &self.0[s..s + TAPS]
    }
}
// Every accepted f32 pitch (0.001..=4) is an integer multiple of 2^-33.
// Keep a common denominator when retuning. At 192 kHz the largest numerator
// is below 2^53. Only integer additions and one carry are needed per sample.
#[derive(Debug)]
struct SampleClock {
    frame: usize,
    phase: u64,
    denominator: u64,
    whole_step: usize,
    phase_step: u64,
}
impl SampleClock {
    fn new(input: u32, output: u32, pitch: f32) -> Self {
        let mut clock = Self {
            frame: 0, phase: 0, denominator: u64::from(output) << 33,
            whole_step: 0, phase_step: 0,
        };
        clock.retune(input, pitch);
        clock
    }
    fn retune(&mut self, input: u32, pitch: f32) {
        let ticks = (f64::from(pitch) * (1u64 << 33) as f64) as u64 * u64::from(input);
        self.whole_step = (ticks / self.denominator) as usize;
        self.phase_step = ticks % self.denominator;
    }
    fn position(&self) -> f64 {
        self.frame as f64 + self.phase as f64 / self.denominator as f64
    }
    fn advance(&mut self) {
        self.frame += self.whole_step;
        self.phase += self.phase_step;
        if self.phase >= self.denominator {
            self.phase -= self.denominator;
            self.frame += 1;
        }
    }
}
#[derive(Debug)]
struct Voice {
    emitter: Option<u64>, trace_lane: Option<usize>,
    loop_id: Option<u64>,
    slot: usize,
    gain: f32,
    start: u64,
    clock: SampleClock,
    filter_band: Option<usize>,
    priority: u8,
    point: Option<PointFilter>,
    room: f64,
}

#[derive(Debug)]
struct PointFilter {
    blend:f64,
    gains: [f64; 2],
    alpha: f64,
    state: f64,
}

impl PointFilter {
    fn new(point: Point, spec: OutputSpec) -> Self {
        let gains = match spec.channels {
            Channels::Mono => [point.level; 2],
            Channels::Stereo => [
                point.level * ((1. - point.pan) * 0.5).sqrt(),
                point.level * ((1. + point.pan) * 0.5).sqrt(),
            ],
        };
        let alpha = if point.blocked == 0. {
            1.
        } else {
            // One-pole wall filter, falling to 800 Hz at full occlusion.
            let cutoff = 800. / (point.blocked * point.blocked);
            1. - (-std::f64::consts::TAU * cutoff / f64::from(spec.rate)).exp()
        };
        Self {
            blend:point.blend,
            gains,
            alpha,
            state: 0.,
        }
    }

    fn process(&mut self, frame: [f64; 2]) -> [f64; 2] {
        let x = (frame[0] + frame[1]) * 0.5;
        if self.alpha == 1. {
            self.state = x;
        } else {
            self.state += (x - self.state) * self.alpha;
            if self.state.abs() < 1e-20 {
                self.state = 0.;
            }
        }
        [frame[0]*(1.-self.blend)+self.state*self.gains[0]*self.blend,frame[1]*(1.-self.blend)+self.state*self.gains[1]*self.blend]
    }
}

struct Delay {
    samples: Vec<f64>,
    cursor: usize,
}

/// Four unequal delays mixed through a normalized Hadamard matrix with
/// 0.62 feedback. The mixer owns this bus, so tails outlive individual voices.
pub(crate) struct Room {
    lines: [Delay; 4],
    nonzero: usize,
}

impl Room {
    pub(crate) fn new(rate: u32) -> Self {
        let lines = [0.0173, 0.0231, 0.0297, 0.0377].map(|seconds| Delay {
            samples: vec![0.; (f64::from(rate) * seconds).round() as usize],
            cursor: 0,
        });
        Self { lines, nonzero: 0 }
    }

    pub(crate) fn clear(&mut self) {
        for line in &mut self.lines {
            line.samples.fill(0.);
            line.cursor = 0;
        }
        self.nonzero = 0;
    }

    pub(crate) fn mix(&mut self, send: [f64; 2], out: &mut [f64; 2]) {
        if self.nonzero == 0 && send == [0.; 2] {
            return;
        }
        let [a, b, c, d] = self.lines.each_ref().map(|line| line.samples[line.cursor]);
        out[0] += 0.15 * (a + c);
        out[1] += 0.15 * (b + d);
        let feedback = [a + b + c + d, a - b + c - d, a + b - c - d, a - b - c + d];
        for (i, line) in self.lines.iter_mut().enumerate() {
            let value = send[i % 2] + 0.31 * feedback[i];
            let slot = &mut line.samples[line.cursor];
            self.nonzero -= usize::from(*slot != 0.);
            // Flush inaudible residuals so a decayed room returns to the idle path.
            *slot = if value.abs() < 1e-12 { 0. } else { value };
            self.nonzero += usize::from(*slot != 0.);
            line.cursor += 1;
            if line.cursor == line.samples.len() {
                line.cursor = 0;
            }
        }
    }
}

/// Owns the PCM clock. The consumer, not the game/simulation callback or OS clock,
/// advances time by the number of frames actually rendered. No wall-clock drift,
/// backend thread, device, synth, voice chat, input capture or platform mixer.
pub struct Mixer {
    bank: Arc<PreparedClips>,
    spec: OutputSpec,
    kernels: Kernels,
    live: Vec<Voice>,
    room: Room,
    rendered: u64,
    master: f32,
}
impl Mixer {
    /// Starts with master=0. Only an explicit *in-app* gain change makes samples nonzero.
    pub fn new(bank: Arc<PreparedClips>, spec: OutputSpec) -> Result<Self> {
        if !(MIN_RATE..=MAX_RATE).contains(&spec.rate)
            || !(1..=MAX_VOICES).contains(&spec.voice_limit)
        {
            return Err("audio output rate or voice limit outside supported bounds".into());
        }
        Ok(Self {
            bank,
            spec,
            kernels: Kernels::new(),
            live: Vec::with_capacity(spec.voice_limit),
            room: Room::new(spec.rate),
            rendered: 0,
            master: 0.,
        })
    }
    pub fn output(&self) -> OutputSpec {
        self.spec
    }
    pub fn rendered_frames(&self) -> u64 {
        self.rendered
    }
    /// Counts queued and playing voices. Room tails render independently.
    pub fn active_voices(&self) -> usize {
        self.live.len()
    }
    pub fn set_master(&mut self, master: f32) -> Result<()> {
        if !master.is_finite() || !(0. ..=1.).contains(&master) {
            return Err("invalid in-app master gain".into());
        }
        self.master = master;
        Ok(())
    }
    /// Push an accepted event now, or at an absolute output frame from the same
    /// mixer clock. A late submission begins at the first unrendered frame.
    pub fn push(&mut self, cmd: MixCommand, frame: Option<u64>) -> Result<QueueResult> {
        self.push_internal(cmd, frame, None)
    }

    /// Loop the whole authored file (not an inferred loop region), at the given
    /// sample-clock frame. A nonzero ID identifies this emitter, not the clip;
    /// repeated start for an active/pending emitter never resets its playhead.
    /// Stop it before changing tracks. Uses the same budget/priority as one-shots.
    pub fn start_loop(
        &mut self,
        voice_id: u64,
        cmd: MixCommand,
        frame: Option<u64>,
    ) -> Result<LoopResult> {
        if voice_id == 0 {
            return Err("loop emitter ID must be nonzero".into());
        }
        if cmd.generation != self.bank.generation {
            return Err("audio command belongs to another PCM bank".into());
        }
        if self.live.iter().any(|v| v.loop_id == Some(voice_id)) {
            return Ok(LoopResult::AlreadyActive);
        }
        Ok(match self.push_internal(cmd, frame, Some(voice_id))? {
            QueueResult::Queued { effective_frame } => LoopResult::Started { effective_frame },
            QueueResult::DroppedCapacity => LoopResult::DroppedCapacity,
        })
    }

    /// Cancel a scheduled or playing loop, without touching unrelated voices.
    /// Any already existing shared room tail decays naturally; clear() also resets it.
    pub fn stop_loop(&mut self, voice_id: u64) -> bool {
        if let Some(i) = self.live.iter().position(|v| v.loop_id == Some(voice_id)) {
            self.live.remove(i);
            true
        } else {
            false
        }
    }

    /// Update all voices on this emitter without resetting any audio cursor or room/delay history.
    pub fn move_emitter(&mut self, command:MixCommand)->Result<usize>{
        if command.generation!=self.bank.generation{return Err("foreign emitter bank".into())}
        let id=command.emitter.ok_or("no moving emitter")?;
        let pf=PointFilter::new(command.point.ok_or("no spatial point")?,self.spec);
        let mut moved=0; for v in &mut self.live {if v.emitter==Some(id){
            let existing=v.point.as_mut().ok_or("missing point filter")?;
            existing.alpha=pf.alpha;existing.gains=pf.gains;existing.blend=pf.blend;moved+=1;
        }} Ok(moved)
    }
    /// A looping motor may vary pitch and levels every frame, without resetting phase or pulling a second voice.
    pub fn retune_loop(&mut self,command:MixCommand)->Result<bool>{
        if command.generation!=self.bank.generation{return Err("foreign loop bank".into())}
        let id=command.emitter.ok_or("no loop emitter")?;let p=PointFilter::new(command.point.ok_or("missing loop location")?,self.spec);
        let Some(v)=self.live.iter_mut().find(|v|v.loop_id==Some(id)&&v.slot==command.slot)else{return Ok(false)};
        let step=f64::from(self.bank.pcm[v.slot].rate)*f64::from(command.pitch)/f64::from(self.spec.rate);
        let band = if step == 1. && v.clock.phase == 0 {
            None
        } else {
            Some(BANDS.iter().position(|&x| x>=step).ok_or("unsupported loop rate")?)
        };
        let f=v.point.as_mut().ok_or("unplaced loop")?;
        f.alpha=p.alpha; f.gains=p.gains; f.blend=p.blend;
        v.gain=command.gain;
        v.clock.retune(self.bank.pcm[v.slot].rate,command.pitch);
        v.filter_band=band;
        Ok(true)
    }
    pub fn has_emitter(&self,id:u64)->bool{self.live.iter().any(|v|v.emitter==Some(id))}
    pub fn stop_emitter(&mut self,id:u64)->usize{let n=self.live.len();self.live.retain(|v|v.emitter!=Some(id));n-self.live.len()}
    fn push_internal(
        &mut self,
        cmd: MixCommand,
        frame: Option<u64>,
        loop_id: Option<u64>,
    ) -> Result<QueueResult> {
        if cmd.generation != self.bank.generation {
            return Err("audio command belongs to another PCM bank".into());
        }
        let pcm = self.bank.pcm.get(cmd.slot).ok_or("unavailable PCM slot")?;
        let step = f64::from(pcm.rate) * f64::from(cmd.pitch) / f64::from(self.spec.rate);
        let filter_band = if step == 1. {
            None
        } else {
            Some(
                BANDS
                    .iter()
                    .position(|&x| x >= step)
                    .ok_or("sample conversion band unavailable")?,
            )
        };
        if self.live.len() >= self.spec.voice_limit {
            let victim = self
                .live
                .iter()
                .enumerate()
                .filter(|(_, v)| v.priority < cmd.priority)
                .min_by_key(|(_, v)| v.priority)
                .map(|(index, _)| index);
            let Some(index) = victim else {
                return Ok(QueueResult::DroppedCapacity);
            };
            // Stable order makes the oldest lowest-priority slot the first victim.
            self.live.remove(index);
        }
        let start = frame.unwrap_or(self.rendered).max(self.rendered);
        self.live.push(Voice {
            emitter:cmd.emitter,trace_lane:cmd.trace_lane,
            loop_id,
            slot: cmd.slot,
            gain: cmd.gain,
            start,
            clock: SampleClock::new(pcm.rate, self.spec.rate, cmd.pitch),
            filter_band,
            priority: cmd.priority,
            point: cmd.point.map(|point| PointFilter::new(point, self.spec)),
            room: f64::from(cmd.room),
        });
        Ok(QueueResult::Queued {
            effective_frame: start,
        })
    }
    /// Stop this port's queued/active voices (e.g. scene teardown). Sequence IDs
    /// stay with the original event adapter; clearing playback does not rearm one-shots.
    pub fn clear(&mut self) {
        self.live.clear();
        self.room.clear();
    }
    pub fn render_f32(&mut self, output: &mut [f32]) -> Result<RenderStats> {
        self.render(output, |x| x)
    }
    pub fn render_i16(&mut self, output: &mut [i16]) -> Result<RenderStats> {
        self.render(output, |x| {
            (x * 32768.).round_ties_even().clamp(-32768., 32767.) as i16
        })
    }
    fn render<T>(&mut self, output: &mut [T], cast: impl Fn(f32) -> T) -> Result<RenderStats> {
        let channels = self.spec.channels.count();
        if output.len() % channels != 0 {
            return Err("incomplete interleaved audio output frame".into());
        }
        let start = self.rendered;
        let frames = output.len() / channels;
        let end = start
            .checked_add(frames as u64)
            .ok_or("output audio frame clock overflow")?;
        let mut stats = RenderStats {
            frames,
            ..Default::default()
        };
        for (i, dst) in output.chunks_exact_mut(channels).enumerate() {
            let now = start + i as u64;
            let mut s = [0f64; 2];
            let mut send = [0f64; 2];
            for v in &mut self.live {
                if now < v.start {
                    continue;
                }
                let p = &self.bank.pcm[v.slot];
                let limit = frames_in(p);
                if v.clock.frame >= limit {
                    continue;
                }
                // Mute affects the output only. Keep filter and room time continuous.
                if v.gain != 0. && (self.master != 0. || v.room != 0. || v.point.is_some()) {
                    let x = match v.filter_band {
                        Some(k) => {
                            sample_filtered(p, v.clock.position(), k, &self.kernels, v.loop_id.is_some())
                        }
                        None => sample_at(p, v.clock.frame),
                    };
                    let x = match &mut v.point {
                        Some(point) => point.process(x),
                        None => x,
                    };
                    for n in 0..2 {
                        let dry = x[n] * f64::from(v.gain);
                        if dry!=0. && self.master>0. {if let Some(l)=v.trace_lane {if let Some(n)=stats.traced_nonzero.get_mut(l){*n=n.saturating_add(1)}else if l<10{let n=&mut stats.traced_arrivals[l-8];*n=n.saturating_add(1)}else if l<12{let n=&mut stats.traced_company_desk[l-10];*n=n.saturating_add(1)}else if let Some(n)=stats.traced_ladder.get_mut(l-12){*n=n.saturating_add(1)}}}
                        s[n] += dry;
                        if v.room != 0. {
                            send[n] += dry * v.room;
                        }
                    }
                }
                v.clock.advance();
                if v.loop_id.is_some() && v.clock.frame >= limit {
                    v.clock.frame %= limit;
                }
            }
            self.room.mix(send, &mut s);
            if channels == 1 {
                s[0] = (s[0] + s[1]) * 0.5;
            }
            for (dst, s) in dst.iter_mut().zip(s) {
                let x = s * f64::from(self.master);
                stats.clipped_samples += usize::from(x.abs() > 1.);
                *dst = cast(x.clamp(-1., 1.) as f32);
            }
        }
        let old = self.live.len();
        self.live
            .retain(|v| v.clock.frame < frames_in(&self.bank.pcm[v.slot]));
        stats.voices_finished = old - self.live.len();
        self.rendered = end;
        Ok(stats)
    }
}
fn frames_in(p: &Pcm) -> usize {
    p.interleaved.len() / usize::from(p.channels)
}
fn sample_at(p: &Pcm, i: usize) -> [f64; 2] {
    if p.channels == 1 {
        [f64::from(p.interleaved[i]) / 32768.; 2]
    } else {
        [
            f64::from(p.interleaved[i * 2]) / 32768.,
            f64::from(p.interleaved[i * 2 + 1]) / 32768.,
        ]
    }
}
fn sample_filtered(p: &Pcm, pos: f64, band: usize, taps: &Kernels, looping: bool) -> [f64; 2] {
    let n = pos.floor() as isize;
    let phase = pos.fract() * PHASES as f64;
    let i = phase.floor() as usize;
    let t = phase.fract();
    let a = taps.get(band, i);
    let b = taps.get(band, (i + 1).min(PHASES));
    let end = frames_in(p) as isize - 1;
    let mut result = [0.; 2];
    for j in 0..TAPS {
        let tap = f64::from(a[j]) + (f64::from(b[j]) - f64::from(a[j])) * t;
        let source = n + j as isize - (TAPS / 2) as isize + 1;
        let k = if looping && (source < 0 || source > end) {
            source.rem_euclid(end + 1)
        } else {
            source.clamp(0, end)
        } as usize;
        let x = sample_at(p, k);
        result[0] += x[0] * tap;
        result[1] += x[1] * tap;
    }
    result
}

#[cfg(test)]
fn synthetic_clip_bank(pcm: Vec<Pcm>) -> Arc<PreparedClips> {
    Arc::new(PreparedClips {
        ids: pcm
            .iter()
            .enumerate()
            .map(|(i, _)| (i.to_string(), i))
            .collect(),
        bytes: pcm.iter().map(|x| x.interleaved.len() * 2).sum(),
        pcm,
        generation: NEXT_BANK.fetch_add(1, Ordering::Relaxed),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn pcm(rate: u32, channels: u16, interleaved: &[i16]) -> Pcm {
        Pcm {
            rate,
            channels,
            interleaved: interleaved.to_vec(),
        }
    }
    fn spec(rate: u32, channels: Channels, voice_limit: usize) -> OutputSpec {
        OutputSpec {
            rate,
            channels,
            voice_limit,
        }
    }
    #[test]
    fn user_bank_checks_layout_ids_and_command_parameters() {
        let p = pcm(8000, 1, &[1, 2]);
        assert!(PreparedClips::from_pcm(vec![]).is_err());
        assert!(PreparedClips::from_pcm(vec![(" ".into(), p.clone())]).is_err());
        assert!(PreparedClips::from_pcm(vec![("x".into(), p.clone()); 2]).is_err());
        assert!(PreparedClips::from_pcm(vec![("x".into(), p.clone()); MAX_CLIPS + 1]).is_err());
        for malformed in [
            pcm(8000, 0, &[1]),
            pcm(8000, 1, &[]),
            pcm(8000, 2, &[1]),
            pcm(7999, 1, &[1]),
            pcm(MAX_RATE + 1, 1, &[1]),
        ] {
            assert!(PreparedClips::from_pcm(vec![("x".into(), malformed)]).is_err());
        }
        let bank = PreparedClips::from_pcm(vec![("tap".into(), p)]).unwrap();
        assert_eq!(bank.decoded_bytes(), 4);
        let cmd = || bank.prepare("tap", 1., 1.).unwrap();
        assert!(bank.prepare("absent", 1., 1.).is_err());
        assert!(cmd().room(f32::NAN).is_err());
        assert!(cmd().room(1.01).is_err());
        assert!(cmd().spatial([0.; 3], [0.; 3], 1., 0., 0.).is_err());
        assert!(cmd().spatial([0.; 3], [1.; 3], 0., 0., 0.).is_err());
        assert!(cmd().spatial([0.; 3], [1.; 3], 1., -0.1, 0.).is_err());
        assert!(cmd()
            .spatial([f32::INFINITY; 3], [1.; 3], 1., 0., 0.)
            .is_err());
    }

    #[test]
    fn spatial_audio_tracks_listener_axis_distance_and_blocked_highs() {
        let src = pcm(48_000, 1, &[16384, -16384].repeat(64));
        let bank = PreparedClips::from_pcm(vec![("tap".into(), src)]).unwrap();
        let mut m = Mixer::new(bank.clone(), spec(48_000, Channels::Stereo, 1)).unwrap();
        m.set_master(1.).unwrap();
        let mut play = |offset, blocked| {
            let cmd = bank
                .prepare("tap", 1., 1.)
                .unwrap()
                .spatial(offset, [0., 0., 2.], 1., blocked, 0.)
                .unwrap();
            m.push(cmd, None).unwrap();
            let mut out = [0f32; 256];
            m.render_f32(&mut out).unwrap();
            out
        };
        let right = play([0., 0., 1.], 0.);
        let left = play([0., 0., -4.], 0.);
        let center = play([0.; 3], 0.);
        let blocked = play([0., 0., 1.], 1.);
        assert_eq!(&right[..2], &[0., 0.5]);
        assert_eq!(&left[..2], &[0.125, 0.]);
        assert_eq!(center[0], center[1]);
        assert!((center[0] - 0.5_f32.sqrt() * 0.5).abs() < 1e-6);
        assert!(blocked[1] > 0.);
        assert!(blocked[255].abs() < 0.025);
    }

    #[test]
    fn priority_displaces_only_the_lowest_voice() {
        let bank = synthetic_clip_bank(vec![pcm(8000, 1, &[1000])]);
        let mut m = Mixer::new(bank.clone(), spec(8000, Channels::Mono, 2)).unwrap();
        m.set_master(1.).unwrap();
        let cmd = |gain, priority| bank.prepare("0", 1., gain).unwrap().priority(priority);
        m.push(cmd(0.5, 9), None).unwrap();
        m.push(cmd(0.25, 2), None).unwrap();
        assert_eq!(
            m.push(cmd(1., 2), None).unwrap(),
            QueueResult::DroppedCapacity
        );
        assert_eq!(
            m.push(cmd(1., 3), None).unwrap(),
            QueueResult::Queued { effective_frame: 0 }
        );
        let mut frame = [0i16];
        assert_eq!(m.render_i16(&mut frame).unwrap().voices_finished, 2);
        assert_eq!(frame, [1500]);
    }

    #[test]
    fn room_persists_across_buffers_decays_and_clears() {
        let bank = synthetic_clip_bank(vec![pcm(8000, 1, &[16384])]);
        let cmd = || bank.prepare("0", 1., 1.).unwrap().room(0.75).unwrap();
        let output = spec(8000, Channels::Stereo, 1);
        let mut a = Mixer::new(bank.clone(), output).unwrap();
        let mut b = Mixer::new(bank.clone(), output).unwrap();
        for m in [&mut a, &mut b] {
            m.set_master(1.).unwrap();
            m.push(cmd(), Some(5)).unwrap();
        }
        let mut full = vec![0f32; 64_000];
        let mut split = full.clone();
        a.render_f32(&mut full).unwrap();
        for chunk in split.chunks_mut(126) {
            b.render_f32(chunk).unwrap();
        }
        assert_eq!(full, split);
        assert_eq!(&full[10..12], &[0.5, 0.5]);
        assert!(full[..10].iter().chain(&full[12..250]).all(|&x| x == 0.));
        assert!(full[250..2000].chunks_exact(2).any(|x| x[0] != x[1]));
        assert_eq!(a.room.nonzero, 0);
        a.push(cmd(), None).unwrap();
        a.render_f32(&mut full[..2]).unwrap();
        assert_eq!(a.active_voices(), 0);
        assert!(a.room.nonzero > 0);
        a.clear();
        a.render_f32(&mut full).unwrap();
        assert!(full.iter().all(|&x| x == 0.));
    }

    #[test]
    fn exact_same_rate_stereo_clip_and_mute_stays_at_time() {
        let bank = synthetic_clip_bank(vec![pcm(48_000, 1, &[32767, -32768, 16384, -16384])]);
        let mut m = Mixer::new(Arc::clone(&bank), spec(48_000, Channels::Stereo, 4)).unwrap();
        m.push(bank.prepare("0", 1., 1.).unwrap(), Some(2)).unwrap();
        let mut out = [999i16; 6];
        let r = m.render_i16(&mut out).unwrap();
        assert_eq!(
            out, [0; 6],
            "app master defaults to mute; OS is never accessed"
        );
        assert_eq!(r.frames, 3);
        assert_eq!(m.active_voices(), 1);
        m.set_master(1.).unwrap();
        m.render_i16(&mut out).unwrap();
        assert_eq!(out, [-32768, -32768, 16384, 16384, -16384, -16384]);
        assert_eq!(m.active_voices(), 0);
        assert_eq!(m.rendered_frames(), 6);
        for _ in 0..2 {
            m.push(bank.prepare("0", 1., 1.).unwrap(), None).unwrap();
        }
        let mut out = [0f32; 8];
        let r = m.render_f32(&mut out).unwrap();
        assert_eq!(out, [1., 1., -1., -1., 1., 1., -1., -1.]);
        assert_eq!(r.clipped_samples, 4);
        assert_eq!(r.voices_finished, 2);
        // Sum before master gain and clipping. The one-shot gain stays independent.
        m.set_master(0.5).unwrap();
        for _ in 0..2 {
            m.push(bank.prepare("0", 1., 1.).unwrap(), None).unwrap();
        }
        let r = m.render_f32(&mut out).unwrap();
        assert_eq!(r.clipped_samples, 0);
        assert_eq!(out[0], 32767.0 / 32768.);
        assert_eq!(out[2], -1.);
    }

    #[test]
    fn original_stereo_layout_retained_through_resample_and_mono_downmix() {
        let frames = 75;
        let bank = synthetic_clip_bank(vec![pcm(24_000, 2, &[8192, -4096].repeat(frames))]);
        let mut stereo = Mixer::new(Arc::clone(&bank), spec(48_000, Channels::Stereo, 1)).unwrap();
        let mut mono = Mixer::new(Arc::clone(&bank), spec(48_000, Channels::Mono, 1)).unwrap();
        for m in [&mut stereo, &mut mono] {
            m.set_master(1.).unwrap();
            m.push(bank.prepare("0", 1., 0.4).unwrap(), None).unwrap();
        }
        let mut a = vec![0f32; 2 * (frames * 2 + 9)];
        let mut b = vec![0f32; frames * 2 + 9];
        stereo.render_f32(&mut a).unwrap();
        mono.render_f32(&mut b).unwrap();
        for i in 0..frames * 2 {
            assert!((a[2 * i] - 0.1).abs() < 2e-6);
            assert!((a[2 * i + 1] + 0.05).abs() < 2e-6);
            assert!((b[i] - 0.025).abs() < 2e-6);
        }
        assert!(a[frames * 4..].iter().all(|&x| x == 0.));
        assert!(b[frames * 2..].iter().all(|&x| x == 0.));
        assert_eq!(stereo.active_voices(), 0);
        assert_eq!(mono.active_voices(), 0);
    }

    #[test]
    fn sixteen_khz_decimation_does_not_alias_full_level_source_twelve_khz() {
        let source = (0..4800)
            .map(|i| ((std::f64::consts::TAU * i as f64 / 4.).sin() * 24_000.).round() as i16)
            .collect::<Vec<_>>();
        let bank = synthetic_clip_bank(vec![pcm(48_000, 1, &source)]);
        let mut m = Mixer::new(Arc::clone(&bank), spec(16_000, Channels::Mono, 1)).unwrap();
        m.set_master(1.).unwrap();
        m.push(bank.prepare("0", 1., 1.).unwrap(), None).unwrap();
        let mut out = vec![0f32; 1600];
        let r = m.render_f32(&mut out).unwrap();
        let active = &out[20..1580]; // exclude finite clip ends
        let rms = (active.iter().map(|x| x * x).sum::<f32>() / (active.len() as f32)).sqrt();
        assert!(rms < 0.015, "alias residual RMS {rms}");
        assert_eq!(r.voices_finished, 1);
        println!("48->16 kHz, 12 kHz filter rejection measured RMS {rms}");
    }

    #[test]
    fn split_callbacks_have_identical_phase_and_handle_bounded_capacity() {
        let input = (0i32..1970)
            .flat_map(|i| {
                [
                    ((i * 43) % 9567 - 4838) as i16,
                    ((i * 97) % 20177 - 10543) as i16,
                ]
            })
            .collect::<Vec<_>>();
        let bank = synthetic_clip_bank(vec![pcm(44_100, 2, &input)]);
        let output = spec(48_000, Channels::Stereo, 2);
        let mut a = Mixer::new(Arc::clone(&bank), output).unwrap();
        let mut b = Mixer::new(Arc::clone(&bank), output).unwrap();
        for m in [&mut a, &mut b] {
            m.set_master(0.8).unwrap();
            assert_eq!(
                m.push(bank.prepare("0", 1.074, 0.6).unwrap(), Some(7))
                    .unwrap(),
                QueueResult::Queued { effective_frame: 7 }
            );
            assert_eq!(
                m.push(bank.prepare("0", 0.95, 0.44).unwrap(), Some(51))
                    .unwrap(),
                QueueResult::Queued {
                    effective_frame: 51
                }
            );
            assert_eq!(
                m.push(bank.prepare("0", 1., 0.6).unwrap(), Some(52))
                    .unwrap(),
                QueueResult::DroppedCapacity
            );
        }
        let foreign = synthetic_clip_bank(vec![pcm(48_000, 1, &[1])]);
        assert!(a.push(foreign.prepare("0", 1., 1.).unwrap(), None).is_err());
        let mut whole = [0f32; 6000];
        let mut split = [0f32; 6000];
        assert!(a.render_f32(&mut [0.; 1]).is_err());
        assert_eq!(a.rendered_frames(), 0);
        a.render_f32(&mut whole).unwrap();
        for v in split.chunks_mut(254) {
            b.render_f32(v).unwrap();
        }
        assert_eq!(whole, split);
        assert!(whole[..14].iter().all(|&v| v == 0.));
        assert_eq!(a.active_voices(), 0);
        assert_eq!(b.active_voices(), 0);
        assert_eq!(
            b.push(bank.prepare("0", 1., 1.).unwrap(), Some(5)).unwrap(),
            QueueResult::Queued {
                effective_frame: 3000
            }
        );
        b.clear();
        assert_eq!(b.active_voices(), 0);
        assert_eq!(b.rendered_frames(), 3000);
    }
}
