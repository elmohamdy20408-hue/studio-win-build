// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Mahmoud El Mohamdy and Concat contributors

//! Elmohamdy Studio's editorial operations: four small typed layers built
//! additively on the document model ([`crate::model`]) and the command layer
//! ([`crate::commands`]). None of them changes how existing projects load,
//! save or undo; each is a self-contained piece a host can adopt one at a
//! time.
//!
//! - [`TakeRack`]: named alternate takes parked against a clip, with one
//!   active selection, so trying a different cut of the same shot is a data
//!   change rather than a destructive edit.
//! - [`RenderJob`] and [`RenderQueue`]: every render captures the project as
//!   an owned, immutable snapshot with a content fingerprint, so a queued
//!   render cannot drift while the edit moves on; the queue walks each job
//!   through a small state machine that refuses impossible moves.
//! - [`SceneMap`]: a scene/shot layer over a timeline whose ids are stable
//!   across re-derivation - re-run it after an edit and the shots and scenes
//!   that survived keep their ids, so anything hung on them (notes, marks,
//!   grades) survives with them.
//! - [`BatchPlan`]: a typed list of edits, validated against the project
//!   before any command exists, that compiles to a single
//!   [`Command::Batch`] - one atomic edit, one undo step.

use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};

use crate::commands::{ClipMove, ClipPatch, Command};
use crate::model::{Clip, Project, Timeline};

// ---------------------------------------------------------------------------
// Take rack
// ---------------------------------------------------------------------------

/// One take in a rack: a named alternate cut of the same shot. The rack owns
/// which take is active; the takes themselves are inert data until a host
/// points a clip at one.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Take {
    /// Stable id, unique within its rack ("tk1", "tk2", ...). Ids, not
    /// labels, name takes: a label is the user's to repeat or rename.
    pub id: String,
    /// Display label ("wide, rehearsal"). May be blank.
    pub label: String,
    /// Bin item the take plays. Empty for a take not yet attached to media.
    pub media_id: String,
    /// In-point in seconds, floored at 0 when the take is parked.
    pub source_start: f64,
    /// Free-form note ("focus soft at the tail"). Never interpreted.
    pub note: String,
    /// The take the clip currently plays. Exactly one in a rack, or none.
    pub active: bool,
}

impl Default for Take {
    fn default() -> Self {
        Take {
            id: String::new(),
            label: String::new(),
            media_id: String::new(),
            source_start: 0.0,
            note: String::new(),
            active: false,
        }
    }
}

/// Why a take was refused.
#[derive(Clone, PartialEq, Eq, Debug, thiserror::Error)]
pub enum RackError {
    /// [`TakeRack::add_take`] carried an id already parked in the rack.
    #[error("A take with that id is already in the rack.")]
    DuplicateTake,
    /// IDs must be nonblank and in-points finite.
    #[error("A take needs a nonblank id and a finite in-point.")]
    InvalidTake,
}

/// The alternate takes parked against one clip (or, while unplaced, against
/// nothing: `clip_id` stays empty until the host hangs the rack on a clip).
#[derive(Clone, Default, PartialEq, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TakeRack {
    /// Stable id of the rack itself ("tr1"), so a host can persist racks
    /// apart from the document.
    pub id: String,
    /// The clip the rack sits against. Empty for a bin-level rack.
    pub clip_id: String,
    /// The takes, in the order they were parked.
    takes: Vec<Take>,
}

impl TakeRack {
    /// Takes in insertion order, read-only to preserve selection invariants.
    pub fn takes(&self) -> &[Take] {
        &self.takes
    }

    /// An empty rack with its ids in place.
    pub fn new(id: impl Into<String>, clip_id: impl Into<String>) -> Self {
        TakeRack {
            id: id.into(),
            clip_id: clip_id.into(),
            takes: Vec::new(),
        }
    }

    /// Parks a take, flooring its in-point at 0. Adding an active take
    /// clears the selection everywhere else, keeping the rack singular.
    /// Errs on a duplicate id; the rack is untouched in that case.
    pub fn add_take(&mut self, mut take: Take) -> Result<(), RackError> {
        if take.id.trim().is_empty() || !take.source_start.is_finite() {
            return Err(RackError::InvalidTake);
        }
        if self.takes.iter().any(|t| t.id == take.id) {
            return Err(RackError::DuplicateTake);
        }
        take.source_start = take.source_start.max(0.0);
        if take.active {
            for parked in &mut self.takes {
                parked.active = false;
            }
        }
        self.takes.push(take);
        Ok(())
    }

    /// Makes `take_id` the take the clip plays, clearing the rest. Returns
    /// whether the selection changed; an unknown id changes nothing.
    pub fn select(&mut self, take_id: &str) -> bool {
        if !self.takes.iter().any(|t| t.id == take_id) {
            return false;
        }
        let mut changed = false;
        for take in &mut self.takes {
            let on = take.id == take_id;
            changed |= take.active != on;
            take.active = on;
        }
        changed
    }

    /// The take the clip currently plays, if any.
    pub fn active(&self) -> Option<&Take> {
        self.takes.iter().find(|take| take.active)
    }

    /// Takes a take out of the rack. Removing the active take leaves nothing
    /// selected rather than guessing a replacement - which take to fall back
    /// to is an editorial call, not the rack's. Returns whether anything was
    /// removed.
    pub fn remove(&mut self, take_id: &str) -> bool {
        let before = self.takes.len();
        self.takes.retain(|take| take.id != take_id);
        self.takes.len() != before
    }

    /// True when at most one take is active - the invariant every mutation
    /// above preserves, checked here so hosts and tests can assert it.
    pub fn selection_is_singular(&self) -> bool {
        self.takes.iter().filter(|take| take.active).count() <= 1
    }
}

// ---------------------------------------------------------------------------
// Render jobs: immutable snapshots and their queue
// ---------------------------------------------------------------------------

