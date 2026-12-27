//! The music visualizer: the bars of a song's spectrum at the second it is
//! playing. ffmpeg decodes the file once (mono, low rate); every frame takes a
//! short window around the player's position and measures a few frequencies
//! with Goertzel, which is cheap enough to do thirty times a second.

use std::f32::consts::PI;
use std::io::Read;
use std::path::Path;
use std::process::{Command, Stdio};

/// Samples a second: enough for everything up to 5 kHz, which is where the beat is.
pub const RATE: u32 = 11_025;
/// What is decoded at most: half an hour.
const MAX_SECONDS: u32 = 1800;
/// The window measured each frame (about 93 ms).
const WINDOW: usize = 1024;

pub struct Pcm {
    pub samples: Vec<i16>,
}

/// The audio of `path` as mono samples, or `None` without ffmpeg or audio.
pub fn decode(path: &Path) -> Option<Pcm> {
    let mut child = Command::new("ffmpeg")
        .args(["-v", "error", "-i"])
        .arg(path)
        .args(["-vn", "-ac", "1", "-ar", &RATE.to_string(), "-t", &MAX_SECONDS.to_string(), "-f", "s16le", "-"])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .stdout(Stdio::piped())
        .spawn()
        .ok()?;
    let mut bytes = Vec::new();
    child.stdout.take()?.read_to_end(&mut bytes).ok()?;
    let _ = child.wait();
    let samples: Vec<i16> = bytes.as_chunks::<2>().0.iter().map(|b| i16::from_le_bytes([b[0], b[1]])).collect();
    (!samples.is_empty()).then_some(Pcm { samples })
}

/// How strong each of `n` frequencies (60 Hz to 5 kHz, spread evenly on a
/// log scale) is around `position` seconds, from 0 to 1.
pub fn bands(pcm: &Pcm, position: f64, n: usize) -> Vec<f32> {
    if n == 0 {
        return Vec::new();
    }
    let center = (position.max(0.0) * f64::from(RATE)) as usize;
    let start = center.saturating_sub(WINDOW / 2).min(pcm.samples.len().saturating_sub(1));
    let end = (start + WINDOW).min(pcm.samples.len());
    let window: Vec<f32> = pcm.samples[start..end]
        .iter()
        .enumerate()
        .map(|(i, s)| {
            let hann = 0.5 - 0.5 * (2.0 * PI * i as f32 / WINDOW as f32).cos();
            f32::from(*s) / 32768.0 * hann
        })
        .collect();
    // Band `k` covers the frequencies between its neighbours' midpoints; a few
    // are measured in each, and the strongest counts.
    let (low, high) = (60.0f32, 5000.0f32);
    let edge = |x: f32| low * (high / low).powf(x);
    let measure = |freq: f32| {
        let coeff = 2.0 * (2.0 * PI * freq / RATE as f32).cos();
        let (mut s1, mut s2) = (0.0f32, 0.0f32);
        for x in &window {
            let s = x + coeff * s1 - s2;
            s2 = s1;
            s1 = s;
        }
        let power = s1 * s1 + s2 * s2 - coeff * s1 * s2;
        // A full-scale sine under the Hann window reads about WINDOW / 4.
        power.max(0.0).sqrt() / (WINDOW as f32 / 4.0)
    };
    (0..n)
        .map(|k| {
            let t = if n == 1 { 0.0 } else { k as f32 / (n - 1) as f32 };
            let step = 1.0 / n.max(2) as f32;
            let (from, to) = (edge((t - step / 2.0).max(0.0)), edge((t + step / 2.0).min(1.0)));
            let magnitude =
                (0..4).map(|i| measure(from + (to - from) * i as f32 / 3.0)).fold(0.0f32, f32::max);
            let db = 20.0 * (magnitude + 1e-6).log10();
            // The highs are weaker in music: a gentle tilt keeps the bars level.
            (((db + 62.0) / 58.0) + t * 0.12).clamp(0.0, 1.0)
        })
        .collect()
}

/// The bars as they fall: each takes the new value if higher, else drops a bit.
pub fn smooth(old: &[f32], new: &[f32]) -> Vec<f32> {
    new.iter().enumerate().map(|(i, v)| v.max(old.get(i).copied().unwrap_or(0.0) * 0.82)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sine(freq: f32, seconds: f32) -> Pcm {
        let samples = (0..(RATE as f32 * seconds) as usize)
            .map(|i| ((2.0 * PI * freq * i as f32 / RATE as f32).sin() * 20000.0) as i16)
            .collect();
        Pcm { samples }
    }

    #[test]
    fn a_tone_lights_the_band_nearest_to_it() {
        let bars = bands(&sine(440.0, 2.0), 1.0, 24);
        let loudest = bars.iter().enumerate().max_by(|a, b| a.1.total_cmp(b.1)).unwrap().0;
        // 440 Hz on a log scale from 60 to 5000 Hz.
        let expected = ((440.0f32 / 60.0).ln() / (5000.0f32 / 60.0).ln() * 23.0).round() as usize;
        assert!(loudest.abs_diff(expected) <= 1, "{loudest} vs {expected}: {bars:?}");
        assert!(bars[loudest] > 0.7, "{bars:?}");
        assert!(bars[23] < 0.3, "the top stays quiet: {bars:?}");
    }

    #[test]
    fn silence_and_the_end_of_the_song_give_flat_bars() {
        let quiet = Pcm { samples: vec![0; 5000] };
        assert!(bands(&quiet, 0.2, 16).iter().all(|b| *b < 0.1));
        // Past the end: no panic, nothing loud.
        assert!(bands(&sine(440.0, 1.0), 99.0, 16).len() == 16);
        assert!(bands(&quiet, 0.0, 0).is_empty());
    }

    #[test]
    fn bars_fall_slowly_and_rise_at_once() {
        let down = smooth(&[1.0, 0.0], &[0.0, 0.5]);
        assert!((down[0] - 0.82).abs() < 1e-6 && (down[1] - 0.5).abs() < 1e-6);
    }
}
