//! Small muted PCM loader for this lane's bounded original exports. It never plays audio.
use crate::{Manifest, Result};
use std::io::Read;
use std::path::Path;
#[derive(Clone, Debug)]
pub struct Pcm {
    pub rate: u32,
    pub channels: u16,
    pub interleaved: Vec<i16>,
}
fn u16(x: &[u8]) -> u16 {
    u16::from_le_bytes(x[..2].try_into().unwrap())
}
fn u32(x: &[u8]) -> u32 {
    u32::from_le_bytes(x[..4].try_into().unwrap())
}
/// The project targets Windows 10/11. Validate the bytes actually read, once at
/// load (never on the mixer callback), using the OS SHA-256 implementation.
/// The digest proves consistency with the local manifest, not ownership or licensing.
#[cfg(windows)]
pub(crate) fn validate_wave_export(bytes: &[u8], expected: &str) -> Result<()> {
    #[link(name = "bcrypt")]
    extern "system" {
        fn BCryptHash(
            algorithm: *mut std::ffi::c_void,
            secret: *const u8,
            secret_len: u32,
            input: *const u8,
            input_len: u32,
            output: *mut u8,
            output_len: u32,
        ) -> i32;
    }
    let mut digest = [0u8; 32];
    let length = u32::try_from(bytes.len()).map_err(|_| "oversized WAV for hash")?;
    // Windows SDK bcrypt.h: BCRYPT_SHA256_ALG_HANDLE is the reserved pseudo-handle 0x41.
    // Buffers live across this synchronous call; it reads `length` bytes and writes 32 bytes.
    let rc = unsafe {
        BCryptHash(
            0x41usize as *mut std::ffi::c_void,
            std::ptr::null(),
            0,
            bytes.as_ptr(),
            length,
            digest.as_mut_ptr(),
            32,
        )
    };
    if rc < 0 {
        return Err(format!("Windows could not verify WAV digest ({rc:#x})"));
    }
    if expected.len() != 64
        || !expected
            .as_bytes()
            .chunks_exact(2)
            .zip(digest)
            .all(|(hex, v)| {
                let hi = (hex[0] as char).to_digit(16);
                let lo = (hex[1] as char).to_digit(16);
                hi.zip(lo)
                    .is_some_and(|(hi, lo)| ((hi << 4) | lo) == u32::from(v))
            })
    {
        return Err("WAV SHA-256 differs from local export manifest".into());
    }
    Ok(())
}
impl Pcm {
    pub fn load(db: &Manifest, dir: &Path, id: &str) -> Result<Self> {
        let mut b = Vec::new();
        let path = db.local_wave_path(dir, id)?;
        let wav = db.waves.get(id).ok_or("missing audio manifest row")?;
        if !(44..=4 * 1024 * 1024).contains(&wav.bytes) || wav.bits != 16 {
            return Err("unsupported original export size or precision".into());
        }
        std::fs::File::open(path)
            .map_err(|e| e.to_string())?
            .take(wav.bytes + 1)
            .read_to_end(&mut b)
            .map_err(|e| e.to_string())?;
        if b.len() as u64 != wav.bytes {
            return Err("wave size differs from original export manifest".into());
        }
        #[cfg(windows)]
        validate_wave_export(&b, &wav.sha256)?;
        let pcm = Self::decode_wave(&b, true)?;
        if pcm.rate != wav.sample_rate
            || pcm.channels != wav.channels
            || Some(pcm.interleaved.len())
                != wav.sample_frames.checked_mul(usize::from(wav.channels))
        {
            return Err("wave layout differs from original export".into());
        }
        Ok(pcm)
    }
    /// User media is intentionally limited to uncompressed RIFF/WAVE. All data is
    /// converted once, off the real-time thread, to the existing signed PCM16 bank.
    pub fn decode(b: &[u8]) -> Result<Self> {
        Self::decode_wave(b, false)
    }

