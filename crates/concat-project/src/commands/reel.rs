//! Placing a reel's windows: the cuts `reel::plan` chose, laid on a new
//! editable timeline in the order it chose them.
//!
//! The pacing lives in [`crate::reel`], which decides how long each window
//! runs from how much its picture moves; this command places what that
//! decided and nothing else. It selects no shots, reads no sound and
//! changes no existing timeline.

use super::*;
use serde::{Deserialize, Serialize};

/// One window of a reel: a stretch of one source, and how long it runs.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReelWindow {
    /// The media the window is taken from.
    pub media_id: String,
    /// Where the window starts in that media, in seconds.
    pub source_start: f64,
    /// How many frames of the timeline the window runs for.
    pub frames: u64,
}

/// Build the reel's timeline: one clip per window, in the given order.
pub(super) fn apply(
    project: &mut Project,
    mint: &mut IdMint,
    windows: Vec<ReelWindow>,
    keep_audio: bool,
) -> Result<Outcome, CommandError> {
    let invalid = |reason: &str| CommandError::InvalidFirstCut {
        reason: reason.to_owned(),
    };
    if windows.is_empty() || windows.len() > 2000 {
        return Err(invalid("a reel is 1..=2000 windows"));
    }
    let video = project.active().video;
    if !video.is_sane() {
        return Err(invalid("timeline frame settings are invalid"));
    }
    let rate = video.rate();
    let minimum_frames = (MIN_CLIP_DURATION * rate).ceil().max(1.0) as u64;
    // Everything is checked before anything is minted or changed.
    for window in &windows {
        if !window.source_start.is_finite() || window.source_start < 0.0 {
            return Err(invalid("a window starts before its source does"));
        }
        if window.frames < minimum_frames {
            return Err(invalid("a window is shorter than a supported frame"));
        }
        let media = project.media_by_id(&window.media_id).ok_or(CommandError::MediaGone)?;
        if media.placeholder
            || media.path.is_empty()
            || media.width.unwrap_or(0) == 0
            || media.height.unwrap_or(0) == 0
        {
            return Err(invalid("windows are cut from real picture media"));
        }
        if media.kind == MediaKind::Audio {
            return Err(invalid("audio-only media cannot form a picture cut"));
        }
        if media.kind == MediaKind::Video {
            let seconds = media
                .duration
                .filter(|seconds| seconds.is_finite() && *seconds > 0.0)
                .ok_or_else(|| invalid("a window's source has no known length"))?;
            let end = window.source_start + window.frames as f64 / rate;
            // A frame of slack: the last frame of a source begins a frame
            // before its end, and a plan that fills a source exactly must
            // not be refused by the rounding.
            if end > seconds + 1.0 / rate {
                return Err(invalid("a window runs past the end of its source"));
            }
        }
    }
    let timeline_id = mint.next("tl");
    let track_id = mint.next("t");
    let name = next_numbered("Reel", project.timelines.iter().map(|t| t.name.clone()));
    let mut timeline = Timeline {
        id: timeline_id.clone(),
        name,
        video,
        tracks: vec![Track { id: track_id.clone(), ..Track::default() }],
        ..Timeline::default()
    };
    let mut at_frames = 0_u64;
    for window in windows {
        let media = project.media_by_id(&window.media_id).ok_or(CommandError::MediaGone)?;
        let kind = match media.kind {
            MediaKind::Video => ClipKind::Video,
            _ => ClipKind::Image,
        };
        let mut clip = Clip::blank(
            mint.next("c"),
            track_id.clone(),
            kind,
            media.name.clone(),
            at_frames as f64 / rate,
            window.frames as f64 / rate,
        );
        clip.source_start = window.source_start;
        clip.media_id = media.id.clone();
        clip.volume = if keep_audio { 1.0 } else { 0.0 };
        timeline.clips.push(Arc::new(clip));
        at_frames += window.frames;
    }
    project.timelines.push(Arc::new(timeline));
    project.active_timeline_id = timeline_id.clone();
    Ok(Outcome { created_id: Some(timeline_id), applied: true })
}
