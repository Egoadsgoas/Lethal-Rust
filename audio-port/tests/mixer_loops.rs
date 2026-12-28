use lre_original_audio::{
    mixer::{Channels, LoopResult, Mixer, OutputSpec, PreparedClips, QueueResult},
    pcm::Pcm,
};
use std::sync::Arc;

fn bank(data: &[i16]) -> Arc<PreparedClips> {
    PreparedClips::from_pcm(vec![(
        "track".into(),
        Pcm {
            rate: 16000,
            channels: 1,
            interleaved: data.to_vec(),
        },
    )])
    .unwrap()
}
fn mix(bank: Arc<PreparedClips>, rate: u32, voice_limit: usize) -> Mixer {
    let mut m = Mixer::new(
        bank,
        OutputSpec {
            rate,
            channels: Channels::Mono,
            voice_limit,
        },
    )
    .unwrap();
    m.set_master(1.).unwrap();
    m
}

#[test]
fn scheduled_loop_is_idempotent_through_mute_and_stops_without_a_duplicate() {
    let b = bank(&[100, 200, 300, 400]);
    let play = || b.prepare("track", 1., 1.).unwrap();
    let mut m = mix(b.clone(), 16000, 2);
    assert!(m.start_loop(0, play(), None).is_err());
    assert_eq!(
        m.start_loop(11, play(), Some(3)).unwrap(),
        LoopResult::Started { effective_frame: 3 }
    );
    assert_eq!(
        m.start_loop(11, play(), Some(0)).unwrap(),
        LoopResult::AlreadyActive
    );
    let mut head = [-1i16; 6];
    m.render_i16(&mut head).unwrap();
    assert_eq!(head, [0, 0, 0, 100, 200, 300]);
    assert_eq!(m.active_voices(), 1);
    assert_eq!(
        m.start_loop(11, play(), None).unwrap(),
        LoopResult::AlreadyActive
    );
    m.set_master(0.).unwrap();
    let mut muted = [-1i16; 4];
    m.render_i16(&mut muted).unwrap();
    assert_eq!(muted, [0; 4]);
    m.set_master(1.).unwrap();
    let mut tail = [0i16; 3];
    m.render_i16(&mut tail).unwrap();
    assert_eq!(tail, [400, 100, 200]);
    assert!(m.stop_loop(11));
    assert!(!m.stop_loop(11));
    let mut silence = [1i16; 6];
    m.render_i16(&mut silence).unwrap();
    assert_eq!(silence, [0; 6]);
    assert_eq!(
        m.start_loop(11, play(), Some(1)).unwrap(),
        LoopResult::Started {
            effective_frame: 19
        }
    );
    assert_eq!(
        m.start_loop(22, play(), Some(25)).unwrap(),
        LoopResult::Started {
            effective_frame: 25
        }
    );
    assert!(m.stop_loop(22)); // cancellation before playback leaves the other loop alive
    let mut independent = [0i16; 9];
    m.render_i16(&mut independent).unwrap();
    assert_eq!(independent, [100, 200, 300, 400, 100, 200, 300, 400, 100]);
    m.clear();
    assert!(!m.stop_loop(11));
    assert_eq!(m.active_voices(), 0);
}

#[test]
fn short_loop_resamples_across_seam_like_interior_of_a_tiled_recording() {
    let source = [-18000, 13000, 9000, -2000, 11000, 15000];
    let b = bank(&source);
    let tiled = bank(&source.repeat(24));
    let mut m = mix(b.clone(), 32000, 1);
    let mut offline = mix(tiled.clone(), 32000, 1);
    m.start_loop(3, b.prepare("track", 1., 1.).unwrap(), None)
        .unwrap();
    offline
        .push(tiled.prepare("track", 1., 1.).unwrap(), None)
        .unwrap();
    let mut want = [0f32; 192];
    offline.render_f32(&mut want).unwrap();
    let mut got = [0f32; 96];
    for chunk in got.chunks_mut(7) {
        m.render_f32(chunk).unwrap();
    }
    assert!(got.iter().any(|x| x.abs() > 0.3));
    assert_eq!(got[..], want[60..156]); // reference interior, no FIR endpoint padding
    assert_eq!(m.active_voices(), 1);
}

#[test]
fn priority_and_foreign_commands_do_not_leave_ghost_loop_ids() {
    let b = bank(&[33]);
    let wrong = bank(&[99]);
    let mut m = mix(b.clone(), 8000, 1);
    let cmd = || b.prepare("track", 4., 1.).unwrap();
    assert_eq!(
        m.start_loop(4, cmd().priority(4), None).unwrap(),
        LoopResult::Started { effective_frame: 0 }
    );
    assert!(m
        .start_loop(4, wrong.prepare("track", 4., 1.).unwrap(), None)
        .is_err());
    assert_eq!(
        m.start_loop(5, cmd().priority(2), None).unwrap(),
        LoopResult::DroppedCapacity
    );
    assert!(!m.stop_loop(5));
    let mut held = [0i16; 30];
    m.render_i16(&mut held).unwrap();
    assert_eq!(held, [33; 30]);
    assert!(matches!(
        m.push(cmd().priority(5), None).unwrap(),
        QueueResult::Queued { .. }
    ));
    assert!(!m.stop_loop(4));
    let mut shot = [0i16; 2];
    let stats = m.render_i16(&mut shot).unwrap();
    assert_eq!(stats.voices_finished, 1);
    assert_eq!(shot, [33, 0]);
    assert_eq!(
        m.start_loop(4, cmd(), None).unwrap(),
        LoopResult::Started {
            effective_frame: 32
        }
    );
}