    /// Longer, exact private source clips only. Never relax the 4 MiB limit for general profile entries.
    pub fn decode_pinned_source_pcm16(b:&[u8],sha:&str)->Result<Self>{
        if !(44..=8*1024*1024).contains(&b.len()){return Err("pinned WAV size".into())}
        #[cfg(windows)] {validate_wave_export(b,sha)?;Self::decode_wave(b,true)}
        #[cfg(not(windows))] {let _=sha;Err("no verified local source hash backend".into())}
    }
    fn decode_wave(b: &[u8], original_pcm16: bool) -> Result<Self> {
        if b.len() < 12
            || &b[..4] != b"RIFF"
            || &b[8..12] != b"WAVE"
            || (u32(&b[4..]) as u64 + 8) != b.len() as u64
        {
            return Err("invalid wave container".into());
        }
        let mut rest = &b[12..];
        let (mut fmt, mut data) = (None, None);
        while !rest.is_empty() {
            let h = rest.get(..8).ok_or("truncated wave chunk header")?;
            let n = u32(&h[4..]) as usize;
            let payload = &rest[8..];
            let v = payload.get(..n).ok_or("truncated wave chunk")?;
            match &h[..4] {
                b"fmt " if fmt.replace(v).is_some() => {
                    return Err("duplicate wave format chunk".into())
                }
                b"data" if data.replace(v).is_some() => {
                    return Err("duplicate wave data chunk".into())
                }
                _ => {}
            }
            let padded = n.checked_add(n & 1).ok_or("wave chunk size overflow")?;
            rest = payload.get(padded..).ok_or("missing wave chunk padding")?;
        }
        let f = fmt.ok_or("no format chunk")?;
        let dat = data.ok_or("no data chunk")?;
        if f.len() < 16
            || f.len() == 17
            || (f.len() >= 18 && f.len() != 18 + usize::from(u16(&f[16..])))
        {
            return Err("invalid wave format chunk length".into());
        }
        let (mut tag, c, r, bits) = (u16(f), u16(&f[2..]), u32(&f[4..]), u16(&f[14..]));
        if tag == 0xfffe {
            // WAVEFORMATEXTENSIBLE: validate the entire subformat GUID, not just its tag.
            if f.len() < 40
                || u16(&f[18..]) != bits
                || f[26..40] != [0, 0, 0, 0, 0x10, 0, 0x80, 0, 0, 0xaa, 0, 0x38, 0x9b, 0x71]
            {
                return Err("unsupported extensible wave subformat or sample precision".into());
            }
            if !matches!((c, u32(&f[20..])), (1, 0 | 4) | (2, 0 | 3)) {
                return Err("unsupported wave speaker layout".into());
            }
            tag = u16(&f[24..]);
        }
        if !matches!((tag, bits), (1, 16 | 24 | 32) | (3, 32)) {
            return Err("expected PCM16/24/32 or float32 WAV".into());
        }
        if original_pcm16 && (tag != 1 || bits != 16) {
            return Err("wave encoding differs from original PCM16 export".into());
        }
        let width = usize::from(bits / 8);
        let block = width * usize::from(c);
        if !matches!(c, 1 | 2)
            || !(8000..=192_000).contains(&r)
            || block != usize::from(u16(&f[12..]))
            || u32(&f[8..]) != r * block as u32
            || dat.is_empty()
            || dat.len() % block != 0
        {
            return Err("invalid PCM layout or byte rate".into());
        }
        let samples = dat.len() / width;
        if samples > 64 * 1024 * 1024 / 2 {
            return Err("decoded wave exceeds 64 MiB PCM limit".into());
        }
        let mut interleaved = Vec::with_capacity(samples);
        for v in dat.chunks_exact(width) {
            interleaved.push(if tag == 3 {
                let x = f32::from_le_bytes(v.try_into().unwrap());
                if !x.is_finite() {
                    return Err("non-finite float audio sample".into());
                }
                (x.clamp(-1., 1.) * 32768.).round_ties_even() as i16
            } else {
                // Signed integer little-endian: take the most significant 16 bits.
                i16::from_le_bytes([v[width - 2], v[width - 1]])
            });
        }
        Ok(Self {
            rate: r,
            channels: c,
            interleaved,
        })
    }
    /// Effective source sample-rate multiplier and per-frame peak, without resampling or playback.
    pub fn preview_levels(&self, pitch: f32, gain: f32) -> Result<(f32, f32)> {
        if !pitch.is_finite() || pitch <= 0. || !gain.is_finite() || gain < 0. {
            return Err("invalid audio intent multipliers".into());
        }
        let peak = self
            .interleaved
            .iter()
            .map(|x| (*x as i32).abs())
            .max()
            .unwrap_or(0) as f32
            / 32768.;
        Ok((self.rate as f32 * pitch, peak * gain))
    }
}
