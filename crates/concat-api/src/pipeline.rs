//! One raw video to one edited movie and its report. Shared by the UI and API.
use super::*;
use concat_project::commands::ClipPatch;
use concat_project::model::{AppliedFilter, Framing};
use std::{fs, io::Write, time::{Duration, Instant}};

pub const PIPELINE_LOOK: &str = "concat.teal-orange";

fn yes() -> bool {
    true
}

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct PipelineSpec {
    pub source: String,
    /// Existing directory where the result folder will be created.
    #[serde(default)]
    pub location: Option<String>,
    pub width: u32,
    pub height: u32,
    pub look: String,
    #[serde(default)]
    pub language: Option<String>,
    /// True when the person has already been told what Arabic costs us and
    /// wants the captions anyway; see [`Api::captions`].
    #[serde(default)]
    pub confirm_arabic: bool,
    /// False when the person said no to captions: the film is cut, graded
    /// and exported without them.
    #[serde(default = "yes")]
    pub captions: bool,
}

#[derive(Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PipelineReport {
    pub source: String,
    pub project: String,
    pub output: String,
    pub report: String,
    pub width: u32,
    pub height: u32,
    pub minutes_in: f64,
    pub minutes_out: f64,
    pub silences: usize,
    pub silence_seconds_removed: f64,
    pub look: String,
    pub captions: usize,
    pub sentences: usize,
    pub caption_lines: Vec<String>,
    pub captions_model_downloaded: bool,
    /// The language whisper heard, by its code.
    pub caption_language: Option<String>,
    /// True when the captions must be read before they are trusted.
    pub captions_need_review: bool,
    pub total_seconds: f64,
    pub step_seconds: BTreeMap<&'static str, f64>,
}