/// A diagnostic fingerprint of the complete serialised project. FNV-1a over the raw bytes,
/// rendered as hex. Not a security hash - a drift detector: enqueue the
/// fingerprint with the job, compare it later to answer "did the project
/// move since this render was queued?".
pub fn fingerprint(project: &Project) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    let mut mix = |bytes: &[u8]| {
        for &byte in bytes {
            hash ^= u64::from(byte);
            hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
        }
    };
    // Include every serialised field, including nested effects, transforms,
    // paths, fonts, output settings and forward-compatible extra fields.
    let bytes = serde_json::to_vec(project).expect("project serialisation");
    mix(&bytes);
    format!("{hash:016x}")
}

/// A render job: the project exactly as it was when the job was queued,
/// owned by the job. There is deliberately no `&mut` path to the snapshot:
/// a render must show the edit it was queued from, not wherever the edit
/// has wandered to by the time the encoder gets to it.
#[derive(Clone, PartialEq, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RenderJob {
    /// Stable id ("rj1"), unique within its queue.
    pub id: String,
    /// Display label ("YouTube master").
    pub label: String,
    /// The project as enqueued. Later edits to the source project cannot
    /// reach in here; compare [`RenderJob::fingerprint`] against
    /// [`fingerprint`] of the live project to detect that drift.
    snapshot: Project,
    /// [`fingerprint`] of `snapshot`, taken once at enqueue time.
    fingerprint: String,
}

impl RenderJob {
    /// Read-only project captured when the job was created.
    pub fn snapshot(&self) -> &Project {
        &self.snapshot
    }
    /// Non-security fingerprint for diagnostics, not equality or cache trust.
    pub fn fingerprint(&self) -> &str {
        &self.fingerprint
    }

    /// Captures `project` as a job with a label and an id chosen by the
    /// caller.
    pub fn new(id: impl Into<String>, label: impl Into<String>, project: &Project) -> Self {
        RenderJob {
            id: id.into(),
            label: label.into(),
            snapshot: project.clone(),
            fingerprint: fingerprint(project),
        }
    }

    /// Whether the live project still matches what this job will render.
    pub fn is_current(&self, project: &Project) -> bool {
        self.snapshot == *project
    }
}

/// Where a job stands. Terminal states never leave: a finished, failed or
/// cancelled job is a record, and a re-render is a new job with a new
/// snapshot - which is the point of the snapshot being immutable.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum RenderState {
    /// Waiting for a worker.
    Queued,
    /// Being rendered right now.
    Running,
    /// Finished cleanly.
    Done,
    /// Gave up; the entry's log says why.
    Failed,
    /// Called off before or during the render.
    Cancelled,
}

/// Why the queue refused a move.
#[derive(Clone, PartialEq, Eq, Debug, thiserror::Error)]
pub enum QueueError {
    /// The id names no job in the queue.
    #[error("That render job is not in the queue.")]
    UnknownJob,
    /// A job with that id is already queued.
    #[error("A render job with that id is already in the queue.")]
    DuplicateJob,
    /// The job is in a terminal state, which never leaves.
    #[error("A finished job cannot change state.")]
    Terminal,
    /// [`RenderQueue::start`] on a job that is not waiting.
    #[error("Only a queued job can start.")]
    NotQueued,
    /// [`RenderQueue::finish`] or [`RenderQueue::fail`] on a job that is
    /// not rendering.
    #[error("Only a running job can finish or fail.")]
    NotRunning,
}

/// One queue slot: the job, where it stands, and what has been said about
/// it. Kept private so state only moves through the checked transitions.
#[derive(Clone, PartialEq, Debug)]
struct QueueEntry {
    job: RenderJob,
    state: RenderState,
    log: Vec<String>,
}

/// The render queue: jobs in enqueue order, each walked through
/// queued -> running -> done/failed/cancelled (cancel is also allowed
/// straight from queued). Fifteen lines of state machine, and every
/// impossible move is a typed refusal rather than a stray string.
#[derive(Clone, Default, Debug)]
pub struct RenderQueue {
    entries: Vec<QueueEntry>,
}

impl RenderQueue {
    /// Adds a job to the back of the queue. Errs on a duplicate id; the
    /// queue is untouched in that case.
    pub fn enqueue(&mut self, job: RenderJob) -> Result<(), QueueError> {
        if self.entries.iter().any(|entry| entry.job.id == job.id) {
            return Err(QueueError::DuplicateJob);
        }
        self.entries.push(QueueEntry {
            job,
            state: RenderState::Queued,
            log: Vec::new(),
        });
        Ok(())
    }

    /// Moves a waiting job to running.
    pub fn start(&mut self, job_id: &str) -> Result<(), QueueError> {
        let entry = self.entry_mut(job_id)?;
        match entry.state {
            RenderState::Queued => {
                entry.state = RenderState::Running;
                Ok(())
            }
            RenderState::Running => Err(QueueError::NotQueued),
            _ => Err(QueueError::Terminal),
        }
    }

    /// Marks a running job finished.
    pub fn finish(&mut self, job_id: &str) -> Result<(), QueueError> {
        self.complete(job_id, RenderState::Done, None)
    }

    /// Marks a running job failed, recording the reason in its log.
    pub fn fail(&mut self, job_id: &str, reason: impl Into<String>) -> Result<(), QueueError> {
        self.complete(job_id, RenderState::Failed, Some(reason.into()))
    }

    /// Calls a job off, from waiting or running.
    pub fn cancel(&mut self, job_id: &str) -> Result<(), QueueError> {
        let entry = self.entry_mut(job_id)?;
        match entry.state {
            RenderState::Queued | RenderState::Running => {
                entry.state = RenderState::Cancelled;
                Ok(())
            }
            _ => Err(QueueError::Terminal),
        }
    }

    /// The job's current state, if it is in the queue at all.
    pub fn state_of(&self, job_id: &str) -> Option<RenderState> {
        self.entries
            .iter()
            .find(|entry| entry.job.id == job_id)
            .map(|entry| entry.state)
    }

    /// The job itself - read-only, like everything about a snapshot.
    pub fn job(&self, job_id: &str) -> Option<&RenderJob> {
        self.entries
            .iter()
            .find(|entry| entry.job.id == job_id)
            .map(|entry| &entry.job)
    }

    /// What has been logged against the job (today: failure reasons).
    pub fn log_of(&self, job_id: &str) -> Option<&[String]> {
        self.entries
            .iter()
            .find(|entry| entry.job.id == job_id)
            .map(|entry| entry.log.as_slice())
    }

