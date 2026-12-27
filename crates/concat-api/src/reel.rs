//! One call that turns source films into a reel cut at the person's pacing:
//! windows of 1.0 s to 1.5 s, a still window never longer than a second.
//!
//! The pacing rule lives in `concat_project::reel` and the motion it needs
//! is measured here, by `concat_host::reel_motion`, on the decoded picture
//! rather than on anything the container claims.

use super::*;
use concat_project::commands::{ClipPatch, ReelWindow};
use concat_project::model::AppliedFilter;
use std::collections::HashMap;
use std::time::{Duration, Instant};

/// What a reel is asked for.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct ReelSpec {
    /// The films to cut from, in the order their windows are taken.
    pub sources: Vec<String>,
    /// Existing directory where the result folder will be created.
    #[serde(default)]
    pub location: Option<String>,
    pub width: u32,
    pub height: u32,
    /// How long the reel should run, in seconds.
    pub seconds: f64,
    /// The colour look every window wears; empty for none.
    #[serde(default)]
    pub look: String,
    /// Keep the sources' own sound.
    #[serde(default)]
    pub keep_audio: bool,
}

/// What the reel turned out to be.
#[derive(Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReelReport {
    pub project: String,
    pub output: String,
    pub width: u32,
    pub height: u32,
    /// One line per cut: which source, where it starts in it, and how long.
    pub windows: Vec<(String, f64, f64)>,
    pub shots: usize,
    pub shortest: f64,
    pub longest: f64,
    /// How long the plan says the reel is.
    pub planned_seconds: f64,
    /// How long the exported film measured.
    pub film_seconds: f64,
    pub total_seconds: f64,
}

