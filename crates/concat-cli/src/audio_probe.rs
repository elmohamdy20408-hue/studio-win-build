// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Jareer Abdullah

//! Measuring a sound package: a known signal through its FFmpeg chain.
//!
//! A sound package is a filter, and what a filter does is change the level of
//! what passes through it. So the check is a measurement rather than a
//! picture: three tones held together for two seconds, run through the chain
//! the app would run, and each tone's level compared with the same tone with
//! no chain at all. What the package pins is that difference, in decibels.

use std::collections::BTreeMap;
use std::path::Path;

use concat_effects::Package;
use concat_media::samples::{AudioDecoder, AudioOptions, SampleFormat};

/// The rate the test sound is made and measured at.
const RATE: u32 = 48_000;
/// How long it is.
const SECONDS: f64 = 2.0;
/// The three tones: one the bass knob moves, one the presence knob moves,
/// and one only the top end and the noise gates touch.
pub const TONES: [f64; 3] = [100.0, 1_000.0, 8_000.0];
/// What each tone is at in the signal before any chain. Well under full
/// scale, so a lift has room before anything clips.
const LEVELS: [f64; 3] = [0.1, 0.2, 0.05];

/// The test sound: three tones at once, from silence to silence.
fn signal() -> Vec<f32> {
    let count = (RATE as f64 * SECONDS) as usize;
    (0..count)
        .map(|n| {
            let t = n as f64 / f64::from(RATE);
            TONES
                .iter()
                .zip(LEVELS)
                .map(|(hz, level)| level * (std::f64::consts::TAU * hz * t).sin())
                .sum::<f64>() as f32
        })
        .collect()
}

/// Writes `samples` as a mono 16-bit PCM file, which every decoder reads.
fn write_wav(path: &Path, samples: &[f32]) -> Result<(), String> {
    let data: Vec<u8> = samples
        .iter()
        .flat_map(|sample| {
            let value = (sample.clamp(-1.0, 1.0) * 32_767.0).round() as i16;
            value.to_le_bytes()
        })
        .collect();
    let mut file = Vec::with_capacity(44 + data.len());
    let byte_rate = RATE * 2;
    file.extend_from_slice(b"RIFF");
    file.extend_from_slice(&(36 + data.len() as u32).to_le_bytes());
    file.extend_from_slice(b"WAVEfmt ");
    file.extend_from_slice(&16u32.to_le_bytes());
    file.extend_from_slice(&1u16.to_le_bytes()); // PCM
    file.extend_from_slice(&1u16.to_le_bytes()); // mono
    file.extend_from_slice(&RATE.to_le_bytes());
    file.extend_from_slice(&byte_rate.to_le_bytes());
    file.extend_from_slice(&2u16.to_le_bytes()); // block align
    file.extend_from_slice(&16u16.to_le_bytes()); // bits
    file.extend_from_slice(b"data");
    file.extend_from_slice(&(data.len() as u32).to_le_bytes());
    file.extend_from_slice(&data);
    std::fs::write(path, file).map_err(|error| format!("could not write {}: {error}", path.display()))
}

/// The sound at `path` read through `chain`, or as it is when there is none.
fn through(path: &Path, chain: Option<&str>) -> Result<Vec<f32>, String> {
    let mut reader = AudioDecoder::open(
        path,
        &AudioOptions {
            start: None,
            duration: None,
            filters: chain.map(str::to_owned).into_iter().collect(),
            rate: RATE,
            channels: 1,
            format: SampleFormat::F32,
            stream: None,
        },
    )
    .map_err(|error| format!("could not read {}: {error}", path.display()))?;
    reader
        .collect_f32()
        .map_err(|error| format!("could not read {}: {error}", path.display()))
}

/// The level of one tone in `samples`, as an amplitude: the Goertzel
/// algorithm, which is one pass and one frequency rather than a transform of
/// the whole file.
fn tone_amplitude(samples: &[f32], hz: f64) -> f64 {
    let count = samples.len() as f64;
    if count == 0.0 {
        return 0.0;
    }
    let omega = std::f64::consts::TAU * hz / f64::from(RATE);
    let coeff = 2.0 * omega.cos();
    let (mut s0, mut s1, mut s2) = (0.0f64, 0.0f64, 0.0f64);
    for sample in samples {
        s0 = f64::from(*sample) + coeff * s1 - s2;
        s2 = s1;
        s1 = s0;
    }
    let power = s1 * s1 + s2 * s2 - coeff * s1 * s2;
    if power <= 0.0 {
        return 0.0;
    }
    2.0 * power.sqrt() / count
}

/// Every audio probe of one package that does not hold, one line each.
///
/// A package whose chain cannot be rendered, or whose sound cannot be read
/// back, fails rather than passing quietly: a probe that did not run has not
/// passed.
pub fn check(package: &Package) -> Vec<String> {
    if package.audio.is_empty() {
        return Vec::new();
    }
    let folder = std::env::temp_dir().join(format!("concat-audio-{}", std::process::id()));
    if let Err(error) = std::fs::create_dir_all(&folder) {
        return vec![format!(
            "{}: could not make a folder to measure in: {error}",
            package.id()
        )];
    }
    let plain = folder.join("signal.wav");
    if let Err(error) = write_wav(&plain, &signal()) {
        return vec![format!("{}: {error}", package.id())];
    }
    let Ok(before) = through(&plain, None) else {
        return vec![format!("{}: the test sound could not be read back", package.id())];
    };
    let baseline = TONES.map(|hz| tone_amplitude(&before, hz));
    if baseline.iter().any(|level| *level <= 0.0) {
        return vec![format!(
            "{}: the test sound has no tone to measure at one of {} Hz",
            package.id(),
            TONES.map(|hz| format!("{hz:.0}")).join(" / ")
        )];
    }
    let mut problems = Vec::new();
    for (n, probe) in package.audio.iter().enumerate() {
        let params: BTreeMap<String, f64> = package
            .params_at(probe.at)
            .into_iter()
            .chain(probe.params.clone())
            .collect();
        let Some(chain) = package.audio_fragment(&params) else {
            problems.push(format!(
                "{}: {}: the package has no FFmpeg chain to measure",
                package.id(),
                probe.label(n)
            ));
            continue;
        };
        match through(&plain, Some(&chain)) {
            Ok(after) => {
                let measured = TONES.map(|hz| tone_amplitude(&after, hz));
                let measured = [
                    20.0 * (measured[0].max(1e-12) / baseline[0]).log10(),
                    20.0 * (measured[1].max(1e-12) / baseline[1]).log10(),
                    20.0 * (measured[2].max(1e-12) / baseline[2]).log10(),
                ];
                for (index, hz) in TONES.iter().enumerate() {
                    let (got, want) = (measured[index], probe.expect_db[index]);
                    if (got - want).abs() > probe.tolerance_db {
                        problems.push(format!(
                            "{}: {}: the {hz:.0} Hz tone moved {got:+.1} dB, and the package says {want:+.1} dB",
                            package.id(),
                            probe.label(n)
                        ));
                    }
                }
            }
            Err(error) => problems.push(format!(
                "{}: {}: the chain did not run: {error}",
                package.id(),
                probe.label(n)
            )),
        }
    }
    let _ = std::fs::remove_dir_all(&folder);
    problems
}
