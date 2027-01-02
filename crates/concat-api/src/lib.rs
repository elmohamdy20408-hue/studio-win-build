// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Jareer Abdullah and Concat contributors

//! The Concat API: the one dispatcher every way of driving the editor
//! without its window goes through.
//!
//! The command line, a daemon on a socket, an MCP server, a plugin: each is
//! a transport, and a transport is a loop that reads a [`Request`], hands
//! it to [`Api::dispatch`], and writes the [`Response`] back, forwarding
//! the [`Event`]s the API's jobs raise as they come. Nothing about what a
//! request *means* lives in a transport, so two of them cannot disagree,
//! and a method added here reaches all of them. What a line transport puts
//! around the three is the JSON-RPC 2.0 envelope in [`rpc`].
//!
//! The crate decides nothing about the edit either. Edits are
//! `concat_project` [`Command`]s carried as they are; projects, media,
//! templates, titles, cutouts and exports are `concat_host`'s. What this
//! crate owns is the choreography the window performs by hand - probe then
//! add, find masks and paint titles before rendering, save through the
//! session - stated once so a file exported here is the file the window
//! would have written.
//!
//! One [`Api`] holds one session per open project folder. It is not
//! thread-safe by design: a transport that serves several callers owns the
//! one `Api` and serialises through it, the way the window's event loop
//! does. A method that would keep everyone waiting - an export - runs as a
//! job on its own thread instead: [`Api::dispatch`] returns its name at
//! once and the job reports through the [`EventSink`] the API was made
//! with, from that thread, which is why the sink must be `Send + Sync`.

mod job;
pub mod message;
mod pipeline;
mod reel;
mod rhythm;
pub use pipeline::{PIPELINE_LOOK, PipelineReport, PipelineSpec};
pub use reel::{ReelReport, ReelSpec};
pub use rhythm::RhythmReport;
pub mod rpc;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;

use base64::Engine as _;
use concat_effects::Catalogue;
use concat_effects::manifest::Kind;
use concat_export::{ExportClip, ExportRequest};
pub use concat_host::AppDirs;
use concat_host::cutout::{self, AnalyseRequest, Cutouts};
use concat_host::export::{self, Exporter};
use concat_host::preview::{FrameSpec, Monitor};
use concat_host::session::EditorView;
use concat_host::stabilize::{StabilizeRequest, Stabilizers};
use concat_host::templates::{self, SlotFill};
use concat_host::{ProjectInfo, Session, Titles, lock, media, projects};
use concat_project::Command;
use concat_project::model::{ClipKind, VideoSettings};

pub use message::{
    API_VERSION, ApiError, Dirs, Done, ErrorCode, Event, ExportSpec, Fill, JobState, JobStatus,
    CaptionsReport, PackageInfo, ParamInfo, Picture, Reply, Request, Response, SilenceCutReport, Span,
    Started,
    VersionInfo, Written,
};

/// The export sheet's middle quality, and what an export gets when the
/// caller says nothing.
const DEFAULT_CRF: u8 = 20;
/// The x264 preset every export uses unless told otherwise.
const DEFAULT_PRESET: &str = "medium";

/// What every build of the API serves, before what is decided by the
/// build or the embedder is added; see [`VersionInfo::capabilities`].
const CAPABILITIES: &[&str] = &["events", "track-role-metadata-v1"];

/// The JSON Schema of [`Request`]: one alternative per method, each the
/// object its params are with `method` naming it, and every type a request
/// carries - an edit [`Command`] and all it holds - under `$defs`. The
/// descriptions are this crate's and `concat_project`'s doc comments, so
/// what a caller is told about a field is what its maintainer wrote next
/// to it. Generated, never written by hand: a method or a command field
/// added to the types is in the schema on the next build.
#[cfg(feature = "schema")]
pub fn request_schema() -> serde_json::Value {
    serde_json::to_value(schemars::schema_for!(Request)).unwrap_or_default()
}

/// Where a job's events go. Called from the job's thread, so a transport
/// that writes them to a caller locks its writer inside.
pub type EventSink = Arc<dyn Fn(Event) + Send + Sync>;

/// The largest frame a preview or an export may ask for, a side: 8K, the
/// engine's own ceiling. A caller with the token is trusted to edit, not
/// to ask the machine for seventeen gigabytes of pixels (audit 2026-09-23,
/// #4).
pub const MAX_SIDE: u32 = concat_core::frame::MAX_SIDE;
/// The highest constant rate factor any codec here takes.
const MAX_CRF: u8 = 63;
/// The fastest frame rate an export may ask for.
const MAX_RATE: f64 = 240.0;

/// Who holds a project folder open on this machine.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Holder {
    /// The window, on screen.
    Window,
    /// The API, for a caller on a socket.
    Api,
}

impl std::fmt::Display for Holder {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Holder::Window => "the window",
            Holder::Api => "the API",
        })
    }
}

/// Why a project folder could not be claimed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// The other side of this process has it: the window, or the API it
    /// serves.
    Here(Holder),
    /// Another process has it - a second window, `concat --mcp`, the CLI -
    /// as its lock file says.
    Elsewhere(lock::Owner),
}

impl std::fmt::Display for Refusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Refusal::Here(holder) => write!(f, "open in {holder}"),
            Refusal::Elsewhere(owner) => {
                let what = if owner.role == "window" {
                    "an Elmohamdy Studio window"
                } else {
                    "another Elmohamdy Studio process"
                };
                match owner.pid {
                    Some(pid) => write!(f, "open in {what} (process {pid})"),
                    None => write!(f, "open in {what}"),
                }
            }
        }
    }
}

/// One claimed folder: who has it in this process, and the lock that
/// keeps every other process off it.
struct Claim {
    holder: Holder,
    /// `None` where the folder would not take a lock file - one that
    /// cannot be written - which costs the guard, not the open.
    _lock: Option<lock::ProjectLock>,
}

/// The project folders open on this machine and who has each, shared
/// between a window and the API it embeds, so neither opens a folder the
/// other is editing and saves over its work (audit 2026-09-23, #5). Cheap
/// to clone; every clone is the same register.
///
/// Each claimed folder is also locked against every other process
/// ([`lock::ProjectLock`]): a second window, `concat --mcp` working on its
/// own, the CLI. The lock goes with the claim, and with the process if it
/// dies, so a crash leaves a folder the next opener takes over.
#[derive(Clone, Default)]
pub struct OpenProjects(Arc<Mutex<BTreeMap<String, Claim>>>);

impl OpenProjects {
    /// Claims `path` for `holder`. Refused, naming who has it, when the
    /// other side of this process does or another process does; claiming
    /// again what one already holds is fine.
    pub fn claim(&self, path: &str, holder: Holder) -> Result<(), Refusal> {
        let key = key_of(path);
        let mut open = self
            .0
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        match open.get(&key) {
            Some(claim) if claim.holder != holder => Err(Refusal::Here(claim.holder)),
            Some(_) => Ok(()),
            None => {
                let role = match holder {
                    Holder::Window => "window",
                    Holder::Api => "api",
                };
                let lock = match lock::ProjectLock::acquire(Path::new(path), role) {
                    Ok(lock) => Some(lock),
                    Err(lock::LockError::Held(owner)) => return Err(Refusal::Elsewhere(owner)),
                    // A folder that will not take the file: a read-only
                    // one, which nobody can save over anyway.
                    Err(lock::LockError::Io(_)) => None,
                };
                open.insert(
                    key,
                    Claim {
                        holder,
                        _lock: lock,
                    },
                );
                Ok(())
            }
        }
    }

    /// Gives `path` back, whoever had it.
    pub fn release(&self, path: &str) {
        let key = key_of(path);
        self.0
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .remove(&key);
    }

    /// Who has `path` open, if anyone.
    pub fn holder(&self, path: &str) -> Option<Holder> {
        let key = key_of(path);
        self.0
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .get(&key)
            .map(|claim| claim.holder)
    }
}

/// The dispatcher: the open sessions and the services behind them.
pub struct Api {
    dirs: AppDirs,
    /// Open projects by canonical folder path.
    sessions: BTreeMap<String, Session>,
    /// Where this API may write: a created project, an instantiated
    /// template, an export or a preview file lands under one of these.
    /// Empty means anywhere, for the process's own owner at a terminal.
    roots: Vec<PathBuf>,
    /// Which project folders are open on this machine, across this API
    /// and a window it is embedded in.
    open: OpenProjects,
    titles: Titles,
    cutouts: Arc<Cutouts>,
    stabilizers: Arc<Stabilizers>,
    monitor: Monitor,
    exporter: Exporter,
    events: EventSink,
    jobs: Jobs,
    /// Every job's last known state and each running one's stop flag, fed
    /// by the events on their way to `events`.
    book: Arc<job::Book>,
    /// [`VersionInfo::capabilities`], in the order they were added.
    capabilities: Vec<String>,
}

/// A way to stop the jobs of one [`Api`] from any thread, without waiting
/// for its thread to be free: what a server that is shutting down calls
/// before it waits for that thread. Cheap to clone.
#[derive(Clone)]
pub struct Stopper {
    book: Arc<job::Book>,
    cutouts: Arc<Cutouts>,
}

impl Stopper {
    /// Asks every job this API started to stop at its next frame - its
    /// own and no other, even where the export slot is shared with a
    /// window. Each then ends with [`ErrorCode::Cancelled`]. How many
    /// were running.
    pub fn cancel_all(&self) -> usize {
        let running = self.book.cancel_all();
        if running > 0 {
            // A job still finding masks is in the analysis, not the
            // render; the analysis is this API's own.
            self.cutouts.cancel();
        }
        running
    }
}

impl Api {
    /// An API over this machine's app directories, reporting its jobs
    /// through `events`.
    pub fn new(events: EventSink) -> Result<Api, String> {
        Ok(Api::with_dirs(AppDirs::locate()?, events))
    }

    /// An API over the given directories: a test's scratch, or an embedder
    /// with a home of its own.
    pub fn with_dirs(dirs: AppDirs, events: EventSink) -> Api {
        let book = Arc::new(job::Book::default());
        let events: EventSink = {
            let book = Arc::clone(&book);
            Arc::new(move |event: Event| {
                book.record(&event);
                events(event);
            })
        };
        Api {
            book,
            titles: Titles::new(&dirs),
            cutouts: Arc::new(Cutouts::new(&dirs.data)),
            stabilizers: Arc::new(Stabilizers::new()),
            monitor: Monitor::new(),
            exporter: Exporter::new(),
            sessions: BTreeMap::new(),
            roots: Vec::new(),
            open: OpenProjects::default(),
            events,
            jobs: Jobs::default(),
            dirs,
            capabilities: CAPABILITIES.iter().map(|name| (*name).to_owned()).collect(),
        }
    }

    /// The directories this API works under.
    pub fn dirs(&self) -> &AppDirs {
        &self.dirs
    }

    /// Adds a name to [`VersionInfo::capabilities`]: what the transport
    /// or embedder around this API serves that the API cannot know of
    /// itself, such as the sockets it is listening on. A name already
    /// there is not repeated.
    pub fn add_capability(&mut self, name: &str) {
        if !self.capabilities.iter().any(|known| known == name) {
            self.capabilities.push(name.to_owned());
        }
    }

