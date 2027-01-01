// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Jareer Abdullah

//! Cut fillers: a take's dragged vowels, measured and closed.
//!
//! The silence cut looks for the level to fall, which a pause does. A dragged
//! «آآآه» is held at a level close to the speech around it and never falls, so
//! it survives a silence pass and stays in the finished take. This is its own
//! pass, its own button and its own line in the edit log: it can be run on its
//! own, left off, or run after the silences, and the two are never one
//! invisible step.
//!
//! What it finds is reported before anything is cut, so the decision is seen
//! rather than discovered in the result. The cut itself is the same ripple
//! cut the silences go through, so the whole pass is one Ctrl+Z.

use super::*;

use concat_project::commands::silence_cut::{SilentSpan, cut};

impl Studio {
    /// Cuts the dragged vowels out of one clip's take, in one undo step.
    pub fn cut_fillers(&mut self, id: &str) {
        let Some(clip) = self.clip(id).cloned() else {
            return;
        };
        if !self.clip_has_sound(&clip) {
            self.notify(&t("studio.clipHasNoSound"), true);
            return;
        }
        let Some(media) = self.project().media_by_id(&clip.media_id).cloned() else {
            self.notify(&t("studio.silenceUnreadable"), true);
            return;
        };
        // The engine's own defaults, which are the conservative ones: flat for
        // a third of a second, no consonant across it, and a gap on both
        // sides. Nothing here widens them.
        let settings = concat_host::fillers::FillerSettings::default();
        if !settings.is_sane() {
            self.notify(&t("studio.fillerSettingsRefused"), true);
            return;
        }
        let measured =
            match concat_host::fillers::detect_findings(std::path::Path::new(&media.path), settings) {
                Ok(findings) => findings,
                Err(why) => {
                    log::warn!("cut fillers: {why}");
                    self.notify(&t("studio.silenceUnreadable"), true);
                    return;
                }
            };
        // The file's seconds are the timeline's: a clip that starts 3 s in and
        // begins 2 s into its file maps file second 2 to timeline second 3.
        let speed = if clip.speed.abs() < 1e-6 { 1.0 } else { clip.speed };
        let start = clip.start;
        let end = start + clip.duration;
        let mut spans = Vec::new();
        for finding in measured {
            let a = (start + (finding.span.start - clip.source_start) / speed).max(start);
            let b = (start + (finding.span.end - clip.source_start) / speed).min(end);
            if b - a >= 0.1 {
                // Every span is written down with what was measured at it, so
                // a person who says "it cut my word" can be answered with the
                // numbers that let it through and the pass that took it.
                log::info!(
                    "cut fillers: {a:.2}-{b:.2} s ({:.2} s) at {:.1} dBFS, spread {:.2} dB, \
                     crossing rate {:.3}, taken by {}",
                    b - a,
                    finding.mean_db,
                    finding.spread_db,
                    finding.max_zcr,
                    if finding.from_window { "the window" } else { "the run" },
                );
                spans.push(SilentSpan { start: a, end: b });
            }
        }
        if spans.is_empty() {
            self.notify(&t("studio.noFillersFound"), false);
            return;
        }
        let count = spans.len();
        let seconds: f64 = spans.iter().map(|span| span.end - span.start).sum();
        // Said before the cut, and the only thing said: a person reads what
        // was found and what is about to happen to it in the same line, and
        // nothing about the take changes under them unannounced.
        self.notify(
            &tf("studio.fillersFound", &[&count, &format!("{seconds:.1}")]),
            false,
        );
        self.flush_commit();
        self.selection = vec![id.to_owned()];
        self.apply(cut(vec![id.to_owned()], spans));
    }
}
