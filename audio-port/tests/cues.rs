use lre_original_audio::{
    cues::{CueBank, CueKind, DoorFrameAudio, LandingAudio, NodeAudio, ShopAudio},
    pcm::Pcm,
};
use std::path::PathBuf;
fn load() -> (PathBuf, CueBank) {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("private");
    let b = CueBank::load(&dir).unwrap();
    (dir, b)
}
fn frame(b: &CueBank, visit: u64, t: f64, age: f32) -> DoorFrameAudio<'_> {
    DoorFrameAudio {
        visit,
        clip: &b.source.actuator.animation_clip,
        clip_seconds: t,
        actor_started_s: 0.,
        actor_now_s: age,
        source_pitch: None,
        random_pitch: None,
    }
}
#[test]
fn same_physical_door_frame_emits_only_once_after_original_early_guard() {
    let (_, b) = load();
    let mut d = LandingAudio::default();
    assert!(d.begin(7));
    assert!(!d.begin(7));
    let pre = d.original_pre_open(&b, 7, None).unwrap().unwrap();
    assert_eq!(pre.clip, "sharedassets3.assets:1594");
    assert_eq!(pre.kind, CueKind::LandingAlert);
    assert!(d.original_pre_open(&b, 7, None).unwrap().is_none());
    let at = b.source.actuator.animation_event_s;
    assert!(d
        .from_door_frame(&b, frame(&b, 7, 0., 10.))
        .unwrap()
        .is_none());
    assert!(d
        .from_door_frame(&b, frame(&b, 7, at - 0.000001, 10.))
        .unwrap()
        .is_none());
    let play = d
        .from_door_frame(&b, frame(&b, 7, at, 2.0))
        .unwrap()
        .unwrap();
    assert_eq!(play.clip, "sharedassets3.assets:1779");
    assert_eq!(play.kind, CueKind::DoorOpening);
    assert_eq!(play.source, pre.source);
    assert_eq!(play.walkie_volume, Some(1.0));
    assert!(d
        .from_door_frame(&b, frame(&b, 7, at, 28.))
        .unwrap()
        .is_none());
    assert!(d
        .from_door_frame(&b, frame(&b, 7, at / 2., 28.))
        .unwrap()
        .is_none());
    assert!(d
        .from_door_frame(&b, frame(&b, 7, 0.6, 28.))
        .unwrap()
        .is_none());
    assert!(d.begin(8));
    assert!(d
        .from_door_frame(&b, frame(&b, 8, at, 1.999999))
        .unwrap()
        .is_none());
    assert!(
        d.from_door_frame(&b, frame(&b, 8, 0.65, 7.0))
            .unwrap()
            .is_none(),
        "guarded source event must not retry later"
    );
    assert!(
        d.original_pre_open(&b, 8, None).unwrap().is_none(),
        "late stale coroutine callback cannot play alert after actuator"
    );
}
#[test]
fn canceled_or_reordered_landing_never_restarts_pending_cue() {
    let (_, b) = load();
    let mut d = LandingAudio::default();
    let at = b.source.actuator.animation_event_s;
    assert!(d.begin(3));
    assert!(d.cancel(3));
    assert!(!d.cancel(3));
    assert!(!d.begin(3));
    assert!(d
        .from_door_frame(&b, frame(&b, 3, at, 10.))
        .unwrap()
        .is_none());
    assert!(d.original_pre_open(&b, 3, None).unwrap().is_none());
    assert!(d.begin(4));
    let wrong = DoorFrameAudio {
        clip: "sharedassets3.assets:1273",
        ..frame(&b, 4, at, 9.)
    };
    assert!(d.from_door_frame(&b, wrong).unwrap().is_none());
    assert!(d.from_door_frame(&b, frame(&b, 4, f64::NAN, 9.)).is_err());
    assert!(d
        .from_door_frame(&b, frame(&b, 4, at, 9.))
        .unwrap()
        .is_some());
}
#[test]
fn shop_only_actual_result_node_requests_the_original_confirmation_clip() {
    let (_, b) = load();
    let mut t = ShopAudio::default();
    let prompt = "sharedassets3.assets:34815";
    let accepted = "sharedassets3.assets:34816";
    let insufficient = "sharedassets3.assets:34790";
    assert_eq!(
        t.node_loaded(&b, 10, prompt, None).unwrap(),
        NodeAudio::Silent
    );
    assert!(t.deliver(&b, 10, 0, true, None).unwrap().is_none());
    assert_eq!(
        t.node_loaded(&b, 11, accepted, None).unwrap(),
        NodeAudio::WaitForDelivery {
            transition: 11,
            index: 0
        }
    );
    assert_eq!(
        t.node_loaded(&b, 11, accepted, None).unwrap(),
        NodeAudio::Duplicate
    );
    assert!(t.deliver(&b, 11, 1, true, None).is_err());
    assert_eq!(
        t.node_loaded(&b, 12, insufficient, None).unwrap(),
        NodeAudio::WaitForDelivery {
            transition: 12,
            index: 1
        }
    );
    let fail = t.deliver(&b, 12, 1, true, None).unwrap().unwrap();
    assert_eq!(fail.clip, "sharedassets3.assets:1707");
    let ok = t.deliver(&b, 11, 0, true, Some(1.04)).unwrap().unwrap();
    assert_eq!(ok.clip, "sharedassets3.assets:1781");
    assert_eq!(ok.pitch, 1.04);
    assert_eq!(ok.kind, CueKind::TerminalSynced);
    assert!(t.deliver(&b, 11, 0, true, None).unwrap().is_none());
    t.node_loaded(&b, 13, accepted, None).unwrap();
    assert!(t.cancel_delivery(13));
    assert!(t.deliver(&b, 13, 0, true, None).unwrap().is_none());
    t.node_loaded(&b, 14, accepted, None).unwrap();
    assert!(t.deliver(&b, 14, 0, false, None).unwrap().is_none());
    assert!(t.deliver(&b, 14, 0, true, None).unwrap().is_none());
}
#[test]
fn no_fabricated_wav_for_unextracted_source_and_wav_check_for_four_new_assets() {
    let (dir, b) = load();
    for clip in b.source.waves.keys() {
        let p = Pcm::load(&b.audio, &dir, clip).unwrap();
        assert!(p.preview_levels(1., 1.).unwrap().1 > 0.005);
    }
    let creature = "sharedassets3.assets:34602";
    let mut t = ShopAudio::default();
    t.node_loaded(&b, 1, creature, None).unwrap();
    let beep = t.deliver(&b, 1, 2, true, None).unwrap().unwrap();
    assert_eq!(beep.clip, "sharedassets3.assets:1560");
    assert!(!beep.available_locally);
    assert!(Pcm::load(&b.audio, &dir, &beep.clip).is_err());
}
#[test]
fn bounded_pending_local_audio_ledger_preserves_out_of_order_deliveries() {
    let (_, b) = load();
    let mut t = ShopAudio::default();
    let node = "sharedassets3.assets:34816";
    for id in 1..=32 {
        assert!(matches!(
            t.node_loaded(&b, id, node, None).unwrap(),
            NodeAudio::WaitForDelivery { .. }
        ));
    }
    assert!(t.node_loaded(&b, 33, node, None).is_err());
    assert!(t.cancel_delivery(1));
    assert!(t.node_loaded(&b, 33, node, None).is_ok());
    assert!(t.deliver(&b, 33, 0, true, None).unwrap().is_some());
    assert!(t.deliver(&b, 2, 0, true, None).unwrap().is_some());
    assert_eq!(
        t.node_loaded(&b, 19, node, None).unwrap(),
        NodeAudio::Duplicate
    );
}