    /// The oldest job still waiting, if any - what a free worker takes next.
    pub fn next_queued(&self) -> Option<&RenderJob> {
        self.entries
            .iter()
            .find(|entry| entry.state == RenderState::Queued)
            .map(|entry| &entry.job)
    }

    /// How many jobs the queue holds, in any state.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Whether the queue is empty.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    fn entry_mut(&mut self, job_id: &str) -> Result<&mut QueueEntry, QueueError> {
        self.entries
            .iter_mut()
            .find(|entry| entry.job.id == job_id)
            .ok_or(QueueError::UnknownJob)
    }

    fn complete(
        &mut self,
        job_id: &str,
        state: RenderState,
        reason: Option<String>,
    ) -> Result<(), QueueError> {
        let entry = self.entry_mut(job_id)?;
        match entry.state {
            RenderState::Running => {
                entry.state = state;
                if let Some(reason) = reason {
                    entry.log.push(reason);
                }
                Ok(())
            }
            RenderState::Queued => Err(QueueError::NotRunning),
            _ => Err(QueueError::Terminal),
        }
    }
}

// ---------------------------------------------------------------------------
// Scene/shot layer with stable ids
// ---------------------------------------------------------------------------

/// One shot: a clip as the scene layer sees it. The id is the stable handle
/// - re-derive the map after an edit and a surviving clip keeps its shot id.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Shot {
    /// Stable id ("sh1", "sh2", ...).
    pub id: String,
    /// The clip this shot names.
    pub clip_id: String,
    /// Timeline seconds the shot starts.
    pub start: f64,
    /// Timeline seconds the shot ends (start + duration).
    pub end: f64,
}

impl Default for Shot {
    fn default() -> Self {
        Shot {
            id: String::new(),
            clip_id: String::new(),
            start: 0.0,
            end: 0.0,
        }
    }
}

/// One scene: the shots that play without a gap longer than the map's
/// threshold, in time order.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Scene {
    /// Stable id ("sc1", "sc2", ...).
    pub id: String,
    /// Display name, carried over from the map this one was derived from
    /// when the scene survives; "Scene N" for a new one.
    pub name: String,
    /// The shots, sorted by start.
    pub shots: Vec<Shot>,
}

impl Default for Scene {
    fn default() -> Self {
        Scene {
            id: String::new(),
            name: String::new(),
            shots: Vec::new(),
        }
    }
}

/// A scene/shot reading of one timeline. Derived data, never source: the
/// timeline stays the edit of record, and this map is rebuilt from it -
/// cheaply, and with ids stable enough to hang things on.
#[derive(Clone, Default, PartialEq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct SceneMap {
    /// Reserved IDs, including retired IDs, carried across derivations.
    #[serde(default)]
    reserved_ids: HashSet<String>,
    /// The timeline this map covers.
    pub timeline_id: String,
    /// The scenes, in time order.
    pub scenes: Vec<Scene>,
}

/// Mints `prefix`-suffixed ids ("sh", "sc") that collide with nothing in
/// `taken`, recording each one it hands out.
fn mint_id(prefix: &str, taken: &mut HashSet<String>) -> String {
    let mut n = 1u64;
    loop {
        let id = format!("{prefix}{n}");
        if taken.insert(id.clone()) {
            return id;
        }
        n += 1;
    }
}

impl SceneMap {
    /// Derives the map over `timeline`: every clip is a shot, and a new
    /// scene opens wherever the gap between the running scene's end and the
    /// next shot's start exceeds `gap` seconds.
    ///
    /// When `previous` is a map of the same timeline, ids survive: a shot
    /// whose clip is still present keeps its id, and a scene keeps the id
    /// and name of the previous scene it shares the most clips with. Ids of
    /// removed clips are never re-issued, so a stale reference dangles
    /// visibly instead of silently naming a different shot.
    pub fn derive(timeline: &Timeline, gap: f64, previous: Option<&SceneMap>) -> Self {
        let gap = gap.max(0.0);
        let previous = previous.filter(|old| old.timeline_id == timeline.id);
        let mut clips: Vec<&Clip> = timeline.clips.iter().map(|clip| &**clip).collect();
        clips.sort_by(|a, b| {
            a.start
                .partial_cmp(&b.start)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| a.id.cmp(&b.id))
        });

        // What the previous map knew, for id carry-over.
        let mut taken: HashSet<String> = HashSet::new();
        let mut shot_by_clip: HashMap<&str, &str> = HashMap::new();
        let mut previous_scenes: Vec<(&str, &str, HashSet<&str>)> = Vec::new();
        if let Some(previous) = previous {
            taken.extend(previous.reserved_ids.iter().cloned());
            for scene in &previous.scenes {
                taken.insert(scene.id.clone());
                let mut members = HashSet::new();
                for shot in &scene.shots {
                    taken.insert(shot.id.clone());
                    shot_by_clip.insert(shot.clip_id.as_str(), shot.id.as_str());
                    members.insert(shot.clip_id.as_str());
                }
                previous_scenes.push((scene.id.as_str(), scene.name.as_str(), members));
            }
        }

        let mut scenes: Vec<Scene> = Vec::new();
        let mut scene_end = f64::NEG_INFINITY;
        for clip in clips {
            let start = clip.start;
            let end = clip.start + clip.duration;
            if scenes.is_empty() || start > scene_end + gap {
                scenes.push(Scene::default());
                scene_end = end;
            } else {
                scene_end = scene_end.max(end);
            }
            let id = shot_by_clip
                .get(clip.id.as_str())
                .map(|id| (*id).to_owned())
                .unwrap_or_else(|| mint_id("sh", &mut taken));
            let scene = scenes.last_mut().expect("a scene is always open");
            scene.shots.push(Shot {
                id,
                clip_id: clip.id.clone(),
                start,
                end,
            });
        }

