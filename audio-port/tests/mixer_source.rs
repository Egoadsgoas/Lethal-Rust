use lre_original_audio::{
    cues::{CueKind, DoorFrameAudio},
    mixer::{Channels, Mixer, OutputSpec, QueueResult},
    source_events::{OriginalAudio, ShopDispatch, StepStatus},
    FootInput, Gate, Ground,
};
use std::path::PathBuf;
fn load() -> OriginalAudio {
    OriginalAudio::load(&PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("private")).unwrap()
}
fn output(rate: u32, voice_limit: usize) -> OutputSpec {
    OutputSpec {
        rate,
        channels: Channels::Stereo,
        voice_limit,
    }
}
fn step(tag: String) -> FootInput {
    FootInput {
        gate: Gate::Local,
        owner: true,
        testing: false,
        controlled: true,
        climbing: false,
        special_animation: false,
        sprint_flag: false,
        animator_sprinting: false,
        owner_slip: 0.,
        remote_slip: 0.,
        holding: false,
        in_ship_room: true,
        doors_closed: true,
        ground: Ground {
            hit: true,
            tag: Some(tag),
            in_ship_phase: true,
            ..Default::default()
        },
        position: [1., 2., 3.],
        clip_draw: 2,
        pitch_draw: 1.,
    }
}
#[test]
fn actual_foot_material_event_retries_neither_rng_nor_original_pcm() {
    let mut source = load();
    let bank = source.clips();
    assert_eq!(bank.len(), 73);
    assert!(bank.decoded_bytes() < 64 * 1024 * 1024);
    let tag = source
        .source()
        .audio
        .collider_tag("level3:4197")
        .unwrap()
        .to_owned();
    assert_eq!(tag, "Aluminum");
    let mut input = step(tag);
    let one = source.footstep_event(4, 17, &input, 0.72).unwrap();
    assert_eq!(one.status, StepStatus::Emitted);
    let copy = one.original.unwrap();
    assert_eq!(copy.index, 2);
    assert_eq!(copy.volume, 0.6);
    assert_eq!(copy.noise.as_ref().unwrap().id, 6);
    assert_eq!(copy.walkie_volume, Some(0.6));
    let state = source.foot_state(4).unwrap();
    assert_eq!(state.surface, 3);
    let command = one.command.unwrap();
    assert_eq!(command.gain(), 0.72 * 0.6);
    // Retry through a different animation receiver with different source draw:
    // neither source state nor buffer gets a second event.
    input.clip_draw = 0;
    input.gate = Gate::JustSound;
    assert_eq!(
        source.footstep_event(4, 17, &input, 0.72).unwrap().status,
        StepStatus::DuplicateOrStale
    );
    assert_eq!(
        source.footstep_event(4, 16, &input, 0.72).unwrap().status,
        StepStatus::DuplicateOrStale
    );
    assert_eq!(source.foot_state(4).unwrap(), state);
    input.gate = Gate::Local;
    input.climbing = true;
    let silent = source.footstep_event(4, 18, &input, 0.72).unwrap();
    assert_eq!(silent.status, StepStatus::OriginalGateSilent);
    assert!(silent.original.is_none() && silent.command.is_none());
    input.climbing = false;
    assert_eq!(
        source.footstep_event(4, 18, &input, 0.72).unwrap().status,
        StepStatus::DuplicateOrStale
    );
    assert!(source.footstep_event(4, 19, &input, f32::NAN).is_err());
    let next = source.footstep_event(4, 19, &input, 0.72).unwrap();
    assert_eq!(next.status, StepStatus::Emitted);
    let p = bank.sample(&copy.clip).unwrap();
    assert_eq!(p.channels, 2);
    let mut mix = Mixer::new(source.clips(), output(p.rate, 2)).unwrap();
    let gain = command.gain();
    mix.set_master(1.).unwrap();
    assert_eq!(
        mix.push(command, Some(9)).unwrap(),
        QueueResult::Queued { effective_frame: 9 }
    );
    let mut out = vec![7f32; 18 + p.interleaved.len() + 16];
    let r = mix.render_f32(&mut out).unwrap();
    assert_eq!(r.clipped_samples, 0);
    assert!(out[..18].iter().all(|&x| x == 0.));
    assert!(out[18 + p.interleaved.len()..].iter().all(|&x| x == 0.));
    assert!(out[18..18 + p.interleaved.len()].iter().any(|&v| v != 0.));
    assert!(out[18..18 + p.interleaved.len()]
        .iter()
        .zip(&p.interleaved)
        .all(|(&x, &q)| x == (f64::from(q) / 32768. * f64::from(gain)) as f32));
    println!(
        "Actual aluminum footstep {}: {} frames, 73 original clips preloaded, {} PCM bytes",
        copy.clip,
        p.interleaved.len() / 2,
        bank.decoded_bytes()
    );
}
#[test]
fn real_actual_landed_frame_and_delivered_purchase_are_single_one_shots() {
    let mut source = load();
    let bank = source.clips();
    assert!(source.begin_landing(32));
    assert!(!source.begin_landing(32));
    let pre = source.pre_door_open(32, None).unwrap().unwrap();
    assert_eq!(pre.original.kind, CueKind::LandingAlert);
    assert_eq!(pre.original.clip, "sharedassets3.assets:1594");
    assert!(source.pre_door_open(32, None).unwrap().is_none());
    let clip = source.source().source.actuator.animation_clip.clone();
    let at = source.source().source.actuator.animation_event_s;
    let f = DoorFrameAudio {
        visit: 32,
        clip: &clip,
        clip_seconds: at,
        actor_started_s: 0.,
        actor_now_s: 2.0,
        source_pitch: None,
        random_pitch: None,
    };
    assert!(source
        .door_frame(DoorFrameAudio {
            clip_seconds: 0.,
            ..f
        })
        .unwrap()
        .is_none());
    let door = source.door_frame(f).unwrap().unwrap();
    assert_eq!(door.original.clip, "sharedassets3.assets:1779");
    assert_eq!(door.original.kind, CueKind::DoorOpening);
    assert!(source.door_frame(f).unwrap().is_none());
    assert!(source.begin_landing(33));
    assert!(source.cancel_landing(33));
    assert!(source.pre_door_open(33, None).unwrap().is_none());
    assert!(source
        .door_frame(DoorFrameAudio { visit: 33, ..f })
        .unwrap()
        .is_none());
    let prompt = "sharedassets3.assets:34815";
    let success = "sharedassets3.assets:34816";
    let denied = "sharedassets3.assets:34790";
    assert!(matches!(
        source.terminal_node(4, prompt, None).unwrap(),
        ShopDispatch::Silent
    ));
    assert!(source
        .terminal_delivery(4, 0, true, None)
        .unwrap()
        .is_none());
    assert!(matches!(
        source.terminal_node(5, success, None).unwrap(),
        ShopDispatch::WaitForDelivery {
            transition: 5,
            index: 0
        }
    ));
    assert!(matches!(
        source.terminal_node(5, success, None).unwrap(),
        ShopDispatch::Duplicate
    ));
    assert!(source.terminal_delivery(5, 1, true, None).is_err());
    let ok = source.terminal_delivery(5, 0, true, None).unwrap().unwrap();
    assert_eq!(ok.original.kind, CueKind::TerminalSynced);
    assert_eq!(ok.original.clip, "sharedassets3.assets:1781");
    assert!(source
        .terminal_delivery(5, 0, true, None)
        .unwrap()
        .is_none());
    assert!(matches!(
        source.terminal_node(6, denied, None).unwrap(),
        ShopDispatch::WaitForDelivery {
            transition: 6,
            index: 1
        }
    ));
    let refused = source.terminal_delivery(6, 1, true, None).unwrap().unwrap();
    assert_eq!(refused.original.clip, "sharedassets3.assets:1707");
    assert!(matches!(
        source.terminal_node(7, success, None).unwrap(),
        ShopDispatch::WaitForDelivery {
            transition: 7,
            index: 0
        }
    ));
    assert!(source.cancel_terminal_delivery(7));
    assert!(source
        .terminal_delivery(7, 0, true, None)
        .unwrap()
        .is_none());
    assert!(matches!(
        source.terminal_node(8, prompt, None).unwrap(),
        ShopDispatch::Silent
    ));
    // Original clip known but deliberately unexported: keep legible outcome, no fake clip.
    assert!(matches!(
        source
            .terminal_node(9, "sharedassets3.assets:34602", None)
            .unwrap(),
        ShopDispatch::WaitForDelivery {
            transition: 9,
            index: 2
        }
    ));
    let other = source.terminal_delivery(9, 2, true, None).unwrap().unwrap();
    assert_eq!(other.original.clip, "sharedassets3.assets:1560");
    assert!(other.command.is_none());
    assert_eq!(
        pre.command.as_ref().unwrap().gain(),
        source.source().source.alert.source.source_volume
    );
    assert_eq!(
        door.command.as_ref().unwrap().gain(),
        source.source().source.actuator.source.source_volume
    );
    for q in [&ok, &refused] {
        assert_eq!(
            q.command.as_ref().unwrap().gain(),
            source.source().source.terminal_source.source_volume
        );
    }
    let mut mix = Mixer::new(source.clips(), output(44_100, 4)).unwrap();
    mix.set_master(0.55).unwrap();
    for q in [pre, door, ok, refused] {
        let p = bank.sample(&q.original.clip).unwrap();
        assert_eq!(p.rate, 48_000);
        let sample_count = p.interleaved.len();
        mix.push(q.command.unwrap(), None).unwrap();
        let mut out = vec![0f32; sample_count + 16];
        let r = mix.render_f32(&mut out).unwrap();
        assert_eq!(r.voices_finished, 1);
        assert!(out.iter().all(|v| v.is_finite() && v.abs() <= 1.));
        assert!(out.iter().any(|v| v.abs() > 0.005), "{}", q.original.clip);
        assert!(
            out[2 * ((sample_count / 2) as f64 * 44100. / 48000.).ceil() as usize..]
                .iter()
                .all(|&x| x == 0.)
        );
    }
}
