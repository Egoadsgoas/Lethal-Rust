use lre_original_audio::{
    mixer::{Channels, Mixer, OutputSpec, PreparedClips, QueueResult},
    pcm::Pcm,
};
use std::sync::Arc;

fn setup(input_rate: u32, output_rate: u32, samples: Vec<i16>) -> (Arc<PreparedClips>, Mixer) {
    let bank = PreparedClips::from_pcm(vec![(
        "test".into(),
        Pcm {
            rate: input_rate,
            channels: 1,
            interleaved: samples,
        },
    )])
    .unwrap();
    let mut mixer = Mixer::new(
        bank.clone(),
        OutputSpec {
            rate: output_rate,
            channels: Channels::Mono,
            voice_limit: 1,
        },
    )
    .unwrap();
    mixer.set_master(1.).unwrap();
    (bank, mixer)
}

#[test]
fn exact_rate_boundaries_finish_on_time_and_free_the_slot() {
    for (input_rate, output_rate, input_frames, expected) in [
        (8_000, 48_000, 1, 6),
        (16_000, 48_000, 2, 6),
        (44_100, 48_000, 294, 320),
        (48_000, 44_100, 160, 147),
        (44_100, 48_000, 44_100, 48_000),
        (48_000, 44_100, 161, 148), // a partial last frame must still play
    ] {
        let (bank, mut mixer) = setup(input_rate, output_rate, vec![8192; input_frames]);
        let cmd = || bank.prepare("test", 1., 1.).unwrap();
        mixer.push(cmd(), Some(3)).unwrap();
        let mut out = vec![0i16; expected + 3];
        let mut finished = 0;
        for block in out.chunks_mut(127) {
            finished += mixer.render_i16(block).unwrap().voices_finished;
        }
        assert_eq!(&out[..3], &[0; 3]);
        assert!(out[3..].iter().all(|&x| x == 8192));
        assert_eq!(
            finished, 1,
            "{input_frames} frames, {input_rate} -> {output_rate}"
        );
        assert_eq!(mixer.active_voices(), 0);
        assert_eq!(
            mixer.push(cmd(), None).unwrap(),
            QueueResult::Queued {
                effective_frame: (expected + 3) as u64
            }
        );
    }
}

#[test]
fn returning_to_unity_speed_keeps_fractional_phase_across_seams() {
    let samples = vec![0, 3000, 13000, -24000, 15000, 900, -3200];
    let (bank, mut mixer) = setup(48_000, 48_000, samples.clone());
    let (reference_bank, mut reference) = setup(48_000, 48_000, samples);
    let cmd = |pitch| {
        bank.prepare("test", pitch, 1.)
            .unwrap()
            .moving_linear(7, None, [0.; 3], [1., 0., 0.], 1., 2.)
            .unwrap()
    };
    mixer.start_loop(7, cmd(0.5), None).unwrap();
    reference
        .start_loop(7, reference_bank.prepare("test", 0.5, 1.).unwrap(), None)
        .unwrap();
    // One half-speed frame leaves the playhead halfway between source frames.
    // The subsequent unity-speed samples must match every odd sample at half speed.
    let mut slow = [0f32; 87];
    reference.render_f32(&mut slow).unwrap();
    mixer.render_f32(&mut [0.]).unwrap();
    let mut out = [0f32; 43];
    for block in out.chunks_mut(9) {
        assert!(mixer.retune_loop(cmd(1.)).unwrap());
        mixer.render_f32(block).unwrap();
    }
    assert!(slow[1].abs() > 0.001);
    for (i, sample) in out.iter().enumerate() {
        assert_eq!(*sample, slow[2 * i + 1], "frame {i}");
    }
}
