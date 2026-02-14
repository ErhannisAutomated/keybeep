use std::f64::consts::PI;

use crate::encoding;

/// Fade-in / fade-out duration in milliseconds, applied to each tone
/// to prevent audible clicks at tone boundaries.
const FADE_MS: u32 = 5;

/// Generate 16-bit PCM audio samples encoding a sequence of bytes.
///
/// Each byte becomes a short chord of three sine waves (low, mid, high)
/// followed by a silent gap.
pub fn generate_audio(
    data: &[u8],
    sample_rate: u32,
    tone_ms: u32,
    gap_ms: u32,
    volume: f32,
) -> Vec<i16> {
    let tone_samples = ms_to_samples(sample_rate, tone_ms);
    let gap_samples = ms_to_samples(sample_rate, gap_ms);
    let fade_samples = ms_to_samples(sample_rate, FADE_MS);

    let total = data.len() * (tone_samples + gap_samples);
    let mut out = Vec::with_capacity(total);

    for &byte in data {
        let (f_lo, f_mid, f_hi) = encoding::byte_to_freqs(byte);
        generate_tone(
            &mut out,
            sample_rate,
            tone_samples,
            fade_samples,
            f_lo,
            f_mid,
            f_hi,
            volume,
        );
        // Silent gap between tones
        out.resize(out.len() + gap_samples, 0);
    }

    out
}

/// Synthesize a single three-frequency tone and append samples to `out`.
fn generate_tone(
    out: &mut Vec<i16>,
    sample_rate: u32,
    tone_samples: usize,
    fade_samples: usize,
    f1: f64,
    f2: f64,
    f3: f64,
    volume: f32,
) {
    let sr = sample_rate as f64;
    let two_pi = 2.0 * PI;
    let vol = volume as f64;

    for i in 0..tone_samples {
        let t = i as f64 / sr;

        // Sum three sine waves
        let sample =
            (two_pi * f1 * t).sin() + (two_pi * f2 * t).sin() + (two_pi * f3 * t).sin();

        // Normalize: peak of 3 summed unit-amplitude sines is 3.0
        let sample = sample / 3.0;

        // Smooth envelope to avoid clicks
        let envelope = if i < fade_samples {
            i as f64 / fade_samples as f64
        } else if i >= tone_samples - fade_samples {
            (tone_samples - 1 - i) as f64 / fade_samples as f64
        } else {
            1.0
        };

        let value = (sample * envelope * vol * f64::from(i16::MAX)) as i16;
        out.push(value);
    }
}

fn ms_to_samples(sample_rate: u32, ms: u32) -> usize {
    (sample_rate as usize * ms as usize) / 1000
}