    /// What stops this API's jobs from another thread; see [`Stopper`].
    pub fn stopper(&self) -> Stopper {
        Stopper {
            book: Arc::clone(&self.book),
            cutouts: Arc::clone(&self.cutouts),
        }
    }

    /// [`Request::ExportStatus`].
    pub fn job_status(&mut self, job: &str) -> Result<JobStatus, ApiError> {
        self.jobs.reap(&self.book);
        self.book.status(job).ok_or_else(|| {
            ApiError::new(
                ErrorCode::NotFound,
                format!("no job {job}: it never ran, or ended long ago"),
            )
        })
    }

    /// The export slot, for an embedder that shares it with a window.
    pub fn exporter(&self) -> Exporter {
        self.exporter.clone()
    }

    /// Takes an embedder's export slot in place of its own, so "one export
    /// at a time" holds across a window and this API together.
    pub fn share_exporter(&mut self, exporter: Exporter) {
        self.exporter = exporter;
    }

    /// Takes an embedder's register of open projects in place of its own,
    /// so a folder the window has open is refused here, and the other way
    /// round.
    pub fn share_open_projects(&mut self, open: OpenProjects) {
        self.open = open;
    }

    /// Confines every write to `roots`: from here on a created project, an
    /// instantiated template, an export and a preview file must land under
    /// one of them, and any other path is `refused`. Reads - a probe, a
    /// project opened by path - are not confined. An empty list confines
    /// nothing, which is right for the process's own owner at a terminal
    /// and wrong for a socket.
    pub fn restrict_writes_to(&mut self, roots: Vec<PathBuf>) {
        self.roots = roots
            .into_iter()
            .map(|root| root.canonicalize().unwrap_or(root))
            .collect();
    }

    /// The roots writes are confined to; empty when they are not.
    pub fn roots(&self) -> &[PathBuf] {
        &self.roots
    }

    /// `path` as somewhere this API may write, or why not.
    fn writable(&self, path: &str) -> Result<(), ApiError> {
        if self.roots.is_empty() {
            return Ok(());
        }
        let outside = || {
            let roots = self
                .roots
                .iter()
                .map(|root| root.display().to_string())
                .collect::<Vec<_>>()
                .join(", ");
            ApiError::new(
                ErrorCode::Refused,
                format!("{path} is outside where this API writes ({roots})"),
            )
        };
        let given = Path::new(path);
        // A `..` past the part of the path that exists cannot be resolved
        // and would walk out of a root on paper while staying under it in
        // this check; there is no reason a caller needs one.
        if given
            .components()
            .any(|part| matches!(part, std::path::Component::ParentDir))
        {
            return Err(outside());
        }
        let target = resolved(given);
        if self.roots.iter().any(|root| target.starts_with(root)) {
            Ok(())
        } else {
            Err(outside())
        }
    }

    /// How many jobs are still running.
    pub fn running(&mut self) -> usize {
        self.jobs.reap(&self.book);
        self.jobs.threads.len()
    }

    /// Waits for every running job to end. A transport calls this before
    /// it exits, so an export begun on its last line still finishes.
    pub fn finish(&mut self) {
        self.jobs.finish();
    }

    /// Runs one request. The response is what the request is worth; a job
    /// it begins reports through the sink from then on.
    pub fn dispatch(&mut self, request: Request) -> Response {
        self.jobs.reap(&self.book);
        self.run(request).into()
    }

    fn run(&mut self, request: Request) -> Result<Reply, ApiError> {
        let view = |view: EditorView| Ok(Reply::View(Box::new(view)));
        match request {
            Request::Version => Ok(Reply::Version(self.version())),
            Request::PipelineRun { spec } => Ok(Reply::Pipeline(self.pipeline(&spec, |_| {})?)),
            Request::ProjectCreate {
                location,
                name,
                video,
                media,
                language,
            } => {
                let video = match (video, media) {
                    (Some(video), _) => video,
                    (None, Some(media)) => Self::settings_of(&media)?,
                    (None, None) => VideoSettings::default(),
                };
                view(self.create(&location, &name, video, language.as_deref().unwrap_or(""))?)
            }
            Request::ProjectOpen { path } => view(self.open(&path)?),
            Request::ProjectClose { path, save } => {
                self.close(&path, save)?;
                Ok(Reply::Done(Done {}))
            }
            Request::ProjectList => Ok(Reply::Projects(self.recents())),
            Request::ProjectGet { path } => view(self.session(&path)?.view()),
            Request::ProjectDocument { path } => {
                Ok(Reply::Document(self.session(&path)?.document()))
            }
            Request::ProjectSave { path, name } => {
                self.save(&path, name.as_deref())?;
                Ok(Reply::Done(Done {}))
            }
            Request::ProjectSetVideo { path, video } => {
                view(self.session_mut(&path)?.set_video(video).map_err(refused)?)
            }
            Request::ProjectSetCover { path, at } => {
                view(self.session_mut(&path)?.set_cover(at).map_err(refused)?)
            }
            Request::EditApply { path, command } => view(self.apply(&path, *command)?),
            Request::EditUndo { path } => view(self.session_mut(&path)?.undo()),
            Request::EditRedo { path } => view(self.session_mut(&path)?.redo()),
            Request::SilenceCut {
                path,
                clip_id,
                threshold_db,
                min_silence,
                padding,
            } => self.silence_cut(
                &path,
                clip_id.as_deref(),
                threshold_db,
                min_silence,
                padding,
            ),
            Request::CaptionsRun { path, clip_id, model_id, language, confirm_arabic } => {
                Ok(Reply::Captions(self.captions(
                    &path,
                    clip_id.as_deref(),
                    model_id.as_deref(),
                    language.as_deref(),
                    confirm_arabic,
                )?))
            }
            Request::MediaProbe { path } => {
                Ok(Reply::Media(media::probe(&path).map_err(ApiError::failed)?))
            }
            Request::MediaImport { path, file } => view(self.import(&path, &file)?),
            Request::CatalogueList { kind } => Ok(Reply::Packages(catalogue(kind.as_deref())?)),
            Request::TemplateList => Ok(Reply::Templates(templates::list(&self.dirs.config))),
            Request::TemplateInstantiate {
                template,
                location,
                name,
                fills,
            } => view(self.instantiate(&template, &location, &name, fills)?),
            Request::TemplateSave { path, name } => {
                Ok(Reply::Template(self.save_template(&path, &name)?))
            }
            Request::ExportRun { path, spec } => Ok(Reply::Started(self.export(&path, &spec)?)),
            Request::ExportCancel { job } => {
                self.cancel(&job)?;
                Ok(Reply::Done(Done {}))
            }
            Request::ExportStatus { job } => Ok(Reply::Job(self.job_status(&job)?)),
            Request::PreviewFrame {
                path,
                time,
                output,
                width,
                height,
            } => {
                let size = width.zip(height);
                match output {
                    Some(output) => Ok(Reply::Written(self.frame(&path, time, &output, size)?)),
                    None => Ok(Reply::Picture(self.picture(&path, time, size)?)),
                }
            }
        }
    }

    /// [`Request::Version`].
    pub fn version(&self) -> VersionInfo {
        VersionInfo {
            api_version: API_VERSION.to_owned(),
            concat: env!("CARGO_PKG_VERSION").to_owned(),
            dirs: Dirs::from(&self.dirs),
            capabilities: {
                let mut capabilities = self.capabilities.clone();
                if self.monitor.has_gpu() {
                    capabilities.push("gpu".to_owned());
                }
                capabilities
            },
        }
    }

    
    /// The longest a caption stays on screen. Past this the reader has lost
    /// the line it belongs to: on the shipped Egyptian model eight of nine
    /// captions ran longer than this, one of them 13.2 seconds.
    const CAPTION_SECONDS: f64 = 6.0;
    /// A comma closes a cue that has already run this long. A comma is where
    /// a reader breathes, and it is the only punctuation Arabic whisper
    /// reliably gives - the 13.9-second line that put a clause on screen four
    /// seconds before it was said had commas in it and no full stops.
    const COMMA_SECONDS: f64 = 3.0;
    /// The most words one cue carries, whatever its length.
    const CAPTION_WORDS: usize = 12;

    /// Join Whisper segments into spoken sentences before laying out caption cues.
    fn caption_lines(segments: &[concat_speech::transcribe::Segment]) -> Vec<(String, f64, f64)> {
        let mut out = Vec::new();
        let mut pending: Option<(String, f64, f64)> = None;
        for segment in segments {
            let words: Vec<_> = segment.text.split_whitespace().collect();
            let weights: Vec<_> = words.iter().map(|word| word.chars().count() + 1).collect();
            let total = weights.iter().sum::<usize>() as f64;
            let span = segment.end - segment.start;
            let mut before = 0;
            for (word, weight) in words.into_iter().zip(weights) {
                let from = segment.start + span * before as f64 / total;
                before += weight;
                let to = segment.start + span * before as f64 / total;
                // A new utterance after a pause is a new caption even when the
                // transcriber omitted punctuation.
                if pending.as_ref().is_some_and(|(_, _, end)| from - end > 1.0) {
                    out.extend(pending.take());
                }
                // A cue that has run past its length closes here, at the word
                // where it crosses. This is a timing change and nothing else:
                // every word keeps its place in the order and the cues still
                // cover the segment end to end, with no gap and no overlap.
                if pending.as_ref().is_some_and(|(text, start, _)| {
                    !text.is_empty()
                        && (to - *start > Self::CAPTION_SECONDS
                            || text.split_whitespace().count() >= Self::CAPTION_WORDS)
                }) {
                    out.extend(pending.take());
                }
                let (text, _, end) = pending.get_or_insert_with(|| (String::new(), from, to));
                if !text.is_empty() {
                    text.push(' ');
                }
                text.push_str(word);
                *end = to;
                let ending = word.trim_end_matches(['"', '\u{201d}', '\u{00bb}', '\'', ')', ']']);
                if ending.ends_with(['.', '!', '?', '؟', '。', '！', '？']) {
                    out.extend(pending.take());
                } else if ending.ends_with(['،', ','])
                    && pending.as_ref().is_some_and(|(_, start, end)| end - *start >= Self::COMMA_SECONDS)
                {
                    // A comma is a place to breathe, so a cue that has already
                    // run a few seconds closes there rather than running on to
                    // the cap.
                    out.extend(pending.take());
                }
            }
        }
        out.extend(pending);
        out
    }

    /// Fit words into rows before putting two rows at most in each cue.
    fn caption_rows(sentence: &str, mut fits: impl FnMut(&str) -> Result<bool, ApiError>) -> Result<Vec<String>, ApiError> {
        let mut rows = Vec::new();
        let mut row = String::new();
        let mut count = 0;
        for word in sentence.split_whitespace() {
            let trial = if row.is_empty() { word.to_owned() } else { format!("{row} {word}") };
            if count > 0 && (count == 7 || !fits(&trial)?) {
                rows.push(std::mem::replace(&mut row, word.to_owned()));
                count = 1;
            } else {
                row = trial;
                count += 1;
            }
        }
        if !row.is_empty() { rows.push(row); }
        Ok(rows)
    }

