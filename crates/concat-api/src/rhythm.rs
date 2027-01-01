//! A film's rhythm, measured: the words it says a second, and the cuts it
//! makes a second.
//!
//! The words come from the same transcriber the captions use - one pass over
//! the sound, counted, with nothing written to any project. The cuts come
//! from the picture sampler: where consecutive frames differ by more than a
//! cut's worth, that is a cut. Both are the numbers the rhythm comparison in
//! `concat_project::rhythm` is asked about, and neither is read from the
//! project: a reference clip is measured as it plays.

use super::*;

/// One film's rhythm, and what it was measured from.
#[derive(Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RhythmReport {
    pub path: String,
    /// How long the film is.
    pub seconds: f64,
    /// Words heard, and the seconds they were said over: a film with long
    /// silences does not read as slow speech.
    pub words: usize,
    pub speaking_seconds: f64,
    pub words_per_second: f64,
    /// Cuts found, and how many a second of the whole film that is.
    pub cuts: usize,
    pub cuts_per_second: f64,
    /// The language the transcriber heard, by its code.
    pub language: Option<String>,
    pub model: String,
    pub model_downloaded: bool,
    pub total_seconds: f64,
}

impl Api {
    /// Measure one film's rhythm: transcribe its sound for the words, sample
    /// its picture for the cuts.
    pub fn rhythm(&mut self, path: &str, language: Option<&str>, confirm_arabic: bool) -> Result<RhythmReport, ApiError> {
        let started = std::time::Instant::now();
        let input = Path::new(path).canonicalize().map_err(|error| ApiError::failed(error.to_string()))?;
        if !input.is_file() {
            return Err(ApiError::invalid("Choose a local video file"));
        }
        let source = input.to_str().map(str::to_owned)
            .ok_or_else(|| ApiError::invalid("Path is not valid Unicode"))?;
        let summary = media::probe(&source).map_err(ApiError::failed)?;
        let seconds = summary.duration.filter(|seconds| seconds.is_finite() && *seconds > 0.0)
            .ok_or_else(|| ApiError::invalid("The film has no usable duration"))?;
        // The same choice the captions make: the code-switching Turbo for
        // Arabic, the large model for everything else.
        let arabic = language.is_some_and(|code| code.to_ascii_lowercase().starts_with("ar"));
        let model = if arabic { "turbo-egyptian-cs-q5_0".to_owned() } else { "large-v3-turbo-q5_0".to_owned() };

        // The words.
        let dirs = self.dirs.clone();
        let model_path = dirs.data.join("whisper-models").join(format!("ggml-{model}.bin"));
        let downloaded = !model_path.is_file();
        let transcriber = concat_speech::Transcriber::new();
        if downloaded {
            log::info!("rhythm: downloading the transcriber model {model}");
            transcriber.download_model(&dirs, &model, |_progress| {}).map_err(ApiError::failed)?;
        }
        let heard_language = language
            .map(str::to_owned)
            .or_else(|| (!concat_speech::transcribe::english_only(&model)).then(|| "auto".to_owned()));
        let mut segments = Vec::new();
        let mut offset = 0.0_f64;
        while offset < seconds - 1e-6 {
            let span = (seconds - offset).min(300.0);
            let request = concat_speech::transcribe::TranscribeRequest {
                path: source.clone(),
                audio_stream: summary.audio.as_ref().map(|audio| audio.index),
                source_start: offset,
                window: span,
                model_id: model.clone(),
                language: heard_language.clone(),
                initial_prompt: None,
            };
            let heard = transcriber.transcribe(&dirs, &request, |_stage| {}).map_err(ApiError::failed)?;
            for mut segment in heard {
                segment.start += offset;
                segment.end += offset;
                segments.push(segment);
            }
            offset += span;
        }
        let heard = segments.iter().find_map(|segment| segment.language.clone());
        if heard.as_deref().is_some_and(|code| code.to_ascii_lowercase().starts_with("ar")) && !confirm_arabic {
            return Err(ApiError::new(
                ErrorCode::Confirmation,
                "the speech is Arabic, and our transcription is not reliable there yet: about 18% of the words wrong on read Arabic and about 70% on Egyptian speech. Measure the rhythm anyway?",
            ));
        }
        let words: usize = segments.iter().map(|segment| segment.text.split_whitespace().count()).sum();
        // Never a negative zero: a film with no speech says nothing, and it
        // says it as 0.000 rather than -0.000.
        let speaking_seconds: f64 =
            segments.iter().map(|segment| (segment.end - segment.start).max(0.0)).sum::<f64>() + 0.0;

        // The cuts.
        let (cuts, _) = concat_host::reel_motion::cuts_between(&source, 0.0, seconds).map_err(ApiError::failed)?;

        Ok(RhythmReport {
            path: source,
            seconds,
            words,
            speaking_seconds,
            words_per_second: if speaking_seconds > 0.0 { words as f64 / speaking_seconds } else { 0.0 },
            cuts: cuts.len(),
            cuts_per_second: cuts.len() as f64 / seconds,
            language: heard,
            model,
            model_downloaded: downloaded,
            total_seconds: started.elapsed().as_secs_f64(),
        })
    }
}
