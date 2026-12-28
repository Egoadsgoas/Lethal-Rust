//! Single owner for already-authored footstep, hangar and terminal triggers.
//! Source gates preserved; no extra timer, layout assumptions or noise playback.
use crate::{
    cues::{Cue, CueBank, DoorFrameAudio, LandingAudio, NodeAudio, ShopAudio},
    footstep,
    mixer::{MixCommand, PreparedClips},
    FootInput, FootState, OneShot, Result,
};
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;

const MAX_PLAYERS: usize = 64;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StepStatus {
    DuplicateOrStale,
    OriginalGateSilent,
    Emitted,
}
#[derive(Debug)]
pub struct StepDispatch {
    pub status: StepStatus,
    /// Original AI noise and walkie intents are separate; not added to speaker mix.
    pub original: Option<OneShot>,
    pub command: Option<MixCommand>,
}
#[derive(Debug)]
pub struct CueDispatch {
    pub original: Cue,
    /// No waveform is generated for legitimate Unity intents not extracted locally.
    pub command: Option<MixCommand>,
}
#[derive(Debug)]
pub enum ShopDispatch {
    Silent,
    Duplicate,
    /// The caller validates and delivers this actual transition, not e.g. keyboard text.
    WaitForDelivery {
        transition: u64,
        index: i32,
    },
    Immediate(CueDispatch),
}

#[derive(Default)]
struct PlayerEvents {
    state: FootState,
    last_step: Option<u64>,
}

pub struct OriginalAudio {
    bank: CueBank,
    pcm: Arc<PreparedClips>,
    player: BTreeMap<u64, PlayerEvents>,
    landing: LandingAudio,
    shop: ShopAudio,
}
impl OriginalAudio {
    /// File work only; preload away from any future audio buffer callback.
    pub fn load(owner_local_dir: &Path) -> Result<Self> {
        let bank = CueBank::load(owner_local_dir)?;
        let pcm = PreparedClips::from_original(&bank, owner_local_dir)?;
        Ok(Self {
            bank,
            pcm,
            player: BTreeMap::new(),
            landing: LandingAudio::default(),
            shop: ShopAudio::default(),
        })
    }
    pub fn source(&self) -> &CueBank {
        &self.bank
    }
    pub fn clips(&self) -> Arc<PreparedClips> {
        Arc::clone(&self.pcm)
    }
    pub fn foot_state(&self, actor: u64) -> Option<FootState> {
        Some(self.player.get(&actor)?.state)
    }

    /// For an actor entering one known lifecycle with a previously authenticated
    /// movement snapshot. Reusing an actor identity cannot reopen prior events.
    pub fn seed_actor(&mut self, actor: u64, state: FootState) -> Result<()> {
        if self.player.contains_key(&actor)
            || self.player.len() >= MAX_PLAYERS
            || state.surface >= self.bank.audio.surfaces.len()
            || !state.scrap_jiggle_delay.is_finite()
        {
            return Err("unsupported/reused original footstep actor seed".into());
        }
        self.player.insert(
            actor,
            PlayerEvents {
                state,
                last_step: None,
            },
        );
        Ok(())
    }

    /// Use a monotonically increasing marker from accepted original foot-contact
    /// events for this actor; retrying the same marker via another callback never
    /// draws or queues sound again. Failed input validation doesn't consume a marker.
    /// Source gain is the caller-observed movementAudio.volume, not master gain.
    pub fn footstep_event(
        &mut self,
        actor: u64,
        marker: u64,
        input: &FootInput,
        source_gain: f32,
    ) -> Result<StepDispatch> {
        if self
            .player
            .get(&actor)
            .and_then(|a| a.last_step)
            .is_some_and(|last| last >= marker)
        {
            return Ok(StepDispatch {
                status: StepStatus::DuplicateOrStale,
                original: None,
                command: None,
            });
        }
        if !self.player.contains_key(&actor) && self.player.len() >= MAX_PLAYERS {
            return Err("original footstep actor ledger full".into());
        }
        if !source_gain.is_finite() || !(0. ..=1.).contains(&source_gain) {
            return Err("unavailable original movementAudio source gain".into());
        }
        let mut state = self.foot_state(actor).unwrap_or_default();
        let original = footstep(&self.bank.audio, &mut state, input)?;
        let command = original
            .as_ref()
            .map(|s| self.pcm.prepare(&s.clip, s.pitch, source_gain * s.volume))
            .transpose()?;
        self.player.insert(
            actor,
            PlayerEvents {
                state,
                last_step: Some(marker),
            },
        );
        Ok(StepDispatch {
            status: if command.is_some() {
                StepStatus::Emitted
            } else {
                StepStatus::OriginalGateSilent
            },
            original,
            command,
        })
    }

    fn cue(&self, original: Cue) -> Result<CueDispatch> {
        let command = if original.available_locally {
            Some(self.pcm.prepare(
                &original.clip,
                original.pitch,
                original.source_volume * original.one_shot_volume,
            )?)
        } else {
            None
        };
        Ok(CueDispatch { original, command })
    }
    pub fn begin_landing(&mut self, visit: u64) -> bool {
        self.landing.begin(visit)
    }
    pub fn cancel_landing(&mut self, visit: u64) -> bool {
        self.landing.cancel(visit)
    }
    /// The actual original countdown callback, not every frame or a new timer.
    pub fn pre_door_open(
        &mut self,
        visit: u64,
        source_pitch: Option<f32>,
    ) -> Result<Option<CueDispatch>> {
        let c = self
            .landing
            .original_pre_open(&self.bank, visit, source_pitch)?;
        c.map(|c| self.cue(c)).transpose()
    }
    /// Use exactly the frame consumed by authenticated collision/render processing.
    pub fn door_frame(&mut self, frame: DoorFrameAudio<'_>) -> Result<Option<CueDispatch>> {
        let c = self.landing.from_door_frame(&self.bank, frame)?;
        c.map(|c| self.cue(c)).transpose()
    }
    pub fn terminal_node(
        &mut self,
        transition: u64,
        node: &str,
        pitch: Option<f32>,
    ) -> Result<ShopDispatch> {
        Ok(
            match self.shop.node_loaded(&self.bank, transition, node, pitch)? {
                NodeAudio::Silent => ShopDispatch::Silent,
                NodeAudio::Duplicate => ShopDispatch::Duplicate,
                NodeAudio::WaitForDelivery { transition, index } => {
                    ShopDispatch::WaitForDelivery { transition, index }
                }
                NodeAudio::Immediate { cue } => ShopDispatch::Immediate(self.cue(cue)?),
            },
        )
    }
    pub fn terminal_delivery(
        &mut self,
        transition: u64,
        index: i32,
        has_local_player: bool,
        pitch: Option<f32>,
    ) -> Result<Option<CueDispatch>> {
        let c = self
            .shop
            .deliver(&self.bank, transition, index, has_local_player, pitch)?;
        c.map(|c| self.cue(c)).transpose()
    }
    pub fn cancel_terminal_delivery(&mut self, transition: u64) -> bool {
        self.shop.cancel_delivery(transition)
    }
}