    // start on timeline, start in source, duration on timeline, speed
    fn caption_ranges(from: f64, to: f64, pieces: &[(f64, f64, f64, f64)]) -> Vec<(f64, f64)> {
        let mut spans: Vec<(f64, f64)> = Vec::new();
        for &(at, src, duration, speed) in pieces {
            if speed <= 0.0 || duration <= 0.0 {
                continue;
            }
            let start = from.max(src);
            let end = to.min(src + duration * speed);
            if end <= start {
                continue;
            }
            let start = at + (start - src) / speed;
            let end = at + (end - src) / speed;
            match spans.last_mut() {
                // The cut closed the gap; keep the same title on screen.
                Some(last) if start <= last.1 + 0.001 => last.1 = last.1.max(end),
                _ => spans.push((start, end)),
            }
        }
        spans.retain(|(start, end)| end - start >= 0.05);
        spans
    }

/// [`Request::CaptionsRun`]: transcribe a clip's take and lay the words
    /// on the timeline as captions, as one undo step.
    ///
    /// The take is the media behind the clip, read once, and every piece of
    /// that media on the timeline gets the lines that fall in it: after a
    /// silence cut the take is many clips, and a line has to land where its
    /// piece sits, not where the file has it. The model downloads itself on
    /// first use into the app's data folder and the reply says so.
    pub fn captions(
        &mut self,
        path: &str,
        clip_id: Option<&str>,
        model_id: Option<&str>,
        language: Option<&str>,
        confirm_arabic: bool,
    ) -> Result<CaptionsReport, ApiError> {
        // An Arabic request that names no model gets the Egyptian medium:
        // 54.8% word error against Small's 70.1% on the same 90-second ArzEn
        // take, measured inside this program. It hears 168 of the take's 177
        // words where Small hears 155, so it drops less as well as mishears
        // less. The price is one 1.5 GB download the first time and a slower
        // pass; Small stays in the list for anyone who wants the quicker one.
        // Everything that is not Arabic keeps the large model.
        //
        // What the slower pass costs, measured on that same take with the
        // CPU build of whisper-cli on the Windows runner, two passes each:
        // Small 48.7 s and 49.0 s of compute, the Egyptian medium 136.6 s
        // and 136.9 s. That is 32.6 s of compute per minute of audio for
        // Small and 91.2 s for the Egyptian medium - 2.8 times the work for
        // 15.3 points less error. Inside the program the two passes took
        // 253 s and 744 s end to end; the 491 s between them is not all
        // compute, since the 1.5 GB download is in the first number and not
        // in these. A minute of Egyptian speech therefore costs about a
        // minute and a half of drawing on a CPU-only machine.
        let arabic = language.is_some_and(|code| code.to_ascii_lowercase().starts_with("ar"));
        let model = model_id
            // The code-switching Turbo for Arabic, not the Egyptian medium:
            // on the shared ruler it is 42.9% against the medium's 54.8%, and
            // the difference in kind is the one that matters - it leaves his
            // English words as English where the medium writes them in
            // Arabic letters. The medium stays selectable by id, because the
            // measurement was on a corpus interview and his own material may
            // behave differently.
            .unwrap_or(if arabic { "turbo-egyptian-cs-q5_0" } else { "large-v3-turbo-q5_0" })
            .to_owned();
        let (clip_id, file, stream, pieces) = {
            let session = self.session(path)?;
            let project = session.project();
            let active = project.active();
            let clip = match clip_id {
                Some(id) => active.clips.iter().find(|c| c.id == id),
                None => active.clips.iter().find(|c| c.kind == ClipKind::Video),
            }
            .ok_or_else(|| {
                ApiError::new(ErrorCode::NotFound, "no clip with that id is on the timeline".to_owned())
            })?;
            let media = project.media_by_id(&clip.media_id).ok_or_else(|| {
                ApiError::new(ErrorCode::NotFound, "that clip has no media behind it".to_owned())
            })?;
            // Every piece of the same media, in timeline order: where each
            // stretch of the file is heard.
            let mut pieces: Vec<(f64, f64, f64, f64)> = active
                .clips
                .iter()
                .filter(|c| c.media_id == clip.media_id && c.kind == ClipKind::Video)
                .map(|c| {
                    let speed = if c.speed.abs() < 1e-6 { 1.0 } else { c.speed };
                    (c.start, c.source_start, c.duration, speed)
                })
                .collect();
            pieces.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
            (clip.id.clone(), media.path.clone(), clip.audio_stream, pieces)
        };
        if pieces.is_empty() {
            return Err(ApiError::new(ErrorCode::NotFound, "the clip covers no time".to_owned()));
        }
        let file_from = pieces.iter().map(|p| p.1).fold(f64::INFINITY, f64::min);
        let file_to = pieces.iter().map(|p| p.1 + p.2 * p.3).fold(0.0_f64, f64::max);

        let dirs = self.dirs.clone();
        let model_path = dirs.data.join("whisper-models").join(format!("ggml-{model}.bin"));
        let downloaded = !model_path.is_file();
        let transcriber = concat_speech::Transcriber::new();
        if downloaded {
            log::info!("captions: downloading the transcriber model {model}");
            transcriber
                .download_model(&dirs, &model, |_progress| {})
                .map_err(ApiError::failed)?;
        }
        let heard_language = language
            .map(str::to_owned)
            .or_else(|| (!concat_speech::transcribe::english_only(&model)).then(|| "auto".to_owned()));

        // No prompt for Arabic. An Egyptian Arabic prompt naming the dialect
        // and its everyday words was measured on the ArzEn Egyptian fixture
        // (177 reference words, 90 s) and made every model worse: Base
        // 87.0% -> 88.1%, Small 70.1% -> 74.0%, Large v3 Turbo 81.4% ->
        // 92.1% word error. So the field stays plumbed for a prompt that is
        // measured to help, and nothing is put in the model's mouth until
        // one is.
        let initial_prompt: Option<String> = None;

        // One pass over the take. Whisper is loaded once and reads it the
        // way it reads: a second call costs minutes of setup for every half
        // minute of sound, which on a ten-minute lecture is most of an hour.
        let mut segments = Vec::new();
        let mut offset = file_from;
        while offset < file_to - 1e-6 {
            let span = (file_to - offset).min(300.0);
            let request = concat_speech::transcribe::TranscribeRequest {
                path: file.clone(),
                audio_stream: stream,
                source_start: offset,
                window: span,
                model_id: model.clone(),
                language: heard_language.clone(),
                initial_prompt: initial_prompt.clone(),
            };
            let heard_here = transcriber
                .transcribe(&dirs, &request, |_stage| {})
                .map_err(ApiError::failed)?;
            for mut segment in heard_here {
                segment.start += offset;
                segment.end += offset;
                segments.push(segment);
            }
            log::info!(
                "captions: {offset:.1}s..{:.1}s of the take heard {} line(s) so far",
                offset + span,
                segments.len()
            );
            offset += span;
        }

        // What whisper heard, as it said it. Arabic is the one language we
        // have measured and know to be unreliable: 17.93% of the words wrong
        // on read Arabic, 70.06% with Small and 81.36% with Large on a real
        // Egyptian interview against a human transcript. Captions that are
        // wrong are worse than none on a client's film, so the caller is
        // asked first and nothing is written without its yes.
        let heard = segments.iter().find_map(|segment| segment.language.clone());
        let arabic = heard
            .as_deref()
            .is_some_and(|code| code.to_ascii_lowercase().starts_with("ar"));
        if arabic && !confirm_arabic {
            return Err(ApiError::new(
                ErrorCode::Confirmation,
                "the speech is Arabic, and our transcription is not reliable there yet: about 18% of the words wrong on read Arabic and about 70% on Egyptian speech. Add captions anyway? They are marked as needing review.",
            ));
        }
        if arabic {
            log::info!(
                "captions: Arabic heard ({}) - the captions are marked as needing review",
                heard.as_deref().unwrap_or("ar")
            );
        }

        // Measure rows with the actual title font so automatic wrapping
        // cannot make a third line on a narrow portrait frame.
        let (project, video) = {
            let session = self.session(path)?;
            (session.project().clone(), session.video())
        };
        let base = concat_project::model::TextStyle {
            font_family: "Hanken Grotesk".to_owned(),
            font_size: 0.04,
            font_weight: 600.0,
            line_height: 1.12,
            ..Default::default()
        };
        let width_limit = 0.88 * f64::from(video.width);
        let (mut commands, mut text, mut sentences) = (Vec::new(), Vec::new(), 0);
        for (said, from, to) in Self::caption_lines(&segments) {
            let rows = Self::caption_rows(&said, |line| {
                let style = concat_project::model::TextStyle { content: line.to_owned(), ..base.clone() };
                let (width, _) = self.titles.unwrapped_size(&project, &style, video.height).map_err(ApiError::failed)?;
                Ok(f64::from(width) <= width_limit)
            })?;
            let num_cues = rows.len().div_ceil(2);
            let cue_time = (to - from) / num_cues.max(1) as f64;
            let mut sentence_placed = false;
            for (index, pair) in rows.chunks(2).enumerate() {
                let begin = from + index as f64 * cue_time;
                let finish = if index + 1 == num_cues { to } else { begin + cue_time };
                let ranges = Self::caption_ranges(begin, finish, &pieces);
                if ranges.is_empty() { continue; }
                let content = pair.join("\n");
                let mut style = concat_project::model::TextStyle { content: content.clone(), ..base.clone() };
                // The important word of the line is the one made bigger;
                // see caption_emphasis. An emphasis that would run past the
                // frame's safe width, or re-wrap the line into a row the
                // caption never had, gives way to the smaller step and then
                // to no emphasis at all, so the caption keeps the shape the
                // wrapping chose for it.
                let (rows, width) = self.titles
                    .rows_and_width(&project, &style, video.width, video.height)
                    .map_err(ApiError::failed)?;
                let plain = concat_project::caption_emphasis::Fit { width: f64::from(width), rows };
                let mut measure = |scale: f64, style: &mut concat_project::model::TextStyle| {
                    style.runs = concat_project::caption_emphasis::runs_for(&content, scale);
                    self.titles
                        .rows_and_width(&project, style, video.width, video.height)
                        .map(|(rows, width)| concat_project::caption_emphasis::Fit {
                            width: f64::from(width),
                            rows,
                        })
                        .map_err(ApiError::failed)
                };
                let at_scale = measure(concat_project::caption_emphasis::SCALE, &mut style)?;
                let at_narrow = measure(concat_project::caption_emphasis::NARROW_SCALE, &mut style)?;
                match concat_project::caption_emphasis::scale_that_fits(plain, at_scale, at_narrow, width_limit) {
                    Some(scale) => {
                        style.runs = concat_project::caption_emphasis::runs_for(&content, scale);
                    }
                    None => {
                        // No emphasis: the line is the line it was, and only
                        // an unusually wide one is shrunk, as before.
                        style.runs.clear();
                        if plain.width > width_limit {
                            style.font_size *= width_limit / plain.width;
                        }
                    }
                }
                let (_, height) = self.titles.unwrapped_size(&project, &style, video.height).map_err(ApiError::failed)?;
                // Bottom of the text box at 91%, leaving 8% clear plus 1%
                // for shadow and descenders. Positive offsets move down.
                let offset = 0.41 - f64::from(height) / (2.0 * f64::from(video.height));
                for (start, end) in ranges {
                    commands.push(Command::AddTextClip {
                        track_id: None, above: true, start, style: Some(style.clone()),
                        duration: Some(end - start), offset_y: Some(offset),
                    });
                }
                sentence_placed = true;
                text.push(content);
            }
            if sentence_placed { sentences += 1; }
        }
        let captions = text.len();
        let view = if commands.is_empty() {
            self.session(path)?.view()
        } else {
            self.apply(path, Command::Batch { commands })?
        };
        Ok(CaptionsReport {
            clip_id,
            file,
            model,
            downloaded,
            segments: segments.len(),
            sentences,
            captions,
            text,
            language: heard,
            needs_review: arabic,
            view: Box::new(view),
        })
    }