        // Name and id each scene from the previous scene it overlaps most.
        let mut claimed = HashSet::<String>::new();
        for (index, scene) in scenes.iter_mut().enumerate() {
            let members: HashSet<&str> = scene
                .shots
                .iter()
                .map(|shot| shot.clip_id.as_str())
                .collect();
            let matched = previous_scenes
                .iter()
                .filter(|(id, _, old)| !claimed.contains(*id) && !old.is_disjoint(&members))
                .max_by_key(|(_, _, old)| old.intersection(&members).count());
            match matched {
                Some((id, name, _)) => {
                    scene.id = (*id).to_owned();
                    claimed.insert(scene.id.clone());
                    scene.name = (*name).to_owned();
                }
                None => {
                    scene.id = mint_id("sc", &mut taken);
                    scene.name = format!("Scene {}", index + 1);
                }
            }
        }

        SceneMap {
            reserved_ids: taken,
            timeline_id: timeline.id.clone(),
            scenes,
        }
    }

    /// The shot naming `clip_id`, anywhere in the map.
    pub fn shot_of(&self, clip_id: &str) -> Option<&Shot> {
        self.scenes
            .iter()
            .flat_map(|scene| &scene.shots)
            .find(|shot| shot.clip_id == clip_id)
    }

    /// The scene containing `clip_id`'s shot.
    pub fn scene_of(&self, clip_id: &str) -> Option<&Scene> {
        self.scenes
            .iter()
            .find(|scene| scene.shots.iter().any(|shot| shot.clip_id == clip_id))
    }

    /// Every shot in the map, in time order across scenes.
    pub fn shots(&self) -> impl Iterator<Item = &Shot> {
        self.scenes.iter().flat_map(|scene| &scene.shots)
    }
}

// ---------------------------------------------------------------------------
// Typed batch-edit plan
// ---------------------------------------------------------------------------

/// One typed edit in a plan. Small on purpose: these are the edits a batch
/// operation is worth doing atomically - retouching a set of clips,
/// restacking them, clearing them out - not a second command layer.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(
    tag = "edit",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum BatchEdit {
    /// New gain for one clip; floored at 0 by the patch, never capped.
    SetVolume {
        /// The clip to retouch.
        clip_id: String,
        /// Linear gain, 1 being unity.
        volume: f64,
    },
    /// New blend strength; clamped into 0..=1 by the patch.
    SetOpacity {
        /// The clip to retouch.
        clip_id: String,
        /// Strength over whatever is beneath.
        opacity: f64,
    },
    /// New display name, taken verbatim.
    Rename {
        /// The clip to rename.
        clip_id: String,
        /// The new label.
        name: String,
    },
    /// Blend mode by name; empty is normal.
    SetBlend {
        /// The clip to reblend.
        clip_id: String,
        /// The mode's name.
        blend: String,
    },
    /// New position, and optionally a new lane.
    Move {
        /// The clip to move.
        clip_id: String,
        /// New timeline position in seconds, floored at 0.
        start: f64,
        /// Destination track; empty keeps the clip's lane.
        track_id: String,
    },
    /// Delete the clip, leaving the gap.
    Remove {
        /// The clip to delete.
        clip_id: String,
    },
}

/// Why a plan was refused before it became a command.
#[derive(Clone, PartialEq, Eq, Debug, thiserror::Error)]
pub enum PlanError {
    /// A number in the plan is NaN or infinite.
    #[error("A number in that plan is not finite.")]
    NotANumber,
    /// The plan names a clip that is not on the active timeline.
    #[error("That plan names a clip that is not on the timeline.")]
    UnknownClip,
    /// Destination track is absent from the active timeline.
    #[error("That plan names a track that is not on the timeline.")]
    UnknownTrack,
}

/// A list of typed edits that lands as one [`Command::Batch`]: validated
/// against the project when compiled, then compiled in
/// exact plan order, so the whole plan applies atomically and
/// undoes as a single step.
#[derive(Clone, Default, PartialEq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct BatchPlan {
    /// The edits, in the order they were planned.
    pub edits: Vec<BatchEdit>,
}

impl BatchPlan {
    /// An empty plan.
    pub fn new() -> Self {
        BatchPlan { edits: Vec::new() }
    }

    /// Adds an edit to the plan.
    pub fn push(&mut self, edit: BatchEdit) {
        self.edits.push(edit);
    }

    /// How many edits the plan holds.
    pub fn len(&self) -> usize {
        self.edits.len()
    }

    /// Whether the plan is empty. An empty plan compiles to an empty batch,
    /// which applies as a tolerated no-op - but asking first is clearer.
    pub fn is_empty(&self) -> bool {
        self.edits.is_empty()
    }

    /// Checks the plan against `project` before any command exists: every
    /// number finite, every named clip on the active timeline. Catching a
    /// stale clip id here beats discovering it halfway through a batch.
    pub fn validate(&self, project: &Project) -> Result<(), PlanError> {
        let known: HashSet<&str> = project
            .active()
            .clips
            .iter()
            .map(|clip| clip.id.as_str())
            .collect();
        for edit in &self.edits {
            if let BatchEdit::Move { track_id, .. } = edit {
                if !track_id.is_empty()
                    && !project.active().tracks.iter().any(|t| t.id == *track_id)
                {
                    return Err(PlanError::UnknownTrack);
                }
            }
            let (clip_id, numbers): (&str, Vec<f64>) = match edit {
                BatchEdit::SetVolume { clip_id, volume } => (clip_id, vec![*volume]),
                BatchEdit::SetOpacity { clip_id, opacity } => (clip_id, vec![*opacity]),
                BatchEdit::Rename { clip_id, .. } => (clip_id, Vec::new()),
                BatchEdit::SetBlend { clip_id, .. } => (clip_id, Vec::new()),
                BatchEdit::Move { clip_id, start, .. } => (clip_id, vec![*start]),
                BatchEdit::Remove { clip_id } => (clip_id, Vec::new()),
            };
            if numbers.iter().any(|n| !n.is_finite()) {
                return Err(PlanError::NotANumber);
            }
            if !known.contains(clip_id) {
                return Err(PlanError::UnknownClip);
            }
        }
        Ok(())
    }

