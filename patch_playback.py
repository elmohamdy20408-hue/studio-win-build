import re

# ── playback.rs: a typed fault instead of a finished sentence ──────────────
path = 'crates/concat-host/src/playback.rs'
text = open(path).read()

old_trait = """pub trait PlaybackEvents: Send + Sync + 'static {
    /// Timeline position in seconds, at ~30Hz while playing.
    fn position(&self, seconds: f64);
    /// A failure the user should see.
    fn error(&self, message: String);
}"""
new_trait = """pub trait PlaybackEvents: Send + Sync + 'static {
    /// Timeline position in seconds, at ~30Hz while playing.
    fn position(&self, seconds: f64);
    /// A failure the user should see, as what went wrong rather than as a
    /// finished sentence: the host knows the fault, the window knows the
    /// language to say it in.
    fn error(&self, fault: PlaybackFault);
}

/// Why audio stopped. The device's own words travel inside these, so the
/// window can put them in a sentence of its own language instead of showing
/// an English one in an Arabic window.
#[derive(Debug, Clone)]
pub enum PlaybackFault {
    /// A cached file would not decode into sound.
    Decode { file: String, detail: String },
    /// The stream stopped and is being rebuilt.
    StreamFailed,
    /// There is no output device to play on; playback keeps trying.
    NoOutput { detail: String },
    /// The device reported an error mid-stream.
    StreamError { detail: String },
}

/// The same faults in the words the log wants. The window never shows this;
/// it words them itself, in the interface's language.
impl std::fmt::Display for PlaybackFault {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Decode { file, detail } => {
                write!(formatter, "audio decode failed for {file}: {detail}")
            }
            Self::StreamFailed => write!(formatter, "audio stream failed; rebuilding"),
            Self::NoOutput { detail } => write!(
                formatter,
                "audio output unavailable: {detail}; will keep trying"
            ),
            Self::StreamError { detail } => write!(formatter, "audio stream error: {detail}"),
        }
    }
}"""
assert text.count(old_trait) == 1, 'trait'
text = text.replace(old_trait, new_trait)

old_report = """fn report(events: &dyn PlaybackEvents, message: String) {
    log::warn!("{message}");
    events.error(message);
}"""
new_report = """fn report(events: &dyn PlaybackEvents, fault: PlaybackFault) {
    log::warn!("{fault}");
    events.error(fault);
}"""
assert text.count(old_report) == 1, 'report'
text = text.replace(old_report, new_report)

old_decode = """            Err(error) => report(
                playback.events.as_ref(),
                format!("audio decode failed for {}: {error}", job.spec.path),
            ),"""
new_decode = """            Err(error) => report(
                playback.events.as_ref(),
                PlaybackFault::Decode {
                    file: job.spec.path.display().to_string(),
                    detail: error.to_string(),
                },
            ),"""
assert text.count(old_decode) == 1, 'decode'
text = text.replace(old_decode, new_decode)

old_failed = """                        report(
                            events.as_ref(),
                            "audio stream failed; rebuilding".to_owned(),
                        );"""
new_failed = """                        report(events.as_ref(), PlaybackFault::StreamFailed);"""
assert text.count(old_failed) == 1, 'stream failed'
text = text.replace(old_failed, new_failed)

old_output = """                    report(
                        events.as_ref(),
                        format!("audio output unavailable: {error}; will keep trying"),
                    );"""
new_output = """                    report(
                        events.as_ref(),
                        PlaybackFault::NoOutput { detail: error.to_string() },
                    );"""
assert text.count(old_output) == 1, 'no output'
text = text.replace(old_output, new_output)

old_stream_error = """                    report(events.as_ref(), format!("audio stream error: {error}"));"""
new_stream_error = """                    report(
                        events.as_ref(),
                        PlaybackFault::StreamError { detail: error.to_string() },
                    );"""
assert text.count(old_stream_error) == 1, 'stream error'
text = text.replace(old_stream_error, new_stream_error)
open(path, 'w').write(text)
print('playback.rs: fault type in place')