    /// [`Request::SilenceCut`]: measure a clip's sound and cut the silence
    /// out of the take, as one undo step.
    ///
    /// The measurement is the file's own sound, read through the same
    /// decoder the waveform uses; the cut is [`Command::CutSilences`], which
    /// splits each span's ends, removes what lies between and closes the
    /// hole. Nothing is cut outside the clip, and a clip with no sound is
    /// reported as such rather than cut.
    pub fn silence_cut(
        &mut self,
        path: &str,
        clip_id: Option<&str>,
        threshold_db: Option<f64>,
        min_silence: Option<f64>,
        padding: Option<f64>,
    ) -> Result<Reply, ApiError> {
        let settings = concat_host::silence::SilenceSettings {
            threshold_db: threshold_db.unwrap_or(-35.0),
            min_silence: min_silence.unwrap_or(0.5),
            padding: padding.unwrap_or(0.1),
        };
        if !settings.is_sane() {
            return Err(ApiError::new(
                ErrorCode::Invalid,
                "thresholdDb -90 to 0, minSilence 0.05 to 10, padding 0 to 1".to_owned(),
            ));
        }
        let (clip_id, file, start, duration, source_start, speed, before) = {
            let session = self.session(path)?;
            let project = session.project();
            let active = project.active();
            let clip = match clip_id {
                Some(id) => active.clips.iter().find(|c| c.id == id),
                None => active.clips.iter().find(|c| c.kind == ClipKind::Video),
            }
            .ok_or_else(|| {
                ApiError::new(
                    ErrorCode::NotFound,
                    "no clip with that id is on the timeline".to_owned(),
                )
            })?;
            let media = project.media_by_id(&clip.media_id).ok_or_else(|| {
                ApiError::new(
                    ErrorCode::NotFound,
                    "that clip has no media behind it".to_owned(),
                )
            })?;
            (
                clip.id.clone(),
                media.path.clone(),
                clip.start,
                clip.duration,
                clip.source_start,
                if clip.speed.abs() < 1e-6 { 1.0 } else { clip.speed },
                active
                    .clips
                    .iter()
                    .map(|c| c.start + c.duration)
                    .fold(0.0_f64, f64::max),
            )
        };
        let measured = concat_host::silence::detect(std::path::Path::new(&file), settings)
            .map_err(|why| ApiError::new(ErrorCode::Failed, why))?;
        // The file's seconds are the timeline's: a clip that starts 3 s in and
        // begins 2 s into its file maps file second 2 to timeline second 3.
        let end = start + duration;
        let mut spans = Vec::new();
        for span in measured {
            let a = start + (span.start - source_start) / speed;
            let b = start + (span.end - source_start) / speed;
            let a = a.max(start);
            let b = b.min(end);
            if b - a >= 0.05 {
                spans.push(concat_project::commands::silence_cut::SilentSpan { start: a, end: b });
            }
        }
        let count = spans.len();
        let removed_seconds: f64 = spans.iter().map(|s| s.end - s.start).sum();
        // One command per 400 pauses, latest first, so a lecture longer than
        // one cut takes is still cut whole and still undoes in one step.
        let view = self.apply(
            path,
            concat_project::commands::silence_cut::cut(vec![clip_id.clone()], spans.clone()),
        )?;
        let after = view
            .project
            .active()
            .clips
            .iter()
            .map(|c| c.start + c.duration)
            .fold(0.0_f64, f64::max);
        Ok(Reply::Silence(SilenceCutReport {
            clip_id,
            file,
            threshold_db: settings.threshold_db,
            min_silence: settings.min_silence,
            padding: settings.padding,
            spans: spans
                .iter()
                .map(|s| Span { start: s.start, end: s.end })
                .collect(),
            count,
            removed_seconds,
            duration_before: before,
            duration_after: after,
            view: Box::new(view),
        }))
    }

    /// The frame and rate a project made from this clip starts with: the
    /// picture's own size and its own exact rate. The window's sheet does the
    /// same with a file dropped on it.
    fn settings_of(media: &str) -> Result<VideoSettings, ApiError> {
        let summary = concat_host::media::probe(media).map_err(ApiError::failed)?;
        let (width, height, rate_num, rate_den) =
            concat_host::media::shape(&summary).ok_or_else(|| {
                ApiError::new(
                    ErrorCode::Invalid,
                    format!("{media} has no picture to take a frame and a rate from"),
                )
            })?;
        Ok(VideoSettings {
            width,
            height,
            rate_num,
            rate_den,
            ..VideoSettings::default()
        })
    }

    /// [`Request::ProjectCreate`]: the folder, its manifest, and a session
    /// on it, remembered in recents like a project the window made.
    pub fn create(
        &mut self,
        location: &str,
        name: &str,
        video: VideoSettings,
        language: &str,
    ) -> Result<EditorView, ApiError> {
        self.writable(location)?;
        let info = projects::create(
            location,
            name,
            video.width,
            video.height,
            video.rate_num,
            video.rate_den,
            video.canvas,
            language
        )
        .map_err(ApiError::failed)?;
        self.adopt(info)
    }

    /// [`Request::ProjectOpen`].
    pub fn open(&mut self, path: &str) -> Result<EditorView, ApiError> {
        let key = key_of(path);
        if let Some(session) = self.sessions.get(&key) {
            return Ok(session.view());
        }
        let info = projects::open(path).map_err(ApiError::failed)?;
        self.adopt(info)
    }

    /// Opens a session on a project the host just described and puts it at
    /// the front of the recents list.
    fn adopt(&mut self, info: ProjectInfo) -> Result<EditorView, ApiError> {
        if let Err(refusal) = self.open.claim(&info.path, Holder::Api) {
            // A window holding it is the case an agent meets: say how to
            // go through that window instead of around it.
            let how = match &refusal {
                Refusal::Elsewhere(owner) if owner.role == "window" => {
                    ". To work on it from an agent, turn on Settings > Automation in that window and run the agent with `concat --mcp window`; the project on screen stays the window's until live mode lands"
                }
                Refusal::Elsewhere(_) => ". Close it there first",
                Refusal::Here(_) => "",
            };
            return Err(ApiError::new(
                ErrorCode::Refused,
                format!("{} is {refusal}{how}", info.path),
            ));
        }
        let session = match Session::open_info(&info) {
            Ok(session) => session,
            Err(error) => {
                self.open.release(&info.path);
                return Err(ApiError::failed(error));
            }
        };
        // Recents are a convenience for the launch screen; a machine whose
        // config folder cannot be written still edits.
        let _ = projects::remember(&self.dirs.config, &info);
        let view = session.view();
        self.sessions.insert(key_of(&info.path), session);
        Ok(view)
    }

    /// [`Request::ProjectClose`].
    pub fn close(&mut self, path: &str, save: bool) -> Result<(), ApiError> {
        if save {
            self.save(path, None)?;
        }
        let closed = self
            .sessions
            .remove(&key_of(path))
            .map(drop)
            .ok_or_else(|| not_open(path));
        if closed.is_ok() {
            self.open.release(path);
        }
        closed
    }

    /// [`Request::ProjectList`].
    pub fn recents(&self) -> Vec<ProjectInfo> {
        projects::list(&self.dirs.config)
    }

    /// [`Request::ProjectSave`].
    pub fn save(&mut self, path: &str, name: Option<&str>) -> Result<(), ApiError> {
        self.session_mut(path)?.save(name).map_err(ApiError::failed)
    }

    /// [`Request::EditApply`].
    pub fn apply(&mut self, path: &str, command: Command) -> Result<EditorView, ApiError> {
        self.session_mut(path)?.apply(command).map_err(refused)
    }

    /// [`Request::MediaImport`]: the probe and the add, as one.
    pub fn import(&mut self, path: &str, file: &str) -> Result<EditorView, ApiError> {
        let item = media::probe(file).map_err(ApiError::failed)?.to_new_media();
        self.apply(path, Command::AddMedia { item })
    }

    /// [`Request::TemplateInstantiate`].
    pub fn instantiate(
        &mut self,
        template: &str,
        location: &str,
        name: &str,
        fills: Vec<Fill>,
    ) -> Result<EditorView, ApiError> {
        self.writable(location)?;
        // Every file is probed before anything is made, so a bad path
        // refuses the whole request rather than leaving a folder behind.
        let fills = fills
            .into_iter()
            .map(|fill| {
                Ok(SlotFill {
                    media_id: fill.media_id,
                    item: media::probe(&fill.file)
                        .map_err(ApiError::failed)?
                        .to_new_media(),
                })
            })
            .collect::<Result<Vec<SlotFill>, ApiError>>()?;
        let info =
            templates::instantiate(template, location, name, fills).map_err(ApiError::failed)?;
        self.adopt(info)
    }

    /// [`Request::TemplateSave`].
    pub fn save_template(
        &mut self,
        path: &str,
        name: &str,
    ) -> Result<concat_host::templates::TemplateInfo, ApiError> {
        let session = self.session(path)?;
        templates::save(
            &self.dirs.config,
            &session.document(),
            &session.settings(),
            session.path(),
            name,
        )
        .map_err(ApiError::failed)
    }