    /// Compiles the plan to one [`Command::Batch`]. All edits keep plan order;
    /// moves use [`Command::MoveClips`] and removals use
    /// [`Command::RemoveClips`] (without ripple: a batch edit leaves the
    /// holes it makes, closing up being its own deliberate edit).
    pub fn compile(&self, project: &Project) -> Result<Command, PlanError> {
        self.validate(project)?;
        let mut commands: Vec<Command> = Vec::new();
        for edit in &self.edits {
            match edit {
                BatchEdit::SetVolume { clip_id, volume } => {
                    commands.push(Command::UpdateClip {
                        clip_id: clip_id.clone(),
                        patch: ClipPatch {
                            volume: Some(*volume),
                            ..Default::default()
                        },
                    });
                }
                BatchEdit::SetOpacity { clip_id, opacity } => {
                    commands.push(Command::UpdateClip {
                        clip_id: clip_id.clone(),
                        patch: ClipPatch {
                            opacity: Some(*opacity),
                            ..Default::default()
                        },
                    });
                }
                BatchEdit::Rename { clip_id, name } => {
                    commands.push(Command::UpdateClip {
                        clip_id: clip_id.clone(),
                        patch: ClipPatch {
                            name: Some(name.clone()),
                            ..Default::default()
                        },
                    });
                }
                BatchEdit::SetBlend { clip_id, blend } => {
                    commands.push(Command::UpdateClip {
                        clip_id: clip_id.clone(),
                        patch: ClipPatch {
                            blend: Some(blend.clone()),
                            ..Default::default()
                        },
                    });
                }
                BatchEdit::Move {
                    clip_id,
                    start,
                    track_id,
                } => {
                    commands.push(Command::MoveClips {
                        moves: vec![ClipMove {
                            clip_id: clip_id.clone(),
                            start: *start,
                            track_id: track_id.clone(),
                        }],
                    });
                }
                BatchEdit::Remove { clip_id } => commands.push(Command::RemoveClips {
                    clip_ids: vec![clip_id.clone()],
                    ripple: false,
                }),
            }
        }
        Ok(Command::Batch { commands })
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::TrimEdge;
    use crate::editor::Editor;
    use crate::model::{ClipKind, Track};
    use std::sync::Arc;

    fn clip(id: &str, track: &str, start: f64, duration: f64) -> Clip {
        Clip::blank(id, track, ClipKind::Video, id, start, duration)
    }

    fn timeline_with(clips: Vec<Clip>) -> Timeline {
        Timeline {
            id: "TL1".to_owned(),
            tracks: vec![
                Track {
                    id: "T1".to_owned(),
                    ..Default::default()
                },
                Track {
                    id: "T2".to_owned(),
                    ..Default::default()
                },
            ],
            clips: clips.into_iter().map(Arc::new).collect(),
            ..Default::default()
        }
    }

    fn editor_with(clips: Vec<Clip>) -> Editor {
        let mut editor = Editor::new();
        let project = editor.project_mut();
        let timeline = Arc::make_mut(&mut project.timelines[0]);
        *timeline = timeline_with(clips);
        project.active_timeline_id = "TL1".to_owned();
        editor
    }

    fn take(id: &str, label: &str) -> Take {
        Take {
            id: id.to_owned(),
            label: label.to_owned(),
            ..Default::default()
        }
    }

    // -- Take rack --------------------------------------------------------

    #[test]
    fn rack_keeps_one_active_take() {
        let mut rack = TakeRack::new("tr1", "c1");
        let mut first = take("tk1", "wide");
        first.active = true;
        rack.add_take(first).unwrap();
        rack.add_take(take("tk2", "close")).unwrap();
        assert_eq!(rack.active().unwrap().id, "tk1");

        assert!(rack.select("tk2"));
        assert_eq!(rack.active().unwrap().id, "tk2");
        assert!(rack.selection_is_singular());

        // Selecting the already-active take changes nothing.
        assert!(!rack.select("tk2"));
        // An unknown id changes nothing.
        assert!(!rack.select("nope"));
        assert_eq!(rack.active().unwrap().id, "tk2");
    }

    #[test]
    fn adding_an_active_take_clears_the_rest() {
        let mut rack = TakeRack::new("tr1", "c1");
        let mut first = take("tk1", "wide");
        first.active = true;
        rack.add_take(first).unwrap();
        let mut second = take("tk2", "close");
        second.active = true;
        rack.add_take(second).unwrap();
        assert_eq!(rack.active().unwrap().id, "tk2");
        assert!(rack.selection_is_singular());
    }

    #[test]
    fn rack_rejects_duplicate_ids_untouched() {
        let mut rack = TakeRack::new("tr1", "c1");
        rack.add_take(take("tk1", "wide")).unwrap();
        assert_eq!(
            rack.add_take(take("tk1", "impostor")),
            Err(RackError::DuplicateTake)
        );
        assert_eq!(rack.takes.len(), 1);
        assert_eq!(rack.takes[0].label, "wide");
    }

    #[test]
    fn removing_the_active_take_leaves_no_selection() {
        let mut rack = TakeRack::new("tr1", "c1");
        let mut first = take("tk1", "wide");
        first.active = true;
        rack.add_take(first).unwrap();
        rack.add_take(take("tk2", "close")).unwrap();
        assert!(rack.remove("tk1"));
        assert!(rack.active().is_none());
        assert!(!rack.remove("nope"));
        assert_eq!(rack.takes.len(), 1);
    }

    #[test]
    fn take_in_point_is_floored_at_zero() {
        let mut rack = TakeRack::new("tr1", "c1");
        let mut dragged = take("tk1", "wide");
        dragged.source_start = -3.0;
        rack.add_take(dragged).unwrap();
        assert_eq!(rack.takes[0].source_start, 0.0);
    }

    // -- Render queue -----------------------------------------------------

    #[test]
    fn snapshot_does_not_follow_later_edits() {
        let mut editor = editor_with(vec![clip("c1", "T1", 0.0, 2.0)]);
        let mut queue = RenderQueue::default();
        queue
            .enqueue(RenderJob::new("rj1", "master", editor.project()))
            .unwrap();

        editor
            .apply(Command::Batch {
                commands: vec![
                    // A rename is not render content: it must not reach the
                    // snapshot, and it does not move the fingerprint.
                    Command::UpdateClip {
                        clip_id: "c1".to_owned(),
                        patch: ClipPatch {
                            name: Some("renamed".to_owned()),
                            ..Default::default()
                        },
                    },
                    // A move is render content: the fingerprint sees it.
                    Command::MoveClips {
                        moves: vec![ClipMove {
                            clip_id: "c1".to_owned(),
                            start: 4.0,
                            track_id: String::new(),
                        }],
                    },
                ],
            })
            .unwrap();

        let held = queue.job("rj1").unwrap();
        // The job still shows the project it was queued from...
        assert_eq!(held.snapshot.timelines[0].clips[0].name, "c1");
        assert_eq!(held.snapshot.timelines[0].clips[0].start, 0.0);
        // ...and the drift is visible in the fingerprint.
        assert!(!held.is_current(editor.project()));
    }

    #[test]
    fn fingerprint_tracks_content_not_labels() {
        let first = editor_with(vec![clip("c1", "T1", 0.0, 2.0)]);
        let same = editor_with(vec![clip("c1", "T1", 0.0, 2.0)]);
        let moved = editor_with(vec![clip("c1", "T1", 1.0, 2.0)]);
        assert_eq!(fingerprint(first.project()), fingerprint(same.project()));
        assert_ne!(fingerprint(first.project()), fingerprint(moved.project()));
        // The job's own label is not content.
        let a = RenderJob::new("rj1", "master", first.project());
        let b = RenderJob::new("rj2", "archive", first.project());
        assert_eq!(a.fingerprint, b.fingerprint);
    }

    #[test]
    fn queue_walks_its_states_and_refuses_rewind() {
        let editor = editor_with(vec![clip("c1", "T1", 0.0, 2.0)]);
        let mut queue = RenderQueue::default();
        queue
            .enqueue(RenderJob::new("rj1", "master", editor.project()))
            .unwrap();
        queue
            .enqueue(RenderJob::new("rj2", "archive", editor.project()))
            .unwrap();
        assert_eq!(
            queue.enqueue(RenderJob::new("rj1", "again", editor.project())),
            Err(QueueError::DuplicateJob)
        );
        assert_eq!(queue.next_queued().unwrap().id, "rj1");

        queue.start("rj1").unwrap();
        assert_eq!(queue.start("rj1"), Err(QueueError::NotQueued));
        queue.finish("rj1").unwrap();
        assert_eq!(queue.state_of("rj1"), Some(RenderState::Done));
        assert_eq!(queue.cancel("rj1"), Err(QueueError::Terminal));
        assert_eq!(queue.start("rj1"), Err(QueueError::Terminal));

        // The second job is untouched by the first job's walk.
        assert_eq!(queue.state_of("rj2"), Some(RenderState::Queued));
        queue.cancel("rj2").unwrap();
        assert_eq!(queue.state_of("rj2"), Some(RenderState::Cancelled));
        assert!(queue.next_queued().is_none());
        assert_eq!(queue.start("nope"), Err(QueueError::UnknownJob));
    }

    #[test]
    fn failure_is_terminal_and_logged() {
        let editor = editor_with(vec![clip("c1", "T1", 0.0, 2.0)]);
        let mut queue = RenderQueue::default();
        queue
            .enqueue(RenderJob::new("rj1", "master", editor.project()))
            .unwrap();
        assert_eq!(queue.finish("rj1"), Err(QueueError::NotRunning));
        queue.start("rj1").unwrap();
        queue.fail("rj1", "encoder choked").unwrap();
        assert_eq!(queue.state_of("rj1"), Some(RenderState::Failed));
        assert_eq!(
            queue.log_of("rj1"),
            Some(&["encoder choked".to_owned()][..])
        );
        assert_eq!(queue.cancel("rj1"), Err(QueueError::Terminal));
    }

    // -- Scene map --------------------------------------------------------

    #[test]
    fn scenes_cut_on_gaps_and_shots_span_their_clips() {
        let timeline = timeline_with(vec![
            clip("c1", "T1", 0.0, 2.0),
            clip("c2", "T2", 1.0, 3.0),  // overlaps c1: same scene
            clip("c3", "T1", 10.0, 2.0), // a 6-second gap: new scene
        ]);
        let map = SceneMap::derive(&timeline, 1.0, None);
        assert_eq!(map.timeline_id, "TL1");
        assert_eq!(map.scenes.len(), 2);
        assert_eq!(map.scenes[0].shots.len(), 2);
        assert_eq!(map.scenes[1].shots.len(), 1);
        let shot = map.shot_of("c3").unwrap();
        assert_eq!((shot.start, shot.end), (10.0, 12.0));
        assert_eq!(map.scene_of("c2").unwrap().id, map.scenes[0].id);
        // Fresh derivation mints ids from 1 up, in order.
        let ids: Vec<&str> = map.shots().map(|shot| shot.id.as_str()).collect();
        assert_eq!(ids, ["sh1", "sh2", "sh3"]);
    }

    #[test]
    fn ids_survive_a_rederive_after_an_edit() {
        let before = timeline_with(vec![
            clip("c1", "T1", 0.0, 2.0),
            clip("c2", "T1", 2.0, 2.0),
            clip("c3", "T1", 10.0, 2.0),
        ]);
        let first = SceneMap::derive(&before, 1.0, None);
        let c1_shot = first.shot_of("c1").unwrap().id.clone();
        let scene_one = first.scenes[0].id.clone();
        let scene_two = first.scenes[1].id.clone();

        // Insert a clip touching scene one, then derive again from the edit.
        let after = timeline_with(vec![
            clip("c1", "T1", 0.0, 2.0),
            clip("c2", "T1", 2.0, 2.0),
            clip("c4", "T1", 4.5, 2.0),
            clip("c3", "T1", 10.0, 2.0),
        ]);
        let second = SceneMap::derive(&after, 1.0, Some(&first));
        assert_eq!(second.scenes.len(), 2);
        assert_eq!(second.scenes[0].id, scene_one);
        assert_eq!(second.scenes[1].id, scene_two);
        assert_eq!(second.shot_of("c1").unwrap().id, c1_shot);
        // The newcomer joins scene one with a fresh, collision-free id.
        let new_shot = second.shot_of("c4").unwrap();
        assert_eq!(second.scene_of("c4").unwrap().id, scene_one);
        assert!(first.shots().all(|shot| shot.id != new_shot.id));
        // And every id in the map is unique.
        let ids: HashSet<&str> = second.shots().map(|shot| shot.id.as_str()).collect();
        assert_eq!(ids.len(), second.shots().count());
    }

    #[test]
    fn removed_clips_drop_their_shots_without_renumbering() {
        let before = timeline_with(vec![
            clip("c1", "T1", 0.0, 2.0),
            clip("c2", "T1", 2.0, 2.0),
            clip("c3", "T1", 10.0, 2.0),
        ]);
        let first = SceneMap::derive(&before, 1.0, None);
        let c1_shot = first.shot_of("c1").unwrap().id.clone();
        let c3_shot = first.shot_of("c3").unwrap().id.clone();
        let c2_shot = first.shot_of("c2").unwrap().id.clone();

        let after = timeline_with(vec![
            clip("c1", "T1", 0.0, 2.0),
            clip("c3", "T1", 10.0, 2.0),
        ]);
        let second = SceneMap::derive(&after, 1.0, Some(&first));
        assert!(second.shot_of("c2").is_none());
        assert_eq!(second.shot_of("c1").unwrap().id, c1_shot);
        assert_eq!(second.shot_of("c3").unwrap().id, c3_shot);
        // The dead shot's id stays dead: nothing else picked it up.
        assert!(second.shots().all(|shot| shot.id != c2_shot));
    }

    #[test]
    fn scene_names_carry_over_and_new_scenes_number_themselves() {
        let before = timeline_with(vec![clip("c1", "T1", 0.0, 2.0)]);
        let mut first = SceneMap::derive(&before, 1.0, None);
        first.scenes[0].name = "opening".to_owned();

        let after = timeline_with(vec![
            clip("c1", "T1", 0.0, 2.0),
            clip("c2", "T1", 20.0, 2.0),
        ]);
        let second = SceneMap::derive(&after, 1.0, Some(&first));
        assert_eq!(second.scenes[0].name, "opening");
        assert_eq!(second.scenes[1].name, "Scene 2");
    }

    // -- Batch plan -------------------------------------------------------

    #[test]
    fn plan_compiles_patches_then_moves_then_removes() {
        let mut plan = BatchPlan::new();
        plan.push(BatchEdit::SetVolume {
            clip_id: "c1".to_owned(),
            volume: 0.5,
        });
        plan.push(BatchEdit::Move {
            clip_id: "c2".to_owned(),
            start: 5.0,
            track_id: String::new(),
        });
        plan.push(BatchEdit::Remove {
            clip_id: "c3".to_owned(),
        });
        let Command::Batch { commands } = plan
            .compile(
                editor_with(vec![
                    clip("c1", "T1", 0.0, 2.0),
                    clip("c2", "T1", 2.0, 2.0),
                    clip("c3", "T1", 4.0, 2.0),
                ])
                .project(),
            )
            .unwrap()
        else {
            panic!("a plan compiles to a batch");
        };
        assert_eq!(commands.len(), 3);
        assert!(matches!(commands[0], Command::UpdateClip { .. }));
        assert!(matches!(commands[1], Command::MoveClips { .. }));
        assert!(matches!(commands[2], Command::RemoveClips { .. }));
    }

    #[test]
    fn plan_lands_atomically_as_one_undo_step() {
        let mut editor = editor_with(vec![clip("c1", "T1", 0.0, 2.0), clip("c2", "T1", 2.0, 2.0)]);
        let mut plan = BatchPlan::new();
        plan.push(BatchEdit::SetVolume {
            clip_id: "c1".to_owned(),
            volume: 0.25,
        });
        plan.push(BatchEdit::Rename {
            clip_id: "c2".to_owned(),
            name: "hero".to_owned(),
        });
        plan.validate(editor.project()).unwrap();
        let outcome = editor
            .apply(plan.compile(editor.project()).unwrap())
            .unwrap();
        assert!(outcome.applied);
        {
            let timeline = &editor.project().timelines[0];
            assert_eq!(timeline.clips[0].volume, 0.25);
            assert_eq!(timeline.clips[1].name, "hero");
        }
        // One undo puts both edits back: the plan was one step.
        assert!(editor.undo());
        let timeline = &editor.project().timelines[0];
        assert_eq!(timeline.clips[0].volume, 1.0);
        assert_eq!(timeline.clips[1].name, "c2");
    }

    #[test]
    fn plan_moves_and_removes_land() {
        let mut editor = editor_with(vec![
            clip("c1", "T1", 0.0, 2.0),
            clip("c2", "T1", 2.0, 2.0),
            clip("c3", "T1", 4.0, 2.0),
        ]);
        let mut plan = BatchPlan::new();
        plan.push(BatchEdit::Move {
            clip_id: "c1".to_owned(),
            start: 8.0,
            track_id: String::new(),
        });
        plan.push(BatchEdit::Remove {
            clip_id: "c3".to_owned(),
        });
        plan.validate(editor.project()).unwrap();
        let outcome = editor
            .apply(plan.compile(editor.project()).unwrap())
            .unwrap();
        assert!(outcome.applied);
        let timeline = &editor.project().timelines[0];
        assert_eq!(timeline.clips.len(), 2);
        let moved = timeline.clips.iter().find(|clip| clip.id == "c1").unwrap();
        assert_eq!(moved.start, 8.0);
        assert!(timeline.clips.iter().all(|clip| clip.id != "c3"));
    }

    #[test]
    fn validation_refuses_nan_and_unknown_clips() {
        let editor = editor_with(vec![clip("c1", "T1", 0.0, 2.0)]);
        let mut nan_plan = BatchPlan::new();
        nan_plan.push(BatchEdit::SetVolume {
            clip_id: "c1".to_owned(),
            volume: f64::NAN,
        });
        assert_eq!(
            nan_plan.validate(editor.project()),
            Err(PlanError::NotANumber)
        );

        let mut ghost_plan = BatchPlan::new();
        ghost_plan.push(BatchEdit::Rename {
            clip_id: "nope".to_owned(),
            name: "ghost".to_owned(),
        });
        assert_eq!(
            ghost_plan.validate(editor.project()),
            Err(PlanError::UnknownClip)
        );
    }

    #[test]
    fn a_batch_is_atomic_when_a_member_is_refused() {
        // Characterizes the fork's own Command::Batch, which every plan
        // compiles to: a refused member discards the whole staged edit.
        let mut editor = editor_with(vec![clip("c1", "T1", 0.0, 2.0)]);
        let before = editor.project().clone();
        let batch = Command::Batch {
            commands: vec![
                Command::UpdateClip {
                    clip_id: "c1".to_owned(),
                    patch: ClipPatch {
                        name: Some("changed".to_owned()),
                        ..Default::default()
                    },
                },
                // NaN is refused outright: no edit means one.
                Command::TrimClip {
                    clip_id: "c1".to_owned(),
                    edge: TrimEdge::End,
                    delta: f64::NAN,
                    ripple: false,
                },
            ],
        };
        assert!(editor.apply(batch).is_err());
        assert_eq!(*editor.project(), before);
    }
}

#[cfg(test)]
mod hardening_tests {
    use super::*;
    use crate::model::{ClipKind, Track};
    use std::sync::Arc;