impl Api {
    /// Cut the reel: measure each source's picture, plan the windows, place
    /// them, colour them, and export the film.
    pub fn reel(&mut self, spec: &ReelSpec) -> Result<ReelReport, ApiError> {
        let started = Instant::now();
        checked_size(spec.width, spec.height)?;
        if spec.width % 2 != 0 || spec.height % 2 != 0 {
            return Err(ApiError::invalid("H.264 needs even frame dimensions"));
        }
        if spec.sources.is_empty() {
            return Err(ApiError::invalid("Choose at least one film to cut from"));
        }
        if !(spec.seconds.is_finite() && spec.seconds > 0.0) {
            return Err(ApiError::invalid("The reel needs a length in seconds"));
        }
        if !spec.look.is_empty()
            && !catalogue(Some("filter"))?.iter().any(|filter| filter.id == spec.look)
        {
            return Err(ApiError::invalid(format!("Unknown colour look: {}", spec.look)));
        }
        let local = |path: &Path| path.to_str().map(str::to_owned)
            .ok_or_else(|| ApiError::invalid("Path is not valid Unicode"));

        // Every source is probed before anything is created: a missing file
        // or one with no picture is a refusal, not half a reel.
        let mut summaries = Vec::new();
        for source in &spec.sources {
            let path = Path::new(source).canonicalize().map_err(|error| ApiError::failed(error.to_string()))?;
            if !path.is_file() {
                return Err(ApiError::invalid(format!("Choose a local video file: {source}")));
            }
            let summary = media::probe(&local(&path)?).map_err(ApiError::failed)?;
            let seconds = summary.duration.filter(|seconds| seconds.is_finite() && *seconds > 0.0)
                .ok_or_else(|| ApiError::invalid(format!("A source has no usable duration: {source}")))?;
            if summary.video.is_none() {
                return Err(ApiError::invalid(format!("A source has no picture: {source}")));
            }
            summaries.push((local(&path)?, summary, seconds));
        }

        let first = &summaries[0].1;
        let location = spec.location.as_deref().map(Path::new)
            .or_else(|| Path::new(&summaries[0].0).parent())
            .ok_or_else(|| ApiError::invalid("Choose an output folder"))?;
        let location_str = local(location)?;
        self.writable(&location_str)?;
        let (rate_num, rate_den) = concat_host::media::shape(first)
            .map(|(_, _, num, den)| (num, den))
            .unwrap_or((30, 1));
        let rate = rate_num as f64 / rate_den as f64;
        let mut chosen = None;
        for n in 1..=100 {
            let name = projects::folder_name(&format!("Reel {n}"));
            let folder = location.join(&name);
            self.writable(&local(&folder)?)?;
            match std::fs::create_dir(&folder) {
                Ok(()) => { chosen = Some((name, folder)); break; }
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(error) => return Err(ApiError::failed(error.to_string())),
            }
        }
        let (name, folder) = chosen.ok_or_else(|| ApiError::failed("No unused output folder".to_owned()))?;
        let project = local(&folder)?;
        let output = local(&folder.join("reel.mp4"))?;
        self.create(
            &location_str,
            &name,
            VideoSettings { width: spec.width, height: spec.height, rate_num, rate_den, ..Default::default() },
            "",
        )?;

        // The sources go into the project first, so a window names a media
        // id the project holds.
        let mut ids = Vec::new();
        for (path, summary, _) in &summaries {
            let added = self.apply(&project, Command::AddMedia { item: summary.to_new_media() })?;
            ids.push(added.created_id.ok_or_else(|| ApiError::failed("Import returned no media".to_owned()))?);
        }

        // Motion is measured once per second of each source, on demand: the
        // planner asks about the starts it is considering, and the same
        // start is never decoded twice.
        let mut measured: HashMap<(usize, u64), f64> = HashMap::new();
        let mut motion = |index: usize, start: f64| -> f64 {
            let key = (index, (start * 1000.0).round() as u64);
            if let Some(found) = measured.get(&key) {
                return *found;
            }
            let value = concat_host::reel_motion::window_motion(&summaries[index].0, start, concat_project::reel::SHORTEST)
                .unwrap_or(0.0);
            measured.insert(key, value);
            value
        };
        let sources: Vec<concat_project::reel::Source> = summaries
            .iter()
            .enumerate()
            .map(|(index, (_, _, seconds))| concat_project::reel::Source { id: ids[index].clone(), seconds: *seconds })
            .collect();
        let planned = concat_project::reel::plan(&sources, spec.seconds, rate, motion)
            .map_err(|error| ApiError::invalid(error.to_string()))?;
        if planned.is_empty() {
            return Err(ApiError::invalid("The sources are too short for a reel".to_owned()));
        }
        let windows: Vec<ReelWindow> = planned
            .iter()
            .map(|window| ReelWindow {
                media_id: ids[window.source].clone(),
                source_start: window.start,
                frames: (window.seconds * rate).round() as u64,
            })
            .collect();
        let placed = self.apply(&project, Command::AssembleReel { windows, keep_audio: spec.keep_audio })?;
        let timeline = placed.created_id.ok_or_else(|| ApiError::failed("The reel returned no timeline".to_owned()))?;

        // The look, on every window of the new timeline.
        if !spec.look.is_empty() {
            let clips: Vec<String> = {
                let session = self.session(&project)?;
                session.project().active().clips.iter().map(|clip| clip.id.clone()).collect()
            };
            let filter = AppliedFilter {
                id: spec.look.clone(), params: BTreeMap::new(), enabled: true, keys: BTreeMap::new(),
            };
            let commands = clips.into_iter().map(|clip_id| Command::UpdateClip {
                clip_id, patch: ClipPatch { filters: Some(vec![filter.clone()]), ..Default::default() },
            }).collect();
            self.apply(&project, Command::Batch { commands })?;
        }
        self.save(&project, None)?;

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
        let film_seconds = media::probe(&output).map_err(ApiError::failed)?.duration
            .ok_or_else(|| ApiError::failed("Could not measure the exported film".to_owned()))?;
        self.close(&project, false)?;
        let planned_seconds: f64 = planned.iter().map(|window| window.seconds).sum();
        let shortest = planned.iter().map(|window| window.seconds).fold(f64::INFINITY, f64::min);
        let longest = planned.iter().map(|window| window.seconds).fold(0.0_f64, f64::max);
        Ok(ReelReport {
            project,
            output,
            width: spec.width,
            height: spec.height,
            windows: planned.iter().map(|window| {
                (ids[window.source].clone(), window.start, window.seconds)
            }).collect(),
            shots: planned.len(),
            shortest,
            longest,
            planned_seconds,
            film_seconds,
            total_seconds: started.elapsed().as_secs_f64(),
        })
    }
}