    /// [`Request::ExportRun`]: what the window's Export sheet does, in its
    /// order, on a thread of its own. Masks first, because the frame loop
    /// reads whatever is in the project's cache and draws the picture as
    /// shot where there is none; then the render, with the titles already
    /// painted here and rejoining the clip list as stills.
    pub fn export(&mut self, path: &str, spec: &ExportSpec) -> Result<Started, ApiError> {
        self.writable(&spec.output)?;
        let session = self.session(path)?;
        if session.project().active().clips.is_empty() {
            return Err(ApiError::new(
                ErrorCode::Refused,
                "There is nothing on the timeline to export",
            ));
        }
        let settings = session.settings();
        let (width, height) = checked_size(
            spec.width.unwrap_or(settings.width),
            spec.height.unwrap_or(settings.height),
        )?;
        if let Some(crf) = spec.crf
            && crf > MAX_CRF
        {
            return Err(ApiError::invalid(format!("crf {crf} is over {MAX_CRF}")));
        }
        let rate_num = spec.rate_num.unwrap_or(settings.rate_num);
        let rate_den = spec.rate_den.unwrap_or(settings.rate_den);
        checked_rate(rate_num, rate_den)?;
        let hdr = session.video().color_space.is_hdr() && spec.hdr.unwrap_or(true);
        let codec = match spec.codec.as_deref() {
            None if hdr => export::VideoCodec::Hevc,
            None => export::VideoCodec::H264,
            Some(name) => export::VideoCodec::parse(name).ok_or_else(|| {
                ApiError::invalid(format!(
                    "unknown codec {name:?}: h264, hevc, av1, prores-4444 or vp9-alpha"
                ))
            })?,
        };
        if hdr && codec == export::VideoCodec::H264 {
            return Err(ApiError::invalid(
                "H.264 does not carry HDR: hevc or av1, or hdr false for SDR".to_owned(),
            ));
        }
        let color_range = match spec.color_range.as_deref() {
            None => export::ColorRange::Limited,
            Some(name) => export::ColorRange::parse(name).ok_or_else(|| {
                ApiError::invalid(format!("unknown colour range {name:?}: limited or full"))
            })?,
        };
        let host_spec = export::ExportSpec {
            output: spec.output.clone(),
            crf: spec.crf.unwrap_or(DEFAULT_CRF),
            preset: spec
                .preset
                .clone()
                .unwrap_or_else(|| DEFAULT_PRESET.to_owned()),
            codec,
            ten_bit: spec.ten_bit.unwrap_or(false),
            rate_mode: export::RateMode::Vbr,
            bitrate_kbps: 0,
            color_range,
            hdr,
        };

        let project_path = session.path().to_owned();
        let project_dir = PathBuf::from(&project_path);
        let masks: Vec<(String, AnalyseRequest)> =
            Cutouts::requests(session.project(), &project_dir)
                .into_iter()
                .filter(|(_, request)| Cutouts::outstanding(request) != 0)
                .collect();
        let steadies: Vec<(String, StabilizeRequest)> =
            Stabilizers::requests(session.project(), &project_dir)
                .into_iter()
                .filter(|(_, request)| !Stabilizers::outstanding(request).is_empty())
                .collect();
        let titles = self.title_clips(session, width, height);
        let mut request = export::request(session, &host_spec, titles);
        request.width = width;
        request.height = height;
        request.rate_num = rate_num;
        request.rate_den = rate_den;

        let slot = self
            .exporter
            .begin()
            .map_err(|message| ApiError::new(ErrorCode::Busy, message))?;
        let started = Started {
            job: self.jobs.mint(),
            path: project_path,
            output: spec.output.clone(),
        };
        self.book.start(
            JobStatus::running(&started.job, &started.path, &started.output),
            slot.cancel_handle(),
        );
        let job = ExportJob {
            name: started.job.clone(),
            path: started.path.clone(),
            request,
            masks,
            cutouts: Arc::clone(&self.cutouts),
            steadies,
            stabilizers: Arc::clone(&self.stabilizers),
            events: Arc::clone(&self.events),
        };
        let book = Arc::clone(&self.book);
        let name = started.job.clone();
        let thread = std::thread::Builder::new()
            .name(format!("export {}", started.job))
            .spawn(move || job.run(slot))
            .map_err(|error| {
                book.abandon(&name);
                ApiError::failed(format!("could not start the export: {error}"))
            })?;
        self.jobs.threads.push((started.job.clone(), thread));
        Ok(started)
    }

    /// [`Request::ExportCancel`].
    pub fn cancel(&mut self, job: &str) -> Result<(), ApiError> {
        self.jobs.reap(&self.book);
        if !self.jobs.threads.iter().any(|(name, _)| name == job) {
            return Err(ApiError::new(
                ErrorCode::NotFound,
                format!("no job {job} is running"),
            ));
        }
        // Whichever phase it is in: the analysis ahead of the render, or
        // the render itself.
        self.cutouts.cancel();
        self.stabilizers.cancel();
        self.exporter.cancel();
        Ok(())
    }

    /// The timeline's titles painted for a `width` × `height` frame, as
    /// the stills that stand in for them.
    fn title_clips(&self, session: &Session, width: u32, height: u32) -> Vec<ExportClip> {
        self.titles
            .clips(session.project(), width, height)
            .into_iter()
            .map(|title| title.clip)
            .collect()
    }

    /// [`Request::PreviewFrame`] with an output: the paused monitor's true
    /// frame, to a file.
    pub fn frame(
        &mut self,
        path: &str,
        time: f64,
        output: &str,
        size: Option<(u32, u32)>,
    ) -> Result<Written, ApiError> {
        self.writable(output)?;
        let (width, height, pixels) = self.pixels(path, time, size)?;
        write_png(Path::new(output), width, height, &pixels)?;
        Ok(Written {
            path: output.to_owned(),
            width,
            height,
        })
    }

    /// [`Request::PreviewFrame`] without one: the same frame, inline.
    pub fn picture(
        &mut self,
        path: &str,
        time: f64,
        size: Option<(u32, u32)>,
    ) -> Result<Picture, ApiError> {
        let (width, height, pixels) = self.pixels(path, time, size)?;
        let mut png = Vec::new();
        encode_png(&mut png, width, height, &pixels)
            .map_err(|error| ApiError::failed(format!("could not encode the frame: {error}")))?;
        Ok(Picture {
            width,
            height,
            png: base64::engine::general_purpose::STANDARD.encode(png),
        })
    }

    /// The composited RGBA frame at `time`.
    fn pixels(
        &mut self,
        path: &str,
        time: f64,
        size: Option<(u32, u32)>,
    ) -> Result<(u32, u32, Vec<u8>), ApiError> {
        let session = self.session(path)?;
        let settings = session.settings();
        let (width, height) = size.unwrap_or((settings.width, settings.height));
        let (width, height) = checked_size(width, height)?;
        let mut clips = session.flattened_clips();
        clips.extend(self.title_clips(session, width, height));
        let pixels = self
            .monitor
            .frame(
                Arc::new(clips),
                &settings,
                FrameSpec {
                    time,
                    width,
                    height,
                    moving: false,
                    proxy: false,
                    color_space: session.video().color_space,
                    canvas: session.video().canvas,
                    nearest: false,
                },
            )
            .map_err(ApiError::failed)?;
        Ok((width, height, pixels))
    }

    fn session(&self, path: &str) -> Result<&Session, ApiError> {
        self.sessions
            .get(&key_of(path))
            .ok_or_else(|| not_open(path))
    }

    fn session_mut(&mut self, path: &str) -> Result<&mut Session, ApiError> {
        self.sessions
            .get_mut(&key_of(path))
            .ok_or_else(|| not_open(path))
    }
}

/// The jobs the API has begun, by name, with the thread each runs on.
#[derive(Default)]
struct Jobs {
    minted: u64,
    threads: Vec<(String, JoinHandle<()>)>,
}

impl Jobs {
    /// The next name.
    fn mint(&mut self) -> String {
        self.minted += 1;
        format!("j{}", self.minted)
    }

    /// Forgets the threads that have ended. One that ended without its
    /// last event - a panic in the render - is booked as failed.
    fn reap(&mut self, book: &job::Book) {
        self.threads.retain(|(name, thread)| {
            let ended = thread.is_finished();
            if ended {
                book.abandon(name);
            }
            !ended
        });
    }

    /// Waits for the rest.
    fn finish(&mut self) {
        for (_, thread) in self.threads.drain(..) {
            let _ = thread.join();
        }
    }
}

/// An export in flight: everything its thread needs, owned.
struct ExportJob {
    name: String,
    path: String,
    request: ExportRequest,
    masks: Vec<(String, AnalyseRequest)>,
    cutouts: Arc<Cutouts>,
    steadies: Vec<(String, StabilizeRequest)>,
    stabilizers: Arc<Stabilizers>,
    events: EventSink,
}

impl ExportJob {
    /// The whole job, start to end, on the thread it is called from. The
    /// slot is held until this returns, so the next export waits its turn.
    fn run(self, slot: concat_host::jobs::Job) {
        let outcome = self
            .masks(&slot)
            .and_then(|()| self.steadies(&slot))
            .and_then(|()| {
                export::run(&self.request, slot.cancel_flag(), |progress| {
                    (self.events)(Event::progress(&self.name, &self.path, progress));
                })
            });
        let event = match outcome {
            Ok(output) => Event::ExportDone {
                job: self.name.clone(),
                path: self.path.clone(),
                output,
                width: self.request.width,
                height: self.request.height,
            },
            Err(message) => Event::ExportFailed {
                job: self.name.clone(),
                path: self.path.clone(),
                error: if slot.cancelled() {
                    ApiError::new(ErrorCode::Cancelled, "The export was cancelled")
                } else {
                    ApiError::failed(message)
                },
            },
        };
        (self.events)(event);
    }

    /// Runs every cutout analysis the timeline still needs, one after the
    /// other, so the render that follows cuts every clip it should.
    fn masks(&self, slot: &concat_host::jobs::Job) -> Result<(), String> {
        for (media_id, request) in &self.masks {
            if slot.cancelled() {
                return Err("cancelled".to_owned());
            }
            self.cutouts.analyse(request, &mut |progress| {
                let (fetching, fraction) = match progress {
                    cutout::Progress::Fetching { received, total } => {
                        (true, received as f32 / total.max(1) as f32)
                    }
                    cutout::Progress::Analysing(fraction) => (false, fraction),
                };
                (self.events)(Event::CutoutProgress {
                    job: self.name.clone(),
                    path: self.path.clone(),
                    media_id: media_id.clone(),
                    fetching,
                    fraction,
                });
            })?;
        }
        Ok(())
    }
}

impl ExportJob {
    /// Measures every stabilized clip's media the timeline still needs,
    /// one after the other, so the render that follows steadies every
    /// clip it should.
    fn steadies(&self, slot: &concat_host::jobs::Job) -> Result<(), String> {
        for (media_id, request) in &self.steadies {
            if slot.cancelled() {
                return Err("cancelled".to_owned());
            }
            self.stabilizers.analyse(request, &mut |fraction| {
                (self.events)(Event::StabilizeProgress {
                    job: self.name.clone(),
                    path: self.path.clone(),
                    media_id: media_id.clone(),
                    fraction,
                });
            })?;
        }
        Ok(())
    }
}

/// [`Request::CatalogueList`]: the built-in packages plus whatever
/// [`Catalogue::install`] added, in id order.
fn catalogue(kind: Option<&str>) -> Result<Vec<PackageInfo>, ApiError> {
    let kind = match kind {
        None => None,
        Some("effect") => Some(Kind::Effect),
        Some("filter") => Some(Kind::Filter),
        Some("audio") => Some(Kind::Audio),
        Some("transition") => Some(Kind::Transition),
        Some("generator") => Some(Kind::Generator),
        Some(other) => {
            return Err(ApiError::invalid(format!(
                "{other:?} is not a kind: effect, filter, audio, transition or generator"
            )));
        }
    };
    let mut packages: Vec<PackageInfo> = Catalogue::builtin()
        .packages()
        .filter(|package| kind.is_none_or(|kind| package.kind() == kind))
        .map(|package| {
            let meta = &package.manifest.effect;
            PackageInfo {
                id: meta.id.clone(),
                name: meta.name.clone(),
                kind: format!("{:?}", meta.kind).to_ascii_lowercase(),
                category: meta.category.clone(),
                description: meta.description.clone(),
                intensity: meta.intensity.clone(),
                params: package
                    .manifest
                    .params
                    .iter()
                    .map(|param| ParamInfo {
                        key: param.key.clone(),
                        label: param.label.clone(),
                        kind: format!("{:?}", param.kind).to_ascii_lowercase(),
                        min: param.min,
                        max: param.max,
                        default: param.default,
                        step: param.step,
                        unit: param.unit.clone(),
                        animate: param.animate,
                        values: param.values.clone(),
                        labels: param.labels.clone(),
                    })
                    .collect(),
            }
        })
        .collect();
    packages.sort_by(|left, right| left.id.cmp(&right.id));
    Ok(packages)
}

