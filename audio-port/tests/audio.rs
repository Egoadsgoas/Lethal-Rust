use lre_original_audio::{footstep, pcm::Pcm, FootInput, FootState, Gate, Ground, Manifest};
use std::path::PathBuf;
fn load() -> (PathBuf, Manifest) {
    let p = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("private");
    let m = Manifest::from_file(&p.join("audio-manifest.json")).unwrap();
    (p, m)
}
#[test]
fn prove_original_hangar_material_from_serialized_collider_on_selected_clips() {
    let (_, m) = load();
    assert_eq!(m.collider_tag("level3:4197"), Some("Aluminum"));
    assert_eq!(m.collider_tag("level3:4195"), Some("Catwalk"));
    let mut s = FootState::default();
    let in_ = FootInput {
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
            tag: Some(m.collider_tag("level3:4197").unwrap().into()),
            ..Default::default()
        },
        position: [3., 1., 0.],
        clip_draw: 0,
        pitch_draw: 1.04,
    };
    let mid = footstep(&m, &mut s, &in_).unwrap().unwrap();
    assert_eq!(s.surface, 3);
    assert_eq!(s.previous_clip, 1);
    assert_eq!(mid.clip, m.surfaces[3].clips[1]);
    assert_eq!(mid.volume, 0.6);
    assert_eq!(mid.noise.unwrap().id, 6);
}
#[test]
fn decode_and_measure_every_local_original_sample_without_playing_it() {
    let (dir, m) = load();
    assert_eq!(m.surfaces.len(), 14);
    assert_eq!(m.waves.len(), 69);
    for (id, source) in &m.waves {
        let pcm = Pcm::load(&m, &dir, id).unwrap_or_else(|e| panic!("{id}: {e}"));
        let (rate, peak) = pcm.preview_levels(1.0, 1.0).unwrap();
        assert_eq!(rate, source.sample_rate as f32);
        assert!((0.001..=1.0).contains(&peak), "{id} peak {peak}");
    }
}
#[test]
fn malformed_wave_is_never_playable() {
    for b in [&[][..], b"RIFF\0\0\0\0WAVE", b"NOT A WAVE"] {
        assert!(Pcm::decode(b).is_err());
    }
}