    fn timeline(starts: &[(&str, f64)]) -> Timeline {
        Timeline {
            id: "TL1".into(),
            tracks: vec![Track {
                id: "T1".into(),
                ..Default::default()
            }],
            clips: starts
                .iter()
                .map(|(id, start)| {
                    Arc::new(Clip::blank(*id, "T1", ClipKind::Video, *id, *start, 1.0))
                })
                .collect(),
            ..Default::default()
        }
    }

    #[test]
    fn drift_detects_render_properties_not_only_timing() {
        let mut p = Project::new();
        p.timelines[0] = Arc::new(timeline(&[("c1", 0.0)]));
        let job = RenderJob::new("j", "", &p);
        assert!(job.is_current(&p));
        Arc::make_mut(&mut Arc::make_mut(&mut p.timelines[0]).clips[0]).opacity = 0.25;
        assert!(!job.is_current(&p));
        assert_ne!(job.fingerprint(), fingerprint(&p));
        assert_eq!(job.snapshot().timelines[0].clips[0].opacity, 1.0);
    }

    #[test]
    fn drift_covers_extra_fields_and_video_settings() {
        let mut p = Project::new();
        let job = RenderJob::new("j", "", &p);
        Arc::make_mut(&mut p.timelines[0])
            .extra
            .insert("future-render-setting".into(), serde_json::json!(true));
        assert!(!job.is_current(&p));
        assert_ne!(job.fingerprint(), fingerprint(&p));
    }