impl Api {
    pub fn pipeline(&mut self, spec: &PipelineSpec, progress: impl Fn(&'static str)) -> Result<PipelineReport, ApiError> {
        let started = Instant::now();
        checked_size(spec.width, spec.height)?;
        if spec.width % 2 != 0 || spec.height % 2 != 0 {
            return Err(ApiError::invalid("H.264 needs even frame dimensions"));
        }
        if !catalogue(Some("filter"))?.iter().any(|filter| filter.id == spec.look) {
            return Err(ApiError::invalid(format!("Unknown colour look: {}", spec.look)));
        }
        let local = |path: &Path| path.to_str().map(str::to_owned)
            .ok_or_else(|| ApiError::invalid("Path is not valid Unicode"));
        let input = Path::new(&spec.source).canonicalize().map_err(|error| ApiError::failed(error.to_string()))?;
        if !input.is_file() {
            return Err(ApiError::invalid("Choose a local video file"));
        }
        let source = local(&input)?;
        let location = spec.location.as_deref().map(Path::new).or_else(|| input.parent())
            .ok_or_else(|| ApiError::invalid("Choose an output folder"))?;
        let location_str = local(location)?;
        self.writable(&location_str)?;
        let mut times = BTreeMap::new();
        let timer = |name: &'static str| {
            progress(name);
            log::info!("pipeline: {name} started");
            Instant::now()
        };
        let step = timer("import");
        let summary = media::probe(&source).map_err(ApiError::failed)?;
        let before = summary.duration.filter(|d| d.is_finite() && *d > 0.0)
            .ok_or_else(|| ApiError::invalid("The video has no usable duration"))?;
        if summary.video.is_none() || summary.audio.is_none() {
            return Err(ApiError::invalid("Choose a video with an audio track"));
        }
        let stem: String = input.file_stem().and_then(|s| s.to_str()).unwrap_or("Video").chars().take(60).collect();
        let mut chosen = None;
        for n in 1..=100 {
            let name = projects::folder_name(&format!("{stem} - Auto Edit {n}"));
            let folder = location.join(&name);
            self.writable(&local(&folder)?)?;
            match fs::create_dir(&folder) {
                Ok(()) => { chosen = Some((name, folder)); break; }
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(error) => return Err(ApiError::failed(error.to_string())),
            }
        }
        let (name, folder) = chosen.ok_or_else(|| ApiError::failed("No unused output folder".to_owned()))?;
        let project = local(&folder)?;
        let output = local(&folder.join("film.mp4"))?;
        let report_path = local(&folder.join("report.json"))?;
        // The frame is the one asked for; the rate is the source's own, so a
        // vertical sixty is edited and exported as a vertical sixty rather
        // than conformed to the thirty a fresh project starts on.
        let (rate_num, rate_den) = concat_host::media::shape(&summary)
            .map(|(_, _, num, den)| (num, den))
            .unwrap_or((30, 1));
        self.create(
            &location_str,
            &name,
            VideoSettings { width: spec.width, height: spec.height, rate_num, rate_den, ..Default::default() },
            // A pipeline names no interface language; the project it makes
            // is the English default it has always been.
            "",
        )?;
        let added = self.apply(&project, Command::AddMedia { item: summary.to_new_media() })?;
        let media_id = added.created_id.ok_or_else(|| ApiError::failed("Import returned no media".to_owned()))?;
        let track_id = self.apply(&project, Command::AddTrack { bottom: true })?.created_id
            .ok_or_else(|| ApiError::failed("No video track was created".to_owned()))?;
        let clip_id = self.apply(&project, Command::AddClip { media_id, track_id, start: 0.0, ripple: false })?.created_id
            .ok_or_else(|| ApiError::failed("No video was placed".to_owned()))?;
        self.apply(&project, Command::FrameClip { clip_id: clip_id.clone(), framing: Framing::Fill, at: 0.0 })?;
        times.insert("import", step.elapsed().as_secs_f64());

        let step = timer("silenceCut");
        let Reply::Silence(cut) = self.silence_cut(&project, Some(&clip_id), None, None, None)? else { unreachable!() };
        let parts: Vec<_> = cut.view.project.active().clips.iter().filter(|c| c.kind == ClipKind::Video).map(|c| c.id.clone()).collect();
        if parts.is_empty() {
            return Err(ApiError::invalid("No video remained after cutting silence"));
        }
        times.insert("silenceCut", step.elapsed().as_secs_f64());

        let step = timer("colour");
        let filter = AppliedFilter { id: spec.look.clone(), params: BTreeMap::new(), enabled: true, keys: BTreeMap::new() };
        let commands = parts.iter().map(|id| Command::UpdateClip {
            clip_id: id.clone(), patch: ClipPatch { filters: Some(vec![filter.clone()]), ..Default::default() },
        }).collect();
        self.apply(&project, Command::Batch { commands })?;
        times.insert("colour", step.elapsed().as_secs_f64());

        let step = timer("captions");
        let captions = if spec.captions {
            Some(self.captions(
                &project,
                parts.first().map(String::as_str),
                None,
                spec.language.as_deref(),
                spec.confirm_arabic,
            )?)
        } else {
            None
        };
        times.insert("captions", step.elapsed().as_secs_f64());
        self.save(&project, None)?;

        let step = timer("export");
        let render = ExportSpec {
            output: output.clone(), width: Some(spec.width), height: Some(spec.height),
            codec: Some("h264".to_owned()), crf: Some(23), preset: Some("veryfast".to_owned()),
            rate_num: None, rate_den: None, ten_bit: None, color_range: None, hdr: None,
        };
        let job = self.export(&project, &render)?.job;
        loop {
            let current = self.job_status(&job)?;
            match current.state {
                JobState::Done => break,
                JobState::Running => std::thread::sleep(Duration::from_millis(200)),
                _ => return Err(current.error.unwrap_or_else(|| ApiError::failed("The export did not finish".to_owned()))),
            }
        }
        let after = media::probe(&output).map_err(ApiError::failed)?.duration
            .ok_or_else(|| ApiError::failed("Could not measure the exported film".to_owned()))?;
        times.insert("export", step.elapsed().as_secs_f64());
        self.close(&project, false)?;
        let report = PipelineReport {
            source, project, output, report: report_path.clone(), width: spec.width, height: spec.height,
            minutes_in: before / 60.0, minutes_out: after / 60.0, silences: cut.count,
            silence_seconds_removed: cut.removed_seconds, look: spec.look.clone(),
            captions: captions.as_ref().map_or(0, |heard| heard.captions),
            sentences: captions.as_ref().map_or(0, |heard| heard.sentences),
            caption_lines: captions.as_ref().map(|heard| heard.text.clone()).unwrap_or_default(),
            captions_model_downloaded: captions.as_ref().is_some_and(|heard| heard.downloaded),
            caption_language: captions.as_ref().and_then(|heard| heard.language.clone()),
            captions_need_review: captions.as_ref().is_some_and(|heard| heard.needs_review),
            total_seconds: started.elapsed().as_secs_f64(), step_seconds: times,
        };
        self.writable(&report_path)?;
        let json = serde_json::to_vec_pretty(&report).map_err(|error| ApiError::failed(error.to_string()))?;
        fs::OpenOptions::new().write(true).create_new(true).open(report_path)
            .and_then(|mut file| file.write_all(&json)).map_err(|error| ApiError::failed(error.to_string()))?;
        Ok(report)
    }
}
