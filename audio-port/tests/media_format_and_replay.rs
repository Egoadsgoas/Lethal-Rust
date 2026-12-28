use lre_original_audio::{
    event_stream::{Receiver, Sender},
    mixer::{Channels, Mixer, OutputSpec},
    pcm::Pcm,
    source_events::OriginalAudio,
};
use std::path::Path;

fn format(tag: u16, channels: u16, bits: u16, extensible: bool) -> Vec<u8> {
    let mut f = Vec::new();
    let align = channels * (bits / 8);
    f.extend_from_slice(&(if extensible { 0xfffe } else { tag }).to_le_bytes());
    f.extend_from_slice(&channels.to_le_bytes());
    f.extend_from_slice(&48000u32.to_le_bytes());
    f.extend_from_slice(&(48000u32 * u32::from(align)).to_le_bytes());
    f.extend_from_slice(&align.to_le_bytes());
    f.extend_from_slice(&bits.to_le_bytes());
    if extensible {
        f.extend_from_slice(&22u16.to_le_bytes());
        f.extend_from_slice(&bits.to_le_bytes());
        f.extend_from_slice(&(if channels == 1 { 4u32 } else { 3u32 }).to_le_bytes());
        f.extend_from_slice(&u32::from(tag).to_le_bytes());
        f.extend_from_slice(&[0, 0, 0x10, 0, 0x80, 0, 0, 0xaa, 0, 0x38, 0x9b, 0x71]);
    }
    f
}
fn riff(chunks: &[(&[u8; 4], &[u8])]) -> Vec<u8> {
    let mut b = b"RIFF\0\0\0\0WAVE".to_vec();
    for (tag, payload) in chunks {
        b.extend_from_slice(tag.as_slice());
        b.extend_from_slice(&(payload.len() as u32).to_le_bytes());
        b.extend_from_slice(payload);
        if payload.len() & 1 != 0 {
            b.push(0);
        }
    }
    set_length(&mut b);
    b
}
fn set_length(b: &mut [u8]) {
    let n = (b.len() - 8) as u32;
    b[4..8].copy_from_slice(&n.to_le_bytes());
}

#[test]
fn exact_pcm_and_float_decode_for_standard_and_extensible_files() {
    let integers = [-32768i16, -8192, 0, 16384, 32767, 1];
    for extended in [false, true] {
        for bits in [16, 24, 32] {
            let f = format(1, 2, bits, extended);
            let d: Vec<u8> = integers
                .iter()
                .flat_map(|&n| {
                    let shifted = i32::from(n) << (bits - 16);
                    shifted.to_le_bytes()[..usize::from(bits / 8)].to_vec()
                })
                .collect();
            let p =
                Pcm::decode(&riff(&[(b"fmt ", &f), (b"JUNK", &[0x76]), (b"data", &d)])).unwrap();
            assert_eq!((p.channels, p.rate), (2, 48000));
            assert_eq!(p.interleaved, integers);
        }
        let f = format(3, 1, 32, extended);
        let floats = [-5f32, -1., -0.5, 0., 0.5, 1., 5.];
        let d: Vec<_> = floats.into_iter().flat_map(f32::to_le_bytes).collect();
        let p = Pcm::decode(&riff(&[(b"fmt ", &f), (b"data", &d)])).unwrap();
        assert_eq!(
            p.interleaved,
            [-32768, -32768, -16384, 0, 16384, 32767, 32767]
        );
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert!(Pcm::decode(&riff(&[(b"fmt ", &f), (b"data", &bad.to_le_bytes())])).is_err());
        }
    }
}
#[test]
fn reject_ambiguous_trailing_and_inconsistent_headers() {
    let f = format(1, 1, 16, false);
    let d = [0u8, 1];
    let mut broken = vec![
        riff(&[(b"fmt ", &f), (b"data", &d), (b"fmt ", &f)]),
        riff(&[(b"fmt ", &f), (b"data", &d), (b"data", &d)]),
        riff(&[(b"fmt ", &f), (b"data", &d), (b"JUNK", &[1])]),
        riff(&[(b"fmt ", &f), (b"data", &d)]),
    ];
    broken[2].pop();
    set_length(&mut broken[2]);
    broken[3].extend_from_slice(b"ABC");
    set_length(&mut broken[3]);
    for field in [8, 12, 16, 18, 20, 34] {
        let mut bad = format(1, 1, 16, true);
        bad[field] ^= 0x40;
        broken.push(riff(&[(b"fmt ", &bad), (b"data", &d)]));
    }
    for (i, b) in broken.iter().enumerate() {
        assert!(Pcm::decode(b).is_err(), "case {i}");
    }
}

#[test]
fn real_clip_retransmission_produces_bit_identical_nonzero_pcm() {
    let source =
        OriginalAudio::load(&Path::new(env!("CARGO_MANIFEST_DIR")).join("private")).unwrap();
    let bank = source.clips();
    let id = source.source().source.synced[0].as_ref().unwrap();
    let clip = bank.sample(id).unwrap();
    let spec = OutputSpec {
        rate: clip.rate,
        channels: Channels::Stereo,
        voice_limit: 4,
    };
    let mut sender = Sender::new(67, 1).unwrap();
    let ev = sender.emit(42, "terminal.order.accepted", None).unwrap();
    let render = |deliveries: usize| {
        let mut receiver = Receiver::new(67).unwrap();
        let mut mixer = Mixer::new(bank.clone(), spec).unwrap();
        mixer.set_master(0.5).unwrap();
        let mut accepted = 0;
        for _ in 0..deliveries {
            if receiver.accept(&ev).unwrap() {
                accepted += 1;
                mixer.push(bank.prepare(id, 1., 1.).unwrap(), None).unwrap();
            }
        }
        let mut samples = vec![0i16; 2 * clip.interleaved.len() / usize::from(clip.channels)];
        let stats = mixer.render_i16(&mut samples).unwrap();
        assert_eq!(
            (accepted, stats.voices_finished, stats.clipped_samples),
            (1, 1, 0)
        );
        samples
    };
    let clean = render(1);
    let retried = render(12);
    assert_eq!(clean, retried);
    let nonzero = clean.iter().filter(|&&s| s != 0).count();
    let peak = clean.iter().map(|&s| i32::from(s).abs()).max().unwrap();
    assert!(nonzero > 0 && peak > 0);
    println!("private cue {id}, {} stereo frames, {nonzero} nonzero samples, peak {peak}, 12 deliveries = 1 waveform, no device",clean.len()/2);
}
#[cfg(windows)]
#[test]
fn matching_layout_does_not_override_sha256_on_windows() {
    use lre_original_audio::Manifest;
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("private");
    let mut m = Manifest::from_file(&dir.join("audio-manifest.json")).unwrap();
    let id = m.waves.keys().next().unwrap().clone();
    let original = Pcm::load(&m, &dir, &id).unwrap();
    let w = m.waves.get_mut(&id).unwrap();
    w.sha256.make_ascii_uppercase();
    assert_eq!(
        Pcm::load(&m, &dir, &id).unwrap().interleaved,
        original.interleaved
    );
    m.waves.get_mut(&id).unwrap().sha256 = "00".repeat(32);
    assert!(Pcm::load(&m, &dir, &id).unwrap_err().contains("SHA-256"));
    m.waves.get_mut(&id).unwrap().bytes = u64::MAX;
    assert!(Pcm::load(&m, &dir, &id).is_err());
}