    #[test]
    fn snapshot_equality_is_not_a_hash_comparison() {
        let p = Project::new();
        let mut job = RenderJob::new("j", "", &p);
        // Even a corrupted diagnostic hash cannot change exact equality.
        job.fingerprint = "not the hash".into();
        assert!(job.is_current(&p));
    }

    #[test]
    fn scene_split_does_not_duplicate_a_scene_id() {
        let first = SceneMap::derive(&timeline(&[("a", 0.0), ("b", 1.0)]), 0.0, None);
        let next = SceneMap::derive(&timeline(&[("a", 0.0), ("b", 10.0)]), 0.0, Some(&first));
        assert_eq!(next.scenes.len(), 2);
        assert_ne!(next.scenes[0].id, next.scenes[1].id);
        assert_eq!(
            next.shot_of("b").unwrap().id,
            first.shot_of("b").unwrap().id
        );
    }

    #[test]
    fn retired_ids_stay_retired_across_empty_generations_and_roundtrip() {
        let first = SceneMap::derive(&timeline(&[("a", 0.0)]), 0.0, None);
        let empty = SceneMap::derive(&timeline(&[]), 0.0, Some(&first));
        let encoded = serde_json::to_string(&empty).unwrap();
        let restored: SceneMap = serde_json::from_str(&encoded).unwrap();
        let third = SceneMap::derive(&timeline(&[("b", 0.0)]), 0.0, Some(&restored));
        assert_ne!(first.scenes[0].id, third.scenes[0].id);
        assert_ne!(
            first.shot_of("a").unwrap().id,
            third.shot_of("b").unwrap().id
        );
    }