/// The key a project folder is held under: its canonical path where the
/// folder exists, so `.` and an absolute spelling of it are one session,
/// and the path as given where it does not yet.
impl Drop for Api {
    /// The register is shared with an embedder that outlives this API:
    /// what it held open is given back.
    fn drop(&mut self) {
        for key in self.sessions.keys() {
            self.open.release(key);
        }
    }
}

/// A frame size a caller may ask for, or why not.
fn checked_size(width: u32, height: u32) -> Result<(u32, u32), ApiError> {
    if width == 0 || height == 0 {
        return Err(ApiError::invalid("A frame needs a width and a height"));
    }
    if width > MAX_SIDE || height > MAX_SIDE {
        return Err(ApiError::invalid(format!(
            "{width}×{height} is over {MAX_SIDE} a side"
        )));
    }
    Ok((width, height))
}

/// A frame rate a caller may ask for, or why not.
fn checked_rate(num: i64, den: i64) -> Result<(), ApiError> {
    if num <= 0 || den <= 0 {
        return Err(ApiError::invalid(
            "A frame rate needs a positive numerator and denominator",
        ));
    }
    if num as f64 / den as f64 > MAX_RATE {
        return Err(ApiError::invalid(format!(
            "{num}/{den} is over {MAX_RATE} frames a second"
        )));
    }
    Ok(())
}

/// `path` with its symlinks resolved as far as it exists: the deepest
/// ancestor that is there, canonicalised, with the rest appended. A file
/// not written yet still says where it would land.
fn resolved(path: &Path) -> PathBuf {
    let mut existing = path;
    let mut rest: Vec<std::ffi::OsString> = Vec::new();
    loop {
        if let Ok(real) = existing.canonicalize() {
            let mut out = real;
            for part in rest.iter().rev() {
                out.push(part);
            }
            return out;
        }
        match (existing.parent(), existing.file_name()) {
            (Some(parent), Some(name)) if !parent.as_os_str().is_empty() => {
                rest.push(name.to_owned());
                existing = parent;
            }
            _ => return path.to_path_buf(),
        }
    }
}

fn key_of(path: &str) -> String {
    std::fs::canonicalize(path)
        .map(|canonical| canonical.to_string_lossy().into_owned())
        .unwrap_or_else(|_| path.to_owned())
}

fn not_open(path: &str) -> ApiError {
    ApiError::new(
        ErrorCode::NotOpen,
        format!("{path} is not open - open it first"),
    )
}

/// The edit layer's no, as the code that says so.
fn refused(message: String) -> ApiError {
    ApiError::new(ErrorCode::Refused, message)
}

/// Writes RGBA pixels as a PNG, creating the folder above the file.
fn write_png(output: &Path, width: u32, height: u32, pixels: &[u8]) -> Result<(), ApiError> {
    let could_not = |error: &dyn std::fmt::Display| {
        ApiError::failed(format!("could not write {}: {error}", output.display()))
    };
    if let Some(parent) = output.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent).map_err(|error| {
            ApiError::failed(format!("could not create {}: {error}", parent.display()))
        })?;
    }
    let file = std::fs::File::create(output).map_err(|error| could_not(&error))?;
    encode_png(std::io::BufWriter::new(file), width, height, pixels)
        .map_err(|error| could_not(&error))
}

