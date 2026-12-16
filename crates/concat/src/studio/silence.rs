// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Jareer Abdullah

//! Cut silences: a take's quiet stretches, measured and closed.
//!
//! The tray's button and the window's own verb. The measurement is the host's
//! - the decoder the waveform and the transcriber already use - and the cut is
//! one command, so the whole pass is one Ctrl+Z and one line in the edit log.

use super::*;

use concat_project::commands::silence_cut::{SilentSpan, cut};

impl Studio {
    /// Cuts the silence out of one clip's take, in one undo step.
    pub fn cut_silences(&mut self, id: &str) {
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
        // What the last pass was asked for, or the engine's own defaults.
        let defaults = concat_host::silence::SilenceSettings::default();
        let settings = concat_host::silence::SilenceSettings {
            threshold_db: self.prefs.silence_threshold_db.unwrap_or(defaults.threshold_db),
            min_silence: self.prefs.silence_min_seconds.unwrap_or(defaults.min_silence),
            padding: self.prefs.silence_padding_seconds.unwrap_or(defaults.padding),
        };
        if !settings.is_sane() {
            self.notify(&t("studio.silenceSettingsRefused"), true);
            return;
        }
        let measured =
            match concat_host::silence::detect(std::path::Path::new(&media.path), settings) {
                Ok(spans) => spans,
                Err(why) => {
                    log::warn!("cut silences: {why}");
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
        for span in measured {
            let a = (start + (span.start - clip.source_start) / speed).max(start);
            let b = (start + (span.end - clip.source_start) / speed).min(end);
            if b - a >= 0.05 {
                spans.push(SilentSpan { start: a, end: b });
            }
        }
        if spans.is_empty() {
            self.notify(&t("studio.noSilenceFound"), false);
            return;
        }
        let count = spans.len();
        let seconds: f64 = spans.iter().map(|span| span.end - span.start).sum();
        self.flush_commit();
        self.selection = vec![id.to_owned()];
        // Batched when the take has more pauses than one cut takes, so a
        // long lecture is still cut whole and still one Ctrl+Z.
        self.apply(cut(vec![id.to_owned()], spans));
        self.notify(&tf("studio.silencesCut", &[&count, &format!("{seconds:.1}")]), false);
    }
}