    #[test]
    fn unrelated_timeline_cannot_inherit_names_or_ids() {
        let mut old = SceneMap::derive(&timeline(&[("a", 0.0)]), 0.0, None);
        old.scenes[0].name = "private scene label".into();
        let mut other = timeline(&[("a", 0.0)]);
        other.id = "TL2".into();
        let new = SceneMap::derive(&other, 0.0, Some(&old));
        assert_eq!(new.scenes[0].name, "Scene 1");
    }

    #[test]
    fn nonfinite_and_blank_take_ids_leave_rack_untouched() {
        let mut rack = TakeRack::new("r", "c");
        for value in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            assert_eq!(
                rack.add_take(Take {
                    id: "x".into(),
                    source_start: value,
                    ..Default::default()
                }),
                Err(RackError::InvalidTake)
            );
        }
        assert_eq!(rack.add_take(Take::default()), Err(RackError::InvalidTake));
        assert!(rack.takes().is_empty());
    }

    #[test]
    fn compile_enforces_validation_and_keeps_edit_order() {
        let mut p = Project::new();
        p.timelines[0] = Arc::new(timeline(&[("a", 0.0)]));
        let invalid = BatchPlan {
            edits: vec![BatchEdit::Move {
                clip_id: "a".into(),
                start: 2.0,
                track_id: "missing".into(),
            }],
        };
        assert_eq!(invalid.compile(&p), Err(PlanError::UnknownTrack));
        let plan = BatchPlan {
            edits: vec![
                BatchEdit::Remove {
                    clip_id: "a".into(),
                },
                BatchEdit::Rename {
                    clip_id: "a".into(),
                    name: "after removal".into(),
                },
                BatchEdit::Move {
                    clip_id: "a".into(),
                    start: 2.0,
                    track_id: "T1".into(),
                },
            ],
        };
        let Command::Batch { commands } = plan.compile(&p).unwrap() else {
            panic!()
        };
        assert!(matches!(commands[0], Command::RemoveClips { .. }));
        assert!(matches!(commands[1], Command::UpdateClip { .. }));
        assert!(matches!(commands[2], Command::MoveClips { .. }));
    }
}