/// Encodes RGBA pixels as a PNG into `sink`.
fn encode_png(
    sink: impl std::io::Write,
    width: u32,
    height: u32,
    pixels: &[u8],
) -> Result<(), png::EncodingError> {
    let mut encoder = png::Encoder::new(sink, width, height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header()?;
    writer.write_image_data(pixels)?;
    writer.finish()
}

#[cfg(test)]
mod tests {
    use super::*;
    use concat_project::commands::NewMedia;
    use concat_project::model::MediaKind;
    use serde_json::json;
    use std::sync::Mutex;

    #[test]
    fn captions_join_a_sentence_and_its_adjacent_cut_pieces() {
        use concat_speech::transcribe::Segment;
        let caption = |start, end, text: &str| Segment {
            start,
            end,
            text: text.to_owned(),
            language: None,
        };
        let lines = Api::caption_lines(&[
            caption(0.0, 2.0, "The first sentence"),
            caption(2.0, 4.0, "finishes here. Then comes another sentence."),
        ]);
        assert_eq!(lines.iter().map(|(text, _, _)| text.as_str()).collect::<Vec<_>>(),
            ["The first sentence finishes here.", "Then comes another sentence."]);
        let pieces = [(0.0, 0.0, 2.0, 1.0), (2.0, 5.0, 2.0, 1.0)];
        assert_eq!(Api::caption_ranges(1.0, 6.0, &pieces), [(1.0, 3.0)]);
        let separate = [(0.0, 0.0, 2.0, 1.0), (4.0, 5.0, 2.0, 1.0)];
        assert_eq!(Api::caption_ranges(1.0, 6.0, &separate), [(1.0, 2.0), (4.0, 5.0)]);
    }

    /// The cues the app would put on screen for a file, printed one per
    /// line with how long each is up and how many words it carries, so a
    /// take's caption timing can be read without opening a window:
    ///
    ///   CONCAT_CUES_FILE=take.wav CONCAT_CUES_MODEL=medium-egyptian \
    ///   CONCAT_CUES_DATA=<a folder with whisper-models/> CONCAT_CUES_LANGUAGE=ar \
    ///   cargo test -p concat-api -- --ignored --nocapture cues_of_a_file
    #[test]
    #[ignore = "needs a downloaded model and a file to caption"]
    fn cues_of_a_file() {
        let path = std::env::var("CONCAT_CUES_FILE").expect("CONCAT_CUES_FILE");
        let model = std::env::var("CONCAT_CUES_MODEL").unwrap_or("medium-egyptian".to_owned());
        let language = std::env::var("CONCAT_CUES_LANGUAGE").ok();
        let dirs = match std::env::var("CONCAT_CUES_DATA") {
            Ok(root) => concat_host::AppDirs::under(std::path::Path::new(&root)),
            Err(_) => concat_host::AppDirs::locate().expect("app dirs"),
        };
        // The module shape links no CPU backend, and the VAD asks ggml for a
        // CPU device before the model is loaded. When the binary cannot find
        // and load a ggml-cpu-*.dll, whisper.cpp asserts GGML_ASSERT(device)
        // inside C and the process dies with 0xc0000409 leaving no line in
        // the log to read. So look first, and say what is there.
        let exe = std::env::current_exe().expect("the test binary's path");
        println!("test binary: {}", exe.display());
        if let Some(beside) = exe.parent() {
            for name in ["ggml-base.dll", "ggml.dll", "whisper.dll", "ggml-cpu-haswell.dll"] {
                println!("  beside it: {name} {}", beside.join(name).exists());
            }
        }
        println!("cpu backend: {:?}", concat_speech::transcribe::cpu_backend());
        println!("whisper is {}", concat_speech::transcribe::system_info());
        if let Err(error) = concat_speech::transcribe::cpu_backend() {
            panic!("no CPU backend to caption with: {error}");
        }
        let transcriber = concat_speech::Transcriber::new();
        let request = concat_speech::transcribe::TranscribeRequest {
            path,
            audio_stream: None,
            source_start: 0.0,
            window: 3600.0,
            model_id: model.clone(),
            language,
            initial_prompt: None,
        };
        let segments = transcriber.transcribe(&dirs, &request, |_| {}).expect("transcribes");
        let cues = Api::caption_lines(&segments);
        println!("{model}: {} lines heard, {} cues", segments.len(), cues.len());
        for (text, from, to) in &cues {
            println!(
                "{from:7.2} {to:7.2} {:6.2}s {:3} words  {text}",
                to - from,
                text.split_whitespace().count()
            );
        }
    }

    /// A fourteen-second line with no punctuation at all - what Arabic
    /// whisper gives - comes back as cues that cover it end to end, none
    /// longer than the cap, none carrying more than a dozen words, and with
    /// every word still there in its order. A split that moves a word is a
    /// bug and not a style choice.
    #[test]
    fn a_long_unpunctuated_line_is_cut_into_cues() {
        use concat_speech::transcribe::Segment;
        let words: Vec<String> = (0..20).map(|i| format!("w{i}")).collect();
        let said = words.join(" ");
        let cues = Api::caption_lines(&[Segment {
            start: 0.0,
            end: 14.0,
            text: said.clone(),
            language: None,
        }]);
        assert!(cues.len() > 1, "one cue for fourteen seconds: {cues:?}");
        assert_eq!(cues[0].1, 0.0);
        assert_eq!(cues.last().expect("a last cue").2, 14.0);
        for (text, from, to) in &cues {
            assert!(to - from <= Api::CAPTION_SECONDS + 1e-9, "a cue runs {from} to {to}");
            assert!(text.split_whitespace().count() <= Api::CAPTION_WORDS);
        }
        for pair in cues.windows(2) {
            assert_eq!(pair[0].2, pair[1].1, "a gap or an overlap between two cues");
        }
        let rejoined = cues.iter().map(|(text, _, _)| text.as_str()).collect::<Vec<_>>().join(" ");
        assert_eq!(rejoined, said);
    }

    /// A comma closes a cue that has already run a few seconds: a comma is
    /// where a reader breathes and the only punctuation Arabic whisper
    /// reliably gives, and a cue that runs on past it is the wall of text
    /// that kept a clause on screen long after it was said.
    #[test]
    fn a_comma_closes_a_cue_that_has_run_a_few_seconds() {
        use concat_speech::transcribe::Segment;
        let cues = Api::caption_lines(&[Segment {
            start: 0.0,
            end: 12.0,
            text: "one two three, four five six, seven eight nine, ten eleven twelve".to_owned(),
            language: None,
        }]);
        assert_eq!(
            cues.iter().map(|(text, _, _)| text.as_str()).collect::<Vec<_>>(),
            ["one two three, four five six,", "seven eight nine,", "ten eleven twelve"]
        );
    }

    #[test]
    fn caption_rows_cap_words_and_keep_text_without_repetition() {
        let sentence = "one two three four five six seven eight nine ten eleven twelve thirteen fourteen fifteen";
        let rows = Api::caption_rows(sentence, |_| Ok(true)).expect("rows");
        assert_eq!(rows.len(), 3);
        assert!(rows.iter().all(|row| row.split_whitespace().count() <= 7));
        assert_eq!(rows.join(" "), sentence);
        let narrow = Api::caption_rows("one two three four", |row| Ok(row.len() <= 8)).expect("rows");
        assert_eq!(narrow, ["one two", "three", "four"]);
    }

    /// An API whose config and data live in a scratch folder that goes
    /// away with the test, and whose events pile up where a test can read
    /// them.
    fn api() -> (Api, tempfile::TempDir, Arc<Mutex<Vec<Event>>>) {
        let scratch = tempfile::tempdir().expect("scratch");
        let dirs = AppDirs {
            config: scratch.path().join("config"),
            data: scratch.path().join("data"),
        };
        let events = Arc::new(Mutex::new(Vec::new()));
        let sink = Arc::clone(&events);
        let api = Api::with_dirs(
            dirs,
            Arc::new(move |event| sink.lock().expect("events").push(event)),
        );
        (api, scratch, events)
    }

    fn ok(response: Response) -> Reply {
        match response {
            Response::Result(reply) => reply,
            Response::Error(error) => panic!("refused: {error}"),
        }
    }

    fn err(response: Response) -> ApiError {
        match response {
            Response::Result(_) => panic!("worked, unexpectedly"),
            Response::Error(error) => error,
        }
    }

    fn view(reply: Reply) -> EditorView {
        match reply {
            Reply::View(view) => *view,
            _ => panic!("not a view"),
        }
    }

    fn still(path: &str) -> NewMedia {
        NewMedia {
            path: path.to_owned(),
            name: "still.png".to_owned(),
            duration: None,
            kind: MediaKind::Image,
            width: Some(640),
            height: Some(360),
            frame_rate: None,
            frame_rate_fraction: None,
            video_codec: None,
            audio_codec: None,
            has_audio: false,
            audio_tracks: Vec::new(),
            origin: None,
            color_space: Default::default(),
        }
    }

    /// A project named `name` under the scratch folder, open.
    fn project(api: &mut Api, scratch: &tempfile::TempDir, name: &str) -> String {
        let location = scratch.path().to_string_lossy().into_owned();
        ok(api.dispatch(Request::ProjectCreate {
            location: location.clone(),
            name: name.to_owned(),
            video: None,
            media: None,
        
            language: None,
        }));
        scratch.path().join(name).to_string_lossy().into_owned()
    }

    #[test]
    fn version_names_what_the_build_serves() {
        let (mut api, _scratch, _events) = api();
        let base = api.version();
        assert_eq!(base.api_version, API_VERSION);
        assert_eq!(
            base.capabilities,
            vec!["events".to_owned(), "track-role-metadata-v1".to_owned()]
        );
        assert!(!base.capabilities.iter().any(|name| name == "gpu"));

        api.add_capability("json-rpc");
        api.add_capability("json-rpc");
        api.add_capability("grpc");
        let served = serde_json::to_value(ok(api.dispatch(Request::Version))).expect("JSON");
        assert_eq!(
            served["capabilities"],
            json!(["events", "track-role-metadata-v1", "json-rpc", "grpc"]),
            "each name once, in the order added"
        );
    }

    #[test]
    fn a_request_parses_by_method_and_carries_a_command_verbatim() {
        let request: Request = serde_json::from_value(json!({
            "method": "edit.apply",
            "path": "/p",
            "command": { "op": "addTextClip", "start": 1.5 }
        }))
        .expect("parses");
        assert_eq!(
            request,
            Request::EditApply {
                path: "/p".to_owned(),
                command: Box::new(Command::AddTextClip {
                    above: false,
                    track_id: None,
                    start: 1.5,
                    style: None,
                    duration: None,
                    offset_y: None,
                }),
            }
        );
    }

    #[test]
    fn a_response_is_a_result_or_an_error_object() {
        let worked = serde_json::to_value(Response::Result(Reply::Done(Done {}))).expect("json");
        assert_eq!(worked, json!({ "result": {} }));
        let refused =
            serde_json::to_value(Response::Error(ApiError::new(ErrorCode::Refused, "no")))
                .expect("json");
        assert_eq!(
            refused,
            json!({ "error": { "code": "refused", "message": "no" } })
        );
    }

    #[test]
    fn create_edit_save_and_reopen_round_trip() {
        let (mut api, scratch, _) = api();
        let location = scratch.path().join("projects");
        std::fs::create_dir_all(&location).expect("location");
        let location = location.to_string_lossy().into_owned();

        let created = view(ok(api.dispatch(Request::ProjectCreate {
            location: location.clone(),
            name: "Round trip".to_owned(),
            video: Some(VideoSettings {
                canvas: [0, 0, 0, 255],
                width: 1080,
                height: 1920,
                rate_num: 60,
                rate_den: 1,
                color_space: Default::default(),
            }),
            media: None,
            language: None,
        })));
        assert_eq!(created.settings.width, 1080);
        assert_eq!(created.settings.height, 1920);
        assert_eq!(created.settings.rate_num, 60);
        let path = format!("{location}/Round trip");
        assert!(projects::is_project(Path::new(&path)));

        let added = view(ok(api.dispatch(Request::EditApply {
            path: path.clone(),
            command: Box::new(Command::AddMedia {
                item: still("/nowhere/still.png"),
            }),
        })));
        let media_id = added.created_id.expect("minted");
        let placed = view(ok(api.dispatch(Request::EditApply {
            path: path.clone(),
            command: Box::new(Command::AddClipAtFirstFree {
                media_id,
                start: 2.0,
            }),
        })));
        assert!(placed.can_undo);
        assert_eq!(placed.project.active().clips.len(), 1);

        ok(api.dispatch(Request::ProjectClose {
            path: path.clone(),
            save: true,
        }));
        assert_eq!(
            err(api.dispatch(Request::ProjectGet { path: path.clone() })),
            not_open(&path)
        );

        let reopened = view(ok(api.dispatch(Request::ProjectOpen { path: path.clone() })));
        assert_eq!(reopened.project.active().clips.len(), 1);
        assert_eq!(reopened.project.active().clips[0].start, 2.0);
        assert!(!reopened.can_undo, "history does not survive a save");

        let recents = match ok(api.dispatch(Request::ProjectList)) {
            Reply::Projects(list) => list,
            _ => panic!("not a list"),
        };
        assert_eq!(recents.len(), 1);
        assert_eq!(recents[0].name, "Round trip");
    }

    /// A clip's mask over the wire, as a caller writes it: put on through
    /// `updateClip`'s patch, its numbers keyed through `setClipKey`, and
    /// read back in the project the reply carries (#239).
    #[test]
    fn a_mask_is_set_and_keyed_through_the_api() {
        let (mut api, scratch, _) = api();
        let path = project(&mut api, &scratch, "Masked");
        let added = view(ok(api.dispatch(Request::EditApply {
            path: path.clone(),
            command: Box::new(Command::AddMedia {
                item: still("/nowhere/still.png"),
            }),
        })));
        let placed = view(ok(api.dispatch(Request::EditApply {
            path: path.clone(),
            command: Box::new(Command::AddClipAtFirstFree {
                media_id: added.created_id.expect("minted"),
                start: 0.0,
            }),
        })));
        let clip_id = placed.project.active().clips[0].id.clone();
        for command in [
            json!({ "op": "updateClip", "clipId": clip_id,
                    "patch": { "mask": { "shape": "star", "feather": 0.3, "invert": true } } }),
            json!({ "op": "setClipKey", "clipId": clip_id, "property": "maskWidth",
                    "at": 0.0, "value": 0.2 }),
            json!({ "op": "setClipKey", "clipId": clip_id, "property": "maskWidth",
                    "at": 1.0, "value": 1.2 }),
        ] {
            let request: Request = serde_json::from_value(json!({
                "method": "edit.apply", "path": path, "command": command
            }))
            .expect("parses");
            ok(api.dispatch(request));
        }
        let got = view(ok(api.dispatch(Request::ProjectGet { path })));
        let clip = &got.project.active().clips[0];
        let mask = clip.mask.expect("a mask");
        assert_eq!(mask.shape, concat_project::model::MaskShape::Star);
        assert!(mask.invert && (mask.feather - 0.3).abs() < 1e-12);
        let width = clip.value_at(concat_project::model::KeyProperty::MaskWidth, 0.5);
        assert!((width - 0.7).abs() < 1e-12, "the key rides: {width}");
    }

    #[test]
    fn role_validation_refuses_without_mutation_and_role_set_clear_survive_reopen() {
        let (mut api, scratch, _) = api();
        let path = project(&mut api, &scratch, "Roles");
        let before = view(ok(api.dispatch(Request::ProjectGet { path: path.clone() })));
        let id = before.project.active().tracks[0].id.clone();
        for role in ["\u{3164}", "A\u{034f}", "\nA", "VO\nX"] {
            let error = err(api.dispatch(Request::EditApply {
                path: path.clone(),
                command: Box::new(Command::SetTrackRole {
                    track_id: id.clone(),
                    role: role.into(),
                }),
            }));
            assert_eq!(error.code, ErrorCode::Refused);
            assert!(error.message.starts_with("Invalid track role:"));
            let got = view(ok(api.dispatch(Request::ProjectGet { path: path.clone() })));
            assert_eq!(got.project, before.project);
            assert_eq!(got.can_undo, before.can_undo);
            assert_eq!(got.can_redo, before.can_redo);
        }
        let changed = view(ok(api.dispatch(Request::EditApply {
            path: path.clone(),
            command: Box::new(Command::SetTrackRole {
                track_id: id.clone(),
                role: " حوار 1 / VO ".into(),
            }),
        })));
        assert!(changed.can_undo);
        ok(api.dispatch(Request::ProjectSave {
            path: path.clone(),
            name: None,
        }));
        ok(api.dispatch(Request::ProjectClose {
            path: path.clone(),
            save: false,
        }));
        let reloaded = view(ok(api.dispatch(Request::ProjectOpen { path: path.clone() })));
        assert_eq!(changed.project, reloaded.project);
        assert!(!reloaded.can_undo);
        assert!(!reloaded.can_redo);
        let cleared = view(ok(api.dispatch(Request::EditApply {
            path: path.clone(),
            command: Box::new(Command::ClearTrackRole { track_id: id }),
        })));
        assert_eq!(cleared.project, before.project);
        assert!(cleared.can_undo);
        assert!(
            !cleared.project.active().tracks[0]
                .extra
                .contains_key("elmohamdyTrackRole")
        );
        ok(api.dispatch(Request::ProjectSave {
            path: path.clone(),
            name: None,
        }));
        ok(api.dispatch(Request::ProjectClose {
            path: path.clone(),
            save: false,
        }));
        let cleared_reopened = view(ok(api.dispatch(Request::ProjectOpen { path })));
        assert_eq!(cleared_reopened.project, before.project);
        assert!(!cleared_reopened.can_undo);
        assert!(!cleared_reopened.can_redo);
    }

    #[test]
    fn a_refusal_is_the_command_layers_sentence_with_its_code() {
        let (mut api, scratch, _) = api();
        let path = project(&mut api, &scratch, "Refused");
        let created = view(ok(api.dispatch(Request::ProjectGet { path: path.clone() })));
        let track_id = created.project.active().tracks[0].id.clone();
        let refused = err(api.dispatch(Request::EditApply {
            path,
            command: Box::new(Command::AddClip {
                media_id: "m999".to_owned(),
                track_id,
                start: 0.0,
                ripple: false,
            }),
        }));
        assert_eq!(refused.code, ErrorCode::Refused);
        assert_eq!(refused.message, "That media is no longer in the bin.");
    }

    #[test]
    fn creating_over_a_project_is_refused() {
        let (mut api, scratch, _) = api();
        let location = scratch.path().to_string_lossy().into_owned();
        let create = || Request::ProjectCreate {
            location: location.clone(),
            name: "Twice".to_owned(),
            video: None,
            media: None,
        
            language: None,
        };
        ok(api.dispatch(create()));
        let again = err(api.dispatch(create()));
        assert_eq!(again.code, ErrorCode::Failed);
        assert!(again.message.contains("already exists"));
    }

    #[test]
    fn the_catalogue_lists_packages_with_their_knobs() {
        let packages = catalogue(Some("filter")).expect("kind");
        assert!(!packages.is_empty());
        assert!(packages.iter().all(|package| package.kind == "filter"));
        assert!(packages.windows(2).all(|pair| pair[0].id < pair[1].id));
        assert_eq!(
            catalogue(Some("look")).expect_err("not a kind").code,
            ErrorCode::Invalid
        );
        let all = catalogue(None).expect("all");
        assert!(all.len() > packages.len());
        assert!(all.iter().any(|package| !package.params.is_empty()));
    }

    #[test]
    fn a_method_on_a_closed_project_says_so() {
        let (mut api, _scratch, _) = api();
        let refused = err(api.dispatch(Request::EditUndo {
            path: "/never".to_owned(),
        }));
        assert_eq!(refused, not_open("/never"));
        assert_eq!(refused.code, ErrorCode::NotOpen);
    }

    #[test]
    fn undo_and_redo_step_the_history() {
        let (mut api, scratch, _) = api();
        let path = project(&mut api, &scratch, "History");
        ok(api.dispatch(Request::EditApply {
            path: path.clone(),
            command: Box::new(Command::AddTextClip {
                above: false,
                track_id: None,
                start: 0.0,
                style: None,
                duration: Some(3.0),
                offset_y: None,
            }),
        }));
        let undone = view(ok(api.dispatch(Request::EditUndo { path: path.clone() })));
        assert!(undone.project.active().clips.is_empty());
        assert!(undone.can_redo);
        let redone = view(ok(api.dispatch(Request::EditRedo { path })));
        assert_eq!(redone.project.active().clips.len(), 1);
    }

    #[test]
    fn the_document_is_what_a_save_writes() {
        let (mut api, scratch, _) = api();
        let path = project(&mut api, &scratch, "Doc");
        let document = match ok(api.dispatch(Request::ProjectDocument { path: path.clone() })) {
            Reply::Document(document) => document,
            _ => panic!("not a document"),
        };
        ok(api.dispatch(Request::ProjectSave {
            path: path.clone(),
            name: None,
        }));
        assert_eq!(
            projects::read_document(&path)
                .expect("saved")
                .expect("a document"),
            document
        );
    }

    #[test]
    fn an_empty_timeline_has_nothing_to_export_and_no_job_to_cancel() {
        let (mut api, scratch, _) = api();
        let path = project(&mut api, &scratch, "Empty");
        let refused = err(api.dispatch(Request::ExportRun {
            path,
            spec: ExportSpec {
                output: scratch
                    .path()
                    .join("out.mp4")
                    .to_string_lossy()
                    .into_owned(),
                ..ExportSpec::default()
            },
        }));
        assert_eq!(refused.code, ErrorCode::Refused);
        let missing = err(api.dispatch(Request::ExportCancel {
            job: "j1".to_owned(),
        }));
        assert_eq!(missing.code, ErrorCode::NotFound);
        assert_eq!(api.running(), 0);
    }

    #[test]
    fn an_export_is_a_job_that_reports_how_it_ended() {
        let (mut api, scratch, events) = api();
        let path = project(&mut api, &scratch, "Job");
        // A still that does not exist: the job starts, since the timeline
        // has a clip, and fails in the render, which is an event.
        let added = view(ok(api.dispatch(Request::EditApply {
            path: path.clone(),
            command: Box::new(Command::AddMedia {
                item: still("/nowhere/still.png"),
            }),
        })));
        ok(api.dispatch(Request::EditApply {
            path: path.clone(),
            command: Box::new(Command::AddClipAtFirstFree {
                media_id: added.created_id.expect("minted"),
                start: 0.0,
            }),
        }));
        let started = match ok(api.dispatch(Request::ExportRun {
            path: path.clone(),
            spec: ExportSpec {
                output: scratch
                    .path()
                    .join("out.mp4")
                    .to_string_lossy()
                    .into_owned(),
                ..ExportSpec::default()
            },
        })) {
            Reply::Started(started) => started,
            _ => panic!("not a job"),
        };
        assert_eq!(started.job, "j1");
        api.finish();
        let events = events.lock().expect("events");
        let last = events.last().expect("the job said how it ended");
        assert_eq!(last.job(), "j1");
        match last {
            Event::ExportFailed {
                path: at, error, ..
            } => {
                assert_eq!(at, &path);
                assert_eq!(error.code, ErrorCode::Failed);
            }
            other => panic!("ended with {other:?}"),
        }
        drop(events);
        assert_eq!(api.running(), 0);
        // Asked afterwards, by a caller who was not listening, the job
        // says the same.
        let status = match ok(api.dispatch(Request::ExportStatus {
            job: "j1".to_owned(),
        })) {
            Reply::Job(status) => status,
            _ => panic!("not a job's status"),
        };
        assert_eq!(status.state, JobState::Failed);
        assert_eq!(status.path, path);
        assert_eq!(
            status.error.map(|error| error.code),
            Some(ErrorCode::Failed)
        );
        let unknown = err(api.dispatch(Request::ExportStatus {
            job: "j9".to_owned(),
        }));
        assert_eq!(unknown.code, ErrorCode::NotFound);
        assert_eq!(api.stopper().cancel_all(), 0, "nothing left to stop");
    }

    #[test]
    fn a_frame_comes_back_inline_when_no_output_is_named() {
        let (mut api, scratch, _) = api();
        let path = project(&mut api, &scratch, "Frame");
        let picture = match ok(api.dispatch(Request::PreviewFrame {
            path: path.clone(),
            time: 0.0,
            output: None,
            width: Some(16),
            height: Some(9),
        })) {
            Reply::Picture(picture) => picture,
            _ => panic!("not a picture"),
        };
        assert_eq!((picture.width, picture.height), (16, 9));
        let png = base64::engine::general_purpose::STANDARD
            .decode(picture.png)
            .expect("base64");
        let decoder = png::Decoder::new(std::io::Cursor::new(png));
        let reader = decoder.read_info().expect("a PNG");
        assert_eq!((reader.info().width, reader.info().height), (16, 9));

        let refused = err(api.dispatch(Request::PreviewFrame {
            path,
            time: 0.0,
            output: None,
            width: Some(0),
            height: Some(9),
        }));
        assert_eq!(refused.code, ErrorCode::Invalid);
    }

    #[test]
    fn writes_stay_under_the_roots() {
        let (mut api, scratch, _events) = api();
        let allowed = scratch.path().join("allowed");
        std::fs::create_dir_all(&allowed).expect("allowed");
        api.restrict_writes_to(vec![allowed.clone()]);
        let outside = scratch
            .path()
            .join("elsewhere")
            .to_string_lossy()
            .into_owned();
        let refused = err(api.dispatch(Request::ProjectCreate {
            location: outside.clone(),
            name: "Out".to_owned(),
            video: None,
            media: None,
        
            language: None,
        }));
        assert_eq!(refused.code, ErrorCode::Refused);
        assert!(!scratch.path().join("elsewhere").exists(), "nothing made");
        let inside = allowed.to_string_lossy().into_owned();
        ok(api.dispatch(Request::ProjectCreate {
            location: inside.clone(),
            name: "In".to_owned(),
            video: None,
            media: None,
        
            language: None,
        }));
        let path = format!("{inside}/In");
        for output in [
            format!("{inside}/../elsewhere/frame.png"),
            format!("{outside}/frame.png"),
        ] {
            let refused = err(api.dispatch(Request::PreviewFrame {
                path: path.clone(),
                time: 0.0,
                output: Some(output.clone()),
                width: None,
                height: None,
            }));
            assert_eq!(refused.code, ErrorCode::Refused, "{output}");
        }
        // Under the root, into a folder not there yet, is fine.
        let written = serde_json::to_value(ok(api.dispatch(Request::PreviewFrame {
            path,
            time: 0.0,
            output: Some(format!("{inside}/frames/first.png")),
            width: Some(16),
            height: Some(9),
        })))
        .expect("JSON");
        assert!(
            written["path"]
                .as_str()
                .is_some_and(|written| written.ends_with("first.png"))
        );
    }

    #[test]
    fn a_frame_over_8k_a_side_is_invalid() {
        let (mut api, scratch, _events) = api();
        let path = project(&mut api, &scratch, "Big");
        let refused = err(api.dispatch(Request::PreviewFrame {
            path,
            time: 0.0,
            output: None,
            width: Some(65_535),
            height: Some(65_535),
        }));
        assert_eq!(refused.code, ErrorCode::Invalid);
    }

    #[test]
    fn a_project_the_window_holds_is_refused_and_the_other_way_round() {
        let (mut api, scratch, _events) = api();
        let path = project(&mut api, &scratch, "Mine");
        ok(api.dispatch(Request::ProjectClose {
            path: path.clone(),
            save: false,
        }));
        let open = OpenProjects::default();
        api.share_open_projects(open.clone());
        open.claim(&path, Holder::Window)
            .expect("the window has it");
        let refused = err(api.dispatch(Request::ProjectOpen { path: path.clone() }));
        assert_eq!(refused.code, ErrorCode::Refused);
        open.release(&path);
        ok(api.dispatch(Request::ProjectOpen { path: path.clone() }));
        assert_eq!(open.holder(&path), Some(Holder::Api));
        assert_eq!(
            open.claim(&path, Holder::Window),
            Err(Refusal::Here(Holder::Api)),
            "and the window is refused in turn"
        );
        assert!(
            Path::new(&path).join(lock::FILE).exists(),
            "and every other process by the lock"
        );
        ok(api.dispatch(Request::ProjectClose {
            path: path.clone(),
            save: false,
        }));
        assert_eq!(open.holder(&path), None, "closing gives it back");
        assert!(!Path::new(&path).join(lock::FILE).exists(), "lock and all");
    }

    /// Two registers are two processes as far as the lock goes: an API
    /// that does not share the window's register - `concat --mcp` on its
    /// own - is kept off a folder the window has, and told the way in.
    #[test]
    fn a_project_another_process_holds_is_refused_with_the_way_in() {
        let (mut other, _other_scratch, _other_events) = api();
        let (mut api, scratch, _events) = api();
        let path = project(&mut api, &scratch, "Held");
        ok(api.dispatch(Request::ProjectClose {
            path: path.clone(),
            save: false,
        }));
        let window = lock::ProjectLock::acquire(Path::new(&path), "window").expect("the window");
        let refused = err(api.dispatch(Request::ProjectOpen { path: path.clone() }));
        assert_eq!(refused.code, ErrorCode::Refused);
        assert!(
            refused
                .message
                .contains("an Elmohamdy Studio window (process"),
            "{}",
            refused.message
        );
        assert!(
            refused.message.contains("concat --mcp window"),
            "{}",
            refused.message
        );
        drop(window);
        ok(api.dispatch(Request::ProjectOpen { path: path.clone() }));

        let refused = err(other.dispatch(Request::ProjectOpen { path: path.clone() }));
        assert!(
            refused.message.contains("another Elmohamdy Studio process"),
            "{}",
            refused.message
        );
    }
}
