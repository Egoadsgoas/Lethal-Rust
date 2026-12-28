//! An opt-in device sink. Hidden QA always renders into memory instead.
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use std::sync::{
    Arc,
    atomic::{AtomicBool, AtomicU64, Ordering},
    mpsc::{self, SyncSender},
};

pub const HZ: u32 = 48_000;
pub type Block = [f32; (HZ as usize / 60) * 2];

pub struct Device {
    _stream: cpal::Stream,
    queue: SyncSender<(u64,Block)>,
    epoch:Arc<AtomicU64>,
    failed: Arc<AtomicBool>,
}

impl Device {
    pub fn open() -> Result<Self, String> {
        let device = cpal::default_host()
            .default_output_device()
            .ok_or("no output device")?;
        let config = device
            .supported_output_configs()
            .map_err(|e| e.to_string())?
            .find(|c| {
                c.channels() == 2
                    && c.sample_format() == cpal::SampleFormat::F32
                    && c.min_sample_rate().0 <= HZ
                    && c.max_sample_rate().0 >= HZ
            })
            .ok_or("no stereo f32 48 kHz output")?
            .with_sample_rate(cpal::SampleRate(HZ))
            .config();
        let (queue, rx) = mpsc::sync_channel::<(u64,Block)>(4);
        let mut current: Block = [0.; 1600];
        let mut offset = current.len();
        let epoch=Arc::new(AtomicU64::new(0));
        let output_epoch=epoch.clone();
        let mut current_epoch=0u64;
        let failed = Arc::new(AtomicBool::new(false));
        let flag = failed.clone();
        let stream = device
            .build_output_stream(
                &config,
                move |samples: &mut [f32], _| {
                    let mut active_epoch=output_epoch.load(Ordering::Acquire);
                    let mut write=0;
                    while write<samples.len(){
                        if current_epoch!=active_epoch {offset=current.len();}
                        if offset==current.len(){
                            // Bounded channel; stale blocks after leaving menu are dropped.
                            let next=rx.try_iter().take(4).find(|(e,_)|*e==active_epoch);
                            let Some((generation,block))=next else{samples[write..].fill(0.);break};
                            current=block;current_epoch=generation;offset=0;
                        }
                        let count=(samples.len()-write).min(current.len()-offset);
                        samples[write..write+count].copy_from_slice(&current[offset..offset+count]);
                        write+=count;offset+=count;
                        active_epoch=output_epoch.load(Ordering::Acquire);
                    }
                },
                move |_| flag.store(true, Ordering::Relaxed),
                None,
            )
            .map_err(|e| e.to_string())?;
        stream.play().map_err(|e| e.to_string())?;
        Ok(Self {
            _stream: stream,
            queue,
            epoch,
            failed,
        })
    }
    pub fn discard_queued(&self){self.epoch.fetch_add(1,Ordering::AcqRel);}
    pub fn send(&self, block: Block) -> bool {
        !self.failed.load(Ordering::Relaxed) && self.queue.try_send((self.epoch.load(Ordering::Acquire),block)).is_ok()
    }
}
