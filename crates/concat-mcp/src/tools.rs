// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Jareer Abdullah and Concat contributors

//! The tools: which API method or edit command each one is, and what an
//! agent is told about it.
//!
//! Every tool is a [`concat_api::Request`] in the end. Most are one method
//! or one edit command as it is, their arguments that request's fields and
//! their schema cut from the API's ([`crate::schema`]); a handful compose,
//! as captions are a batch of titles and waiting on an export is asking its
//! status until it ends, and say so. None decides what an edit means.
//!
//! Names are stable: an agent's instructions and a user's allow-list name
//! them. A tool is added, never renamed; a removed one would be a version
//! bump of this server.

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use concat_api::{ApiError, ErrorCode, Request};
use serde_json::{Map, Value, json};

use crate::backend::Backend;
use crate::schema::Schemas;
use crate::summary;

/// The longest preview side handed back when the agent names no size: a
/// frame an agent can look at without a 4K PNG in its context.
const PREVIEW_SIDE: f64 = 1280.0;
/// How often a wait asks how an export stands.
const POLL: Duration = Duration::from_millis(250);
/// How long `export_wait` waits when told nothing, and at most.
const WAIT_DEFAULT: f64 = 60.0;
const WAIT_LONGEST: f64 = 600.0;
/// How many stages an export has, for one progress figure across them.
const STAGES: usize = 5;

/// Where a stage comes in an export, from 0. A job's status names the
/// stage the exporter reports - "rendering" (or "rendering in software",
/// going again after the hardware encoder stopped), "mixing audio",
/// "muxing" - and the API's documentation names them "video", "audio" and "mux"; both
/// are known here, and one this does not know counts as the first.
fn stage_place(stage: &str) -> usize {
    match stage {
        "cutout" => 0,
        "stabilize" => 1,
        "video" | "rendering" | "rendering in software" => 2,
        "audio" | "mixing audio" => 3,
        "mux" | "muxing" => 4,
        _ => 0,
    }
}

/// What a tool does with its arguments.
#[derive(Clone, Copy, Debug)]
pub enum Action {
    /// An API method, its arguments the method's params.
    Method {
        /// The method's name, `area.verb`.
        method: &'static str,
        /// What the reply is shown as.
        reply: Reply,
    },
    /// One edit command on a project: `edit.apply` with the command's
    /// fields as arguments, beside the project's `path`.
    Command {
        /// The command's `op`.
        op: &'static str,
    },
    /// `version`, with how this server reaches Concat added.
    Version,
    /// `project.get`, summarised.
    TimelineRead,
    /// Titles at the given times, as one batch.
    Captions,
    /// `export.status` until the job ends or the time is up.
    ExportWait,
    /// `updateClip` with only a mask.
    Mask,
    /// `preview.frame`, as an image.
    PreviewFrame,
}

/// How a reply is shown to the agent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reply {
    /// As the API sent it.
    Raw,
    /// An editor view, as [`summary::view`].
    Summary,
}

/// One tool.
#[derive(Clone, Debug)]
pub struct Tool {
    /// The name an agent calls it by.
    pub name: &'static str,
    /// The name a person is shown.
    pub title: &'static str,
    /// What the agent is told: what it does, its units, its ranges.
    pub description: &'static str,
    /// Changes nothing.
    pub read_only: bool,
    /// May remove or overwrite something.
    pub destructive: bool,
    /// Calling it twice is calling it once.
    pub idempotent: bool,
    /// What it does.
    pub action: Action,
}

const fn method(
    name: &'static str,
    title: &'static str,
    description: &'static str,
    method: &'static str,
    reply: Reply,
) -> Tool {
    Tool {
        name,
        title,
        description,
        read_only: false,
        destructive: false,
        idempotent: false,
        action: Action::Method { method, reply },
    }
}

const fn command(
    name: &'static str,
    title: &'static str,
    description: &'static str,
    op: &'static str,
) -> Tool {
    Tool {
        name,
        title,
        description,
        read_only: false,
        destructive: false,
        idempotent: false,
        action: Action::Command { op },
    }
}

impl Tool {
    const fn reading(mut self) -> Tool {
        self.read_only = true;
        self.idempotent = true;
        self
    }

    const fn destroying(mut self) -> Tool {
        self.destructive = true;
        self
    }

    const fn idempotent(mut self) -> Tool {
        self.idempotent = true;
        self
    }
}

/// Every tool, in the order `tools/list` gives them.
pub fn catalogue() -> Vec<Tool> {
    use Reply::{Raw, Summary};
    vec![
        Tool {
            name: "concat_version",
            title: "Elmohamdy Studio version",
            description: "API version, build, capabilities and MCP route: mcp.mode=window uses the open Elmohamdy Studio window's server; headless uses the editor engine. Call first when available features are uncertain.",
            read_only: true,
            destructive: false,
            idempotent: true,
            action: Action::Version,
        },
        method(
            "project_list",
            "Recent projects",
            "List recent projects newest first: path (folder), name, frame size/rate. All project tools use that folder path.",
            "project.list",
            Raw,
        )
        .reading(),
        method(
            "project_create",
            "Create a project",
            "Create/open location/name inside an existing location directory. video sets frame/rate (default 1920x1080, 30fps); media names a clip to take the frame and rate from instead, so a vertical sixty makes a vertical sixty. Returns project summary; later tools use location/name as path. Refuses a folder already holding a project.",
            "project.create",
            Summary,
        ),
        method(
            "project_open",
            "Open a project",
            "Open a project folder for reading/editing; already-open returns current unsaved state. Refused if the Elmohamdy Studio window has it open. Returns summary.",
            "project.open",
            Summary,
        )
        .idempotent(),
        method(
            "project_save",
            "Save a project",
            "Save in-memory project edits to its folder. Optional name renames it on save.",
            "project.save",
            Raw,
        )
        .idempotent(),
        method(
            "project_close",
            "Close a project",
            "Close project; save: true saves first, otherwise discard unsaved edits.",
            "project.close",
            Raw,
        )
        .destroying(),
        Tool {
            name: "timeline_read",
            title: "Read the timeline",
            description: "Read the open active timeline's compact summary: frame/fps; tracks top-to-bottom with ids; clips in time order with id, kind, track, start, duration, end (seconds) and nondefaults (speed, volume, opacity, transform, effects, keyframes, text); media bin with ids. Use these ids for other tools.",
            read_only: true,
            destructive: false,
            idempotent: true,
            action: Action::TimelineRead,
        },
        method(
            "project_get",
            "Get the whole project",
            "Read full open-project state: every timeline, clip field, media item, setting. Large; prefer timeline_read when enough.",
            "project.get",
            Raw,
        )
        .reading(),
        method(
            "project_set_video",
            "Set frame size and rate",
            "Set active-timeline width/height (pixels), rateNum/rateDen (fps, e.g. 30000/1001 for 29.97) in one Undo step.",
            "project.setVideo",
            Summary,
        ),
        method(
            "media_probe",
            "Probe a media file",
            "Read video/audio/image duration (seconds), streams, frame size/rate, codecs. Changes no project.",
            "media.probe",
            Raw,
        )
        .reading(),
        method(
            "media_import",
            "Import media",
            "Import an absolute file path into the open media bin, as a window drop. Returns the new item's createdId; place it with clip_add. A path already in the bin is a no-op.",
            "media.import",
            Summary,
        )
        .idempotent(),
        method(
            "edit_apply",
            "Apply an edit",
            "Apply one op-tagged edit command as one Undo step to an open project, with the window's limits/refusals; typed tools cover common edits. {\"op\":\"batch\",\"commands\":[...]} is atomic: all or none, one Undo; createdId is its last minted id. Refusal returns the window's sentence without changes. Returns project summary and createdId for created objects.",
            "edit.apply",
            Summary,
        ),
        method(
            "edit_undo",
            "Undo",
            "Undo one edit on an open project; a batch counts as one.",
            "edit.undo",
            Summary,
        ),
        method(
            "edit_redo",
            "Redo",
            "Step an open project's history forward by one edit.",
            "edit.redo",
            Summary,
        ),
        command(
            "clip_add",
            "Place a clip",
            "Add bin mediaId to trackId (from timeline_read) at start (seconds), using media length (stills 5s). ripple: true pushes later clips right instead of overlap. Returns the new clip's createdId.",
            "addClip",
        ),
        command(
            "clips_add_sequence",
            "Place clips end to end",
            "Add bin mediaIds in order, end-to-end from start (seconds), each at media length (stills 5s), in one Undo step. Without trackId, use the lowest lane free for the whole run; on a named lane ripple: true makes room as a drop does. createdId is the last clip's id; timeline_read lists others.",
            "addClipsInSequence",
        ),
        command(
            "clip_trim",
            "Trim a clip",
            "Move an edge by delta timeline seconds: positive start shortens the head without sliding picture; positive end lengthens. Minimum 1/60s, never beyond what its media allows. ripple:true opens/closes the gap on that lane; a main-lane ripple also moves other lanes while timeline_linkage is on.",
            "trimClip",
        ),
        command(
            "clips_split",
            "Split clips",
            "Split named clips at timeline time (seconds). Head keeps id; tail gets a new id. Clips that the time does not fall inside stay unchanged.",
            "splitClips",
        ),
        command(
            "clips_move",
            "Move clips",
            "Move clips using each move's start (seconds, >=0) and trackId in one Undo step. Skip unknown ids.",
            "moveClips",
        ),
        command(
            "clips_remove",
            "Delete clips",
            "Delete active-timeline clips. ripple: true closes gaps on their lanes; main-lane edits move other lanes too while timeline_linkage is on. False leaves gaps.",
            "removeClips",
        )
        .destroying(),
        command(
            "clip_update",
            "Change a clip",
            "Patch only given fields: volume (gain, 1 unchanged, may exceed 1), fadeIn/fadeOut (seconds), opacity 0-1, muted, flipH/flipV, blend, crop (edge fractions/null removes), videoEffects/filters (whole chains of {id, params}, ids from effects_list), transitionIn ({id, duration} on incoming cut/null removes), text (title style/null removes), mask (see clip_mask), background (clip override/null follows timeline), audioStream.",
            "updateClip",
        ),
        Tool {
            name: "clip_mask",
            title: "Mask a clip",
            description: "Mask a clip; `mask: null` removes it. Shapes: linear, mirror, circle, rectangle, heart, star. x/y: picture-width/height fractions from centre, positive right/down. width/height: fractions of the shorter picture side. rotation: degrees. roundness (rectangle corners) and feather (edge softness): 0-1. invert keeps outside. Omitted fields use circle defaults. Animate with keyframe_set: maskX, maskY, maskWidth, maskHeight, maskRotation, maskRoundness, maskFeather.",
            read_only: false,
            destructive: false,
            idempotent: true,
            action: Action::Mask,
        },
        command(
            "clip_stabilize",
            "Stabilize a clip",
            "Stabilize video; stabilize:null stops. smoothness 0-1: low keeps pans/removes jitter, high leaves only the slowest moves. maxZoom>=1 limits enlargement hiding moving edges; tripod:true locks the frame. Shake analysis runs on preview/export.",
            "setClipStabilize",
        ),
        command(
            "clip_frame",
            "Fit or fill the frame",
            "Fit the picture: framing=fit shows all with bars; fill covers frame and crops overhang. When scale is keyframed, place the key at clip fraction `at` (0-1).",
            "frameClip",
        ),
        command(
            "timeline_background",
            "Set the background",
            "Set uncovered timeline background (timelineId from timeline_read): {\"kind\":\"none\"}=black, {\"kind\":\"blur\",\"amount\":0-1}=enlarged/blurred clip, {\"kind\":\"color\",\"color\":\"#rrggbb\"}, or {\"kind\":\"image\",\"mediaId\":...}. Clip overrides use clip_update.background.",
            "setTimelineBackground",
        ),
        command(
            "timeline_linkage",
            "Link the lanes to the main one",
            "Turn timeline linkage on or off using timelineId (from timeline_read) and boolean on. Default on: main-lane (lowest picture lane) ripple also moves later clips on other lanes; crossing clips stay; a title wholly over ripple-deleted footage is deleted too. Off: ripple affects only its lane.",
            "setTimelineLinkage",
        ),
        command(
            "clip_transform",
            "Place, scale or rotate a clip",
            "Change only supplied placement fields: scale 0.05-8 (1 fits the frame), offsetX/Y (frame width/height fractions from centre, positive right/down, within ±3), rotation (degrees), stretchX/Y 0.1-10.",
            "setClipTransform",
        ),
        command(
            "clip_speed",
            "Change a clip's speed",
            "Set speed 0.0625-16 (2=double), keeping the same source span and changing timeline duration.",
            "setClipSpeed",
        ),
        command(
            "title_add",
            "Add a title",
            "Place a title at `start` seconds for `duration` (default 4s). `style` needs only nondefault fields: content, fontFamily, fontSize (frame-height fraction, default 0.09), fontWeight 100-900, color (#rrggbb), align, background, strokeWidth, etc. `offsetY` is a frame-height fraction from centre, positive down. Without trackId, `above: true` chooses a lane above the picture. Returns `createdId`; use title_style_words for later word styling.",
            "addTextClip",
        ),
        command(
            "title_style_words",
            "Style some of a title's words",
            "Style title characters in [start, end), counted in characters, not bytes, as Text-tab selection does. Patch fields override existing word/title styles: color (#rrggbb), fontWeight 100-900, italic, underline, strikethrough, fontScale 0.1-10 times title size, strokeColor. Omitted fields and other characters stay unchanged and follow their styles. Typed text carries word styles; timeline_read lists `textRuns`.",
            "styleTextRange",
        ),
        command(
            "title_clear_word_styles",
            "Clear words' own looks",
            "Clear word-style overrides in [start,end) when both bounds are supplied; otherwise clear all. Characters follow the title's own style again.",
            "clearTextStyles",
        ),
        Tool {
            name: "captions_add",
            title: "Add captions",
            description: "Add captions in one Undo step: one title per entry from start to end seconds, above the picture. style applies to all; its content is ignored. Default: Hanken Grotesk, weight 600, size 0.04 of frame height. offsetY is a frame-height fraction from centre: default 0.35 near bottom, 0 centre, -0.35 top.",
            read_only: false,
            destructive: false,
            idempotent: false,
            action: Action::Captions,
        },
        command(
            "keyframe_set",
            "Set a keyframe",
            "Set a key at `at`, 0-1 of clip length (start to end), replacing a near-coincident key. `value` uses inspector units. Properties: scale, offsetX, offsetY, rotation, opacity, volume, maskX, maskY, maskWidth, maskHeight, maskRotation, maskRoundness, maskFeather. `ease` controls approach: CSS cubic-bezier [x1,y1,x2,y2], default linear.",
            "setClipKey",
        ),
        command(
            "keyframe_clear",
            "Remove a keyframe",
            "Remove the key on property at position `at` (clip-length fraction), if present.",
            "clearClipKey",
        )
        .destroying(),
        command(
            "effect_layer_add",
            "Add an effect layer",
            "Add an effect layer at start for duration seconds (default 5s), treating everything below. effectId is from effects_list. Opacity via clip_update controls strength. For one clip instead, set its videoEffects via clip_update. With sound: true and an audio package, the layer's kind becomes soundLayer: its filters chain treats the audible mix during its span; opacity is wet/dry and fades are ramps.",
            "addLayerClip",
        ),
        command(
            "effect_key_set",
            "Animate an effect parameter",
            "Key an effect parameter: entry is the zero-based videoEffects index; key and allowed range come from effects_list. at is 0-1 of clip length; value uses that parameter's units and must stay within its range.",
            "setEffectKey",
        ),
        command(
            "track_add",
            "Add a lane",
            "Add a lane to the active timeline on top, or below all with bottom:true. Returns createdId.",
            "addTrack",
        ),
        method(
            "effects_list",
            "List effects",
            "List effect packages: id, name, kind (effect/filter/audio/transition/generator), category; each parameter's key, range, default, unit. Use these to build chains, layers, transitions. kind filters the list.",
            "catalogue.list",
            Raw,
        )
        .reading(),
        method(
            "template_list",
            "List templates",
            "List template folders, names and required slots (placeholder media ids).",
            "template.list",
            Raw,
        )
        .reading(),
        method(
            "template_instantiate",
            "Make a project from a template",
            "Create/open a project from template (folder), location/name (as project_create), filling every slot via fills:[{mediaId, file}]. Returns summary.",
            "template.instantiate",
            Summary,
        ),
        method(
            "export_start",
            "Start an export",
            "Render the open active timeline to output (.mp4), as window Export. Returns job immediately; follow export_wait/export_status. Options: crf (lower is better, default 20), preset (x264 speed, default medium), width/height, rateNum/rateDen, codec (h264/hevc/av1), tenBit, colorRange, hdr. Only one export at a time; another is refused as busy.",
            "export.run",
            Raw,
        ),
        method(
            "export_status",
            "Export status",
            "Returns immediately with job state (running/done/cancelled/failed), stage (cutout/stabilize/rendering/mixing audio/muxing), frames done/total, stage fraction 0-1; completion includes output file/size or error.",
            "export.status",
            Raw,
        )
        .reading(),
        Tool {
            name: "export_wait",
            title: "Wait for an export",
            description: "Wait for a job, with progress, up to timeoutSeconds (default 60, max 600). Returns export_status format; call again if still running at timeout.",
            read_only: true,
            destructive: false,
            idempotent: true,
            action: Action::ExportWait,
        },
        method(
            "export_cancel",
            "Cancel an export",
            "Stop a running export at its next frame; final state cancelled.",
            "export.cancel",
            Raw,
        )
        .destroying(),
        Tool {
            name: "preview_frame",
            title: "Preview a frame",
            description: "Render the true composited timeline frame at time (seconds), including titles/effects/transforms, and return an image. Default fits within 1280 pixels; specify both width/height for another size (max 8192). output (.png) writes there instead, replacing any existing file.",
            // Not read-only: with `output` it writes a file, over one that
            // is there. A client that trusts the hint to skip asking would
            // let an agent overwrite anything under home.
            read_only: false,
            destructive: true,
            idempotent: true,
            action: Action::PreviewFrame,
        },
    ]
}

/// What a tool call came to: MCP content, and whether it is an error the
/// agent should read and correct.
pub struct Outcome {
    /// The content blocks.
    pub content: Vec<Value>,
    /// The same result as JSON, for a client that reads it structured.
    pub structured: Option<Value>,
    /// A tool execution error.
    pub is_error: bool,
}

impl Outcome {
    fn json(value: Value) -> Outcome {
        let text = serde_json::to_string_pretty(&value).unwrap_or_else(|_| value.to_string());
        Outcome {
            content: vec![json!({ "type": "text", "text": text })],
            structured: value.is_object().then_some(value),
            is_error: false,
        }
    }

    fn error(error: &ApiError) -> Outcome {
        let code = serde_json::to_value(error.code)
            .ok()
            .and_then(|code| code.as_str().map(str::to_owned))
            .unwrap_or_default();
        Outcome {
            content: vec![
                json!({ "type": "text", "text": format!("{} (code: {code})", error.message) }),
            ],
            structured: Some(json!({ "error": { "code": code, "message": error.message } })),
            is_error: true,
        }
    }
}

/// What a call may use besides its arguments.
pub struct Context<'a> {
    /// Where requests go.
    pub backend: &'a mut dyn Backend,
    /// Set when the client cancels the call.
    pub cancelled: &'a AtomicBool,
    /// Reports progress, when the client asked for it: done so far, out
    /// of a total, and a sentence.
    pub progress: Option<&'a dyn Fn(f64, f64, String)>,
}

/// The tools with their schemas, made once.
pub struct Toolbox {
    tools: Vec<(Tool, Value)>,
    schemas: Schemas,
}

impl Toolbox {
    /// Every tool in [`catalogue`], with the schema the API gives it.
    /// Panics on a tool whose method or command the API does not have: a
    /// test builds this, so the panic is a failed build, not a user's.
    pub fn new() -> Toolbox {
        let preserve = std::env::var_os("ELMOHAMDY_MCP_EXPLICIT_ENUM_TYPES").as_deref()
            == Some(std::ffi::OsStr::new("1"));
        Self::with_explicit_enum_types(preserve)
    }

    /// Keep explicit enum/const types for converters that need them. This mode
    /// trades a larger schema payload for compatibility; it has its own budget
    /// measurements and is not certified against any particular client.
    pub fn with_explicit_enum_types(preserve: bool) -> Toolbox {
        let schemas = Schemas::generate();
        let tools = catalogue()
            .into_iter()
            .map(|tool| {
                let mut schema = input_schema(&schemas, &tool)
                    .unwrap_or_else(|| panic!("the API has nothing for the {} tool", tool.name));
                if preserve {
                    crate::schema_factor::factor_preserving_enum_types(&mut schema);
                } else {
                    crate::schema_factor::factor(&mut schema);
                }
                (tool, schema)
            })
            .collect();
        eprintln!(
            "Elmohamdy Studio MCP schema mode: {} (object-union factoring enabled)",
            if preserve {
                "explicit-enum-types"
            } else {
                "compact"
            }
        );
        Toolbox { tools, schemas }
    }

    /// `tools/list`'s list.
    pub fn list(&self) -> Vec<Value> {
        self.tools
            .iter()
            .map(|(tool, schema)| {
                json!({
                    "name": tool.name,
                    "title": tool.title,
                    "description": tool.description,
                    "inputSchema": schema,
                    "annotations": {
                        "title": tool.title,
                        "readOnlyHint": tool.read_only,
                        "destructiveHint": tool.destructive,
                        "idempotentHint": tool.idempotent,
                        "openWorldHint": false,
                    },
                })
            })
            .collect()
    }

    /// The tool called `name`, with its schema.
    pub fn find(&self, name: &str) -> Option<&(Tool, Value)> {
        self.tools.iter().find(|(tool, _)| tool.name == name)
    }

    /// The schemas tools are cut from.
    pub fn schemas(&self) -> &Schemas {
        &self.schemas
    }

    /// Runs the tool `name`; `None` when there is no such tool.
    pub fn call(&self, name: &str, arguments: Value, context: Context<'_>) -> Option<Outcome> {
        let (tool, _) = self.find(name)?;
        let arguments = match arguments {
            Value::Null => Value::Object(Map::new()),
            other => other,
        };
        Some(match run(tool, arguments, context) {
            Ok(outcome) => outcome,
            Err(error) => Outcome::error(&error),
        })
    }
}

impl Default for Toolbox {
    fn default() -> Self {
        Toolbox::new()
    }
}

/// The schema a tool's arguments follow.
fn input_schema(schemas: &Schemas, tool: &Tool) -> Option<Value> {
    match tool.action {
        Action::Method { method, .. } => schemas.method(method),
        Action::Command { op } => schemas.command(op),
        Action::Version => schemas.method("version"),
        Action::TimelineRead => schemas.method("project.get"),
        Action::ExportWait => {
            let mut schema = schemas.method("export.status")?;
            schema["properties"]["timeoutSeconds"] = json!({
                "type": "number",
                "minimum": 0,
                "maximum": WAIT_LONGEST,
                "default": WAIT_DEFAULT,
                "description": "How long to wait, in seconds.",
            });
            Some(schema)
        }
        Action::PreviewFrame => schemas.method("preview.frame"),
        Action::Mask => {
            let update = schemas.command("updateClip")?;
            let mut mask = schemas.def("ClipMask")?;
            mask["type"] = json!(["object", "null"]);
            mask["description"] = json!("The shape and its numbers, or null to take the mask off.");
            Some(json!({
                "type": "object",
                "properties": {
                    "path": update.pointer("/properties/path")?.clone(),
                    "clipId": update.pointer("/properties/clipId")?.clone(),
                    "mask": mask,
                },
                "required": ["path", "clipId", "mask"],
            }))
        }
        Action::Captions => {
            let path = schemas
                .method("project.get")?
                .pointer("/properties/path")?
                .clone();
            let mut style = schemas.def("TextStyle")?;
            style["description"] = json!(
                "The look every caption shares, as a title's style; only the fields that differ from the default are needed. Its content is replaced by each caption's text."
            );
            Some(json!({
                "type": "object",
                "properties": {
                    "path": path,
                    "captions": {
                        "type": "array",
                        "minItems": 1,
                        "description": "The captions, each shown from start to end.",
                        "items": {
                            "type": "object",
                            "properties": {
                                "start": { "type": "number", "minimum": 0, "description": "When it appears, in seconds on the timeline." },
                                "end": { "type": "number", "minimum": 0, "description": "When it goes, in seconds on the timeline; after start." },
                                "text": { "type": "string", "description": "The words. A newline breaks the line." },
                            },
                            "required": ["start", "end", "text"],
                        },
                    },
                    "style": style,
                    "offsetY": {
                        "type": "number",
                        "default": 0.35,
                        "minimum": -3,
                        "maximum": 3,
                        "description": "Vertical placement as a fraction of frame height from the centre, positive down.",
                    },
                },
                "required": ["path", "captions"],
            }))
        }
    }
}

/// A request from a method's arguments.
fn request(method: &str, mut arguments: Value) -> Result<Request, ApiError> {
    let Some(fields) = arguments.as_object_mut() else {
        return Err(ApiError::invalid("the arguments are an object"));
    };
    fields.insert("method".to_owned(), json!(method));
    serde_json::from_value(arguments)
        .map_err(|error| ApiError::invalid(format!("invalid arguments: {error}")))
}

/// `edit.apply` of one command, from the command's arguments and the
/// project's `path` beside them.
fn edit(op: &str, mut arguments: Value) -> Result<Request, ApiError> {
    let Some(fields) = arguments.as_object_mut() else {
        return Err(ApiError::invalid("the arguments are an object"));
    };
    let path = fields
        .remove("path")
        .ok_or_else(|| ApiError::invalid("invalid arguments: missing field `path`"))?;
    fields.insert("op".to_owned(), json!(op));
    request("edit.apply", json!({ "path": path, "command": arguments }))
}

fn run(tool: &Tool, arguments: Value, context: Context<'_>) -> Result<Outcome, ApiError> {
    let backend = context.backend;
    match tool.action {
        Action::Method { method, reply } => {
            let result = backend.call(request(method, arguments)?)?;
            Ok(Outcome::json(match reply {
                Reply::Raw => result,
                Reply::Summary => summary::view(&result),
            }))
        }
        Action::Command { op } => {
            let result = backend.call(edit(op, arguments)?)?;
            Ok(Outcome::json(summary::view(&result)))
        }
        Action::Version => {
            let mut result = backend.call(request("version", arguments)?)?;
            result["mcp"] = backend.describe();
            Ok(Outcome::json(result))
        }
        Action::TimelineRead => {
            let result = backend.call(request("project.get", arguments)?)?;
            Ok(Outcome::json(summary::view(&result)))
        }
        Action::Captions => {
            let result = backend.call(captions(arguments)?)?;
            Ok(Outcome::json(summary::view(&result)))
        }
        Action::ExportWait => export_wait(arguments, backend, context.cancelled, context.progress),
        Action::PreviewFrame => preview(arguments, backend),
        Action::Mask => {
            let result = backend.call(mask(arguments)?)?;
            Ok(Outcome::json(summary::view(&result)))
        }
    }
}

/// `clip_mask`: a clip patch with only its mask.
fn mask(mut arguments: Value) -> Result<Request, ApiError> {
    let invalid = |why: &str| ApiError::invalid(format!("invalid arguments: {why}"));
    let fields = arguments
        .as_object_mut()
        .ok_or_else(|| invalid("the arguments are an object"))?;
    let path = fields
        .remove("path")
        .ok_or_else(|| invalid("missing field `path`"))?;
    let clip = fields
        .remove("clipId")
        .ok_or_else(|| invalid("missing field `clipId`"))?;
    let mask = fields
        .remove("mask")
        .ok_or_else(|| invalid("missing field `mask`"))?;
    if let Some(unknown) = fields.keys().next() {
        return Err(invalid(&format!("unknown field `{unknown}`")));
    }
    edit(
        "updateClip",
        json!({ "path": path, "clipId": clip, "patch": { "mask": mask } }),
    )
}

/// `captions_add`: one batch of titles.
fn captions(mut arguments: Value) -> Result<Request, ApiError> {
    let invalid = |why: &str| ApiError::invalid(format!("invalid arguments: {why}"));
    let fields = arguments
        .as_object_mut()
        .ok_or_else(|| invalid("the arguments are an object"))?;
    let path = fields
        .remove("path")
        .ok_or_else(|| invalid("missing field `path`"))?;
    let captions = match fields.remove("captions") {
        Some(Value::Array(captions)) if !captions.is_empty() => captions,
        _ => return Err(invalid("`captions` is a list of {start, end, text}")),
    };
    let offset = match fields.remove("offsetY") {
        None | Some(Value::Null) => 0.35,
        Some(value) => value
            .as_f64()
            .ok_or_else(|| invalid("`offsetY` is a number"))?,
    };
    let style = match fields.remove("style") {
        None | Some(Value::Null) => json!({
            "fontFamily": "Hanken Grotesk",
            "fontSize": 0.04,
            "fontWeight": 600,
        }),
        // Some words' looks are about one title's words, not every
        // caption's, so a style's runs do not carry over.
        Some(Value::Object(mut style)) => {
            style.remove("runs");
            Value::Object(style)
        }
        Some(_) => return Err(invalid("`style` is an object")),
    };
    if let Some(unknown) = fields.keys().next() {
        return Err(invalid(&format!("unknown field `{unknown}`")));
    }
    let mut commands = Vec::with_capacity(captions.len());
    for (index, caption) in captions.iter().enumerate() {
        let number = |key: &str| caption.get(key).and_then(Value::as_f64);
        let (Some(start), Some(end), Some(text)) = (
            number("start"),
            number("end"),
            caption.get("text").and_then(Value::as_str),
        ) else {
            return Err(invalid(&format!(
                "caption {index} needs a start, an end and a text"
            )));
        };
        if !(start >= 0.0 && end > start) {
            return Err(invalid(&format!(
                "caption {index} ends at {end} s, not after its start at {start} s"
            )));
        }
        let mut style = style.clone();
        style["content"] = json!(text);
        commands.push(json!({
            "op": "addTextClip",
            "trackId": null,
            "above": true,
            "start": start,
            "duration": end - start,
            "style": style,
            "offsetY": offset,
        }));
    }
    request(
        "edit.apply",
        json!({ "path": path, "command": { "op": "batch", "commands": commands } }),
    )
}

/// `export_wait`: the job's status once it has ended, or when the time is
/// up, with progress reported on the way.
fn export_wait(
    mut arguments: Value,
    backend: &mut dyn Backend,
    cancelled: &AtomicBool,
    progress: Option<&dyn Fn(f64, f64, String)>,
) -> Result<Outcome, ApiError> {
    let timeout = match arguments
        .as_object_mut()
        .and_then(|fields| fields.remove("timeoutSeconds"))
    {
        None | Some(Value::Null) => WAIT_DEFAULT,
        Some(value) => value
            .as_f64()
            .filter(|seconds| seconds.is_finite() && *seconds >= 0.0)
            .ok_or_else(|| {
                ApiError::invalid("invalid arguments: `timeoutSeconds` is a number of seconds")
            })?
            .min(WAIT_LONGEST),
    };
    let status = request("export.status", arguments)?;
    let until = Instant::now() + Duration::from_secs_f64(timeout);
    let mut reported = -1.0_f64;
    loop {
        let mut current = backend.call(status.clone())?;
        let running = current["state"] == "running";
        if let Some(progress) = progress {
            let stage = current["stage"].as_str().unwrap_or_default();
            let place = stage_place(stage) as f64;
            let fraction = current["fraction"].as_f64().unwrap_or(0.0).clamp(0.0, 1.0);
            let overall = if running {
                ((place + fraction) / STAGES as f64 * 100.0).min(99.9)
            } else {
                100.0
            };
            // A progress value must rise; a stage that starts over at 0
            // says nothing new until it passes where the last one was.
            if overall > reported {
                reported = overall;
                let frames = match (current["frame"].as_i64(), current["total"].as_i64()) {
                    (Some(frame), Some(total)) if total > 0 => format!(" {frame}/{total}"),
                    _ => String::new(),
                };
                let state = current["state"].as_str().unwrap_or_default();
                progress(
                    (overall * 10.0).round() / 10.0,
                    100.0,
                    format!("{state} {stage}{frames}").trim().to_owned(),
                );
            }
        }
        if !running {
            return Ok(Outcome::json(current));
        }
        if cancelled.load(Ordering::Relaxed) {
            return Err(ApiError::new(
                ErrorCode::Cancelled,
                "stopped waiting; the export goes on",
            ));
        }
        if Instant::now() >= until {
            current["note"] = json!("still running: call export_wait again, or export_status");
            return Ok(Outcome::json(current));
        }
        std::thread::sleep(POLL);
    }
}

/// `preview_frame`: the picture as an image, or the file written.
fn preview(mut arguments: Value, backend: &mut dyn Backend) -> Result<Outcome, ApiError> {
    let wants_file = arguments
        .get("output")
        .is_some_and(|output| !output.is_null());
    let sized = ["width", "height"]
        .iter()
        .all(|key| arguments.get(*key).is_some_and(|value| !value.is_null()));
    if !wants_file && !sized {
        // The timeline's own frame, fitted within PREVIEW_SIDE.
        let path = arguments.get("path").cloned().unwrap_or(Value::Null);
        let view = backend.call(request("project.get", json!({ "path": path }))?)?;
        let width = view
            .pointer("/settings/width")
            .and_then(Value::as_f64)
            .unwrap_or(1920.0);
        let height = view
            .pointer("/settings/height")
            .and_then(Value::as_f64)
            .unwrap_or(1080.0);
        let scale = (PREVIEW_SIDE / width.max(height)).min(1.0);
        if let Some(fields) = arguments.as_object_mut() {
            fields.insert(
                "width".to_owned(),
                json!(((width * scale).round() as u32).max(1)),
            );
            fields.insert(
                "height".to_owned(),
                json!(((height * scale).round() as u32).max(1)),
            );
        }
    }
    let time = arguments.get("time").cloned().unwrap_or(Value::Null);
    let result = backend.call(request("preview.frame", arguments)?)?;
    let Some(png) = result.get("png").and_then(Value::as_str) else {
        return Ok(Outcome::json(result));
    };
    Ok(Outcome {
        content: vec![
            json!({ "type": "image", "data": png, "mimeType": "image/png" }),
            json!({
                "type": "text",
                "text": format!("The frame at {time} s, {}×{}.", result["width"], result["height"]),
            }),
        ],
        structured: Some(
            json!({ "width": result["width"], "height": result["height"], "time": time }),
        ),
        is_error: false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schema::check;

    /// One call each tool may take, as an agent would write it.
    fn samples() -> Vec<(&'static str, Value)> {
        vec![
            ("concat_version", json!({})),
            ("project_list", json!({})),
            (
                "project_create",
                json!({ "location": "/tmp", "name": "Cut", "video": { "width": 1080, "height": 1920, "rateNum": 30, "rateDen": 1 } }),
            ),
            ("project_open", json!({ "path": "/tmp/Cut" })),
            ("project_save", json!({ "path": "/tmp/Cut" })),
            ("project_close", json!({ "path": "/tmp/Cut", "save": true })),
            ("timeline_read", json!({ "path": "/tmp/Cut" })),
            ("project_get", json!({ "path": "/tmp/Cut" })),
            (
                "project_set_video",
                json!({ "path": "/tmp/Cut", "video": { "width": 1920, "height": 1080, "rateNum": 30000, "rateDen": 1001 } }),
            ),
            ("media_probe", json!({ "path": "/tmp/a.mp4" })),
            (
                "media_import",
                json!({ "path": "/tmp/Cut", "file": "/tmp/a.mp4" }),
            ),
            (
                "edit_apply",
                json!({ "path": "/tmp/Cut", "command": { "op": "addTrack" } }),
            ),
            ("edit_undo", json!({ "path": "/tmp/Cut" })),
            ("edit_redo", json!({ "path": "/tmp/Cut" })),
            (
                "clip_add",
                json!({ "path": "/tmp/Cut", "mediaId": "m1", "trackId": "t1", "start": 2.5 }),
            ),
            (
                "clip_trim",
                json!({ "path": "/tmp/Cut", "clipId": "c1", "edge": "end", "delta": -1.0, "ripple": true }),
            ),
            (
                "clips_split",
                json!({ "path": "/tmp/Cut", "clipIds": ["c1"], "time": 3.0 }),
            ),
            (
                "clips_move",
                json!({ "path": "/tmp/Cut", "moves": [{ "clipId": "c1", "start": 0.0, "trackId": "t2" }] }),
            ),
            (
                "clips_remove",
                json!({ "path": "/tmp/Cut", "clipIds": ["c1"], "ripple": false }),
            ),
            (
                "clip_update",
                json!({ "path": "/tmp/Cut", "clipId": "c1", "patch": { "volume": 0.5, "crop": null, "transitionIn": { "id": "cross-fade", "duration": 0.5 }, "videoEffects": [{ "id": "concat.warm", "params": { "amount": 0.4 } }] } }),
            ),
            (
                "clip_transform",
                json!({ "path": "/tmp/Cut", "clipId": "c1", "scale": 1.2, "rotation": 15.0 }),
            ),
            (
                "clip_speed",
                json!({ "path": "/tmp/Cut", "clipId": "c1", "speed": 0.5 }),
            ),
            (
                "title_add",
                json!({ "path": "/tmp/Cut", "start": 1.0, "duration": 3.0, "above": true, "style": { "content": "Hello", "fontSize": 0.08, "align": "left" }, "offsetY": -0.3 }),
            ),
            (
                "title_style_words",
                json!({ "path": "/tmp/Cut", "clipId": "c1", "start": 0, "end": 4, "patch": { "color": "#ffd400", "fontWeight": 800 } }),
            ),
            (
                "title_clear_word_styles",
                json!({ "path": "/tmp/Cut", "clipId": "c1" }),
            ),
            (
                "captions_add",
                json!({ "path": "/tmp/Cut", "captions": [{ "start": 0.0, "end": 1.5, "text": "Hi" }], "style": { "color": "#ffff00" }, "offsetY": 0.3 }),
            ),
            (
                "keyframe_set",
                json!({ "path": "/tmp/Cut", "clipId": "c1", "property": "scale", "at": 0.0, "value": 1.0, "ease": [0.42, 0.0, 0.58, 1.0] }),
            ),
            (
                "keyframe_clear",
                json!({ "path": "/tmp/Cut", "clipId": "c1", "property": "opacity", "at": 1.0 }),
            ),
            (
                "effect_layer_add",
                json!({ "path": "/tmp/Cut", "start": 0.0, "duration": 2.0, "effectId": "concat.warm", "name": "Warm", "trackId": null }),
            ),
            (
                "effect_key_set",
                json!({ "path": "/tmp/Cut", "clipId": "c1", "entry": 0, "key": "amount", "at": 0.5, "value": 0.8 }),
            ),
            ("track_add", json!({ "path": "/tmp/Cut", "bottom": false })),
            (
                "clips_add_sequence",
                json!({ "path": "/tmp/Cut", "mediaIds": ["m1", "m2"], "start": 0.0 }),
            ),
            (
                "clip_mask",
                json!({ "path": "/tmp/Cut", "clipId": "c1", "mask": { "shape": "heart", "width": 0.5, "feather": 0.1, "invert": true } }),
            ),
            (
                "clip_stabilize",
                json!({ "path": "/tmp/Cut", "clipId": "c1", "stabilize": { "smoothness": 0.7, "maxZoom": 1.2, "tripod": false } }),
            ),
            (
                "clip_frame",
                json!({ "path": "/tmp/Cut", "clipId": "c1", "framing": "fill" }),
            ),
            (
                "timeline_background",
                json!({ "path": "/tmp/Cut", "timelineId": "tl1", "background": { "kind": "blur", "amount": 0.5 } }),
            ),
            (
                "timeline_linkage",
                json!({ "path": "/tmp/Cut", "timelineId": "tl1", "on": false }),
            ),
            ("effects_list", json!({ "kind": "transition" })),
            ("template_list", json!({})),
            (
                "template_instantiate",
                json!({ "template": "/t", "location": "/tmp", "name": "From", "fills": [{ "mediaId": "m1", "file": "/tmp/a.mp4" }] }),
            ),
            (
                "export_start",
                json!({ "path": "/tmp/Cut", "output": "/tmp/cut.mp4", "crf": 23, "codec": "h264" }),
            ),
            ("export_status", json!({ "job": "j1" })),
            ("export_wait", json!({ "job": "j1", "timeoutSeconds": 5 })),
            ("export_cancel", json!({ "job": "j1" })),
            (
                "preview_frame",
                json!({ "path": "/tmp/Cut", "time": 1.5, "width": 320, "height": 180 }),
            ),
        ]
    }

    #[test]
    fn every_tool_has_a_schema_and_a_sample_and_names_are_unique() {
        let toolbox = Toolbox::new();
        let listed = toolbox.list();
        let samples = samples();
        assert_eq!(listed.len(), samples.len(), "a sample for every tool");
        let mut names: Vec<&str> = listed
            .iter()
            .filter_map(|tool| tool["name"].as_str())
            .collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), listed.len(), "unique names");
        for tool in &listed {
            let name = tool["name"].as_str().expect("named");
            assert!(
                name.len() <= 64 && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_'),
                "{name}"
            );
            assert_eq!(tool["inputSchema"]["type"], "object", "{name}");
            assert!(
                tool["description"]
                    .as_str()
                    .is_some_and(|text| text.len() > 40),
                "{name}"
            );
        }
    }

    /// The round trip: what each tool's schema accepts is what its Rust
    /// type reads, and what the Rust type writes the schema accepts.
    #[test]
    fn every_sample_fits_its_schema_and_reads_as_its_request() {
        let toolbox = Toolbox::new();
        for (name, sample) in samples() {
            let (tool, schema) = toolbox.find(name).unwrap_or_else(|| panic!("no {name}"));
            check(schema, &sample, schema, name).unwrap_or_else(|why| panic!("{why}"));
            let built = match tool.action {
                Action::Method { method, .. } => request(method, sample.clone()),
                Action::Command { op } => edit(op, sample.clone()),
                Action::Version => request("version", sample.clone()),
                Action::TimelineRead => request("project.get", sample.clone()),
                Action::Captions => captions(sample.clone()),
                Action::ExportWait => {
                    let mut sample = sample.clone();
                    sample
                        .as_object_mut()
                        .map(|fields| fields.remove("timeoutSeconds"));
                    request("export.status", sample)
                }
                Action::PreviewFrame => request("preview.frame", sample.clone()),
                Action::Mask => mask(sample.clone()),
            };
            let built = built.unwrap_or_else(|error| panic!("{name}: {error}"));
            // Back again: the request as the API writes it fits the API's
            // own schema for requests.
            let written = serde_json::to_value(&built).expect("writes");
            let root = concat_api::request_schema();
            check(&root, &written, &root, name).unwrap_or_else(|why| panic!("{why}"));
        }
    }

    /// A backend whose export reports the statuses it is given, in order,
    /// the last for ever.
    struct Statuses(std::collections::VecDeque<Value>);

    impl Backend for Statuses {
        fn call(&mut self, _request: Request) -> Result<Value, ApiError> {
            let status = if self.0.len() > 1 {
                self.0.pop_front()
            } else {
                self.0.front().cloned()
            };
            Ok(status.expect("a status"))
        }

        fn describe(&self) -> Value {
            json!({ "mode": "test" })
        }
    }

    /// An export that mixes sound and muxes it reports the stages the
    /// exporter names - "rendering", "mixing audio", "muxing" - and the
    /// wait's progress climbs through them to the end.
    #[test]
    fn export_wait_progress_follows_the_stages_the_exporter_reports() {
        let running = |stage: &str, frame: i64, total: i64| {
            json!({ "state": "running", "stage": stage, "frame": frame, "total": total,
                    "fraction": if total > 0 { frame as f64 / total as f64 } else { 0.0 } })
        };
        let mut backend = Statuses(
            [
                running("rendering", 50, 100),
                running("mixing audio", 0, 100),
                running("muxing", 100, 100),
                json!({ "state": "done", "stage": "muxing", "frame": 100, "total": 100, "fraction": 1.0 }),
            ]
            .into(),
        );
        let seen = std::cell::RefCell::new(Vec::new());
        let report =
            |progress: f64, total: f64, _: String| seen.borrow_mut().push((progress, total));
        let cancelled = AtomicBool::new(false);
        let outcome = export_wait(
            json!({ "job": "j1" }),
            &mut backend,
            &cancelled,
            Some(&report),
        )
        .expect("waits");
        assert!(!outcome.is_error);
        assert_eq!(
            *seen.borrow(),
            vec![(50.0, 100.0), (60.0, 100.0), (99.9, 100.0), (100.0, 100.0)]
        );
    }

    #[test]
    fn a_wrong_argument_is_refused_by_the_schema_and_by_the_type_alike() {
        let toolbox = Toolbox::new();
        let (_, schema) = toolbox.find("clip_speed").expect("a tool");
        let wrong = json!({ "path": "/p", "clipId": "c1", "speed": "fast" });
        assert!(check(schema, &wrong, schema, "clip_speed").is_err());
        let error = edit("setClipSpeed", wrong).expect_err("refused");
        assert_eq!(error.code, ErrorCode::Invalid);
        let missing = request("project.open", json!({}));
        assert!(missing.expect_err("refused").message.contains("path"));
        assert!(
            captions(json!({ "path": "/p", "captions": [{ "start": 2, "end": 1, "text": "x" }] }))
                .is_err()
        );
    }
    #[test]
    fn version_preserves_backend_capabilities_without_inventing_role_support() {
        for preserve in [false, true] {
            let toolbox = Toolbox::with_explicit_enum_types(preserve);
            for capabilities in [
                json!([]),
                json!(["events"]),
                json!(["events", "track-role-metadata-v1", "future-test-capability"]),
            ] {
                let reply = json!({"version":"test", "capabilities":capabilities});
                let mut backend = Statuses([reply.clone()].into());
                let cancelled = AtomicBool::new(false);
                let outcome = toolbox
                    .call(
                        "concat_version",
                        json!({}),
                        Context {
                            backend: &mut backend,
                            cancelled: &cancelled,
                            progress: None,
                        },
                    )
                    .expect("version tool");
                assert!(!outcome.is_error);
                let mut expected = reply;
                expected["mcp"] = json!({"mode":"test"});
                assert_eq!(outcome.structured, Some(expected.clone()));
                assert_eq!(
                    serde_json::from_str::<Value>(
                        outcome.content[0]["text"].as_str().expect("text")
                    )
                    .expect("JSON"),
                    expected
                );
            }
        }
    }

    #[test]
    fn optional_paper_cut_reasons_match_wire_schema_and_request_in_both_modes() {
        for preserve in [false, true] {
            let toolbox = Toolbox::with_explicit_enum_types(preserve);
            let (_, schema) = toolbox.find("edit_apply").expect("edit tool");
            for reason in [None, Some(json!("")), Some(json!("Full requested action"))] {
                let mut shot = json!({"mediaId":"m1","sourceIn":0.0,"sourceOut":2.0});
                if let Some(reason) = reason {
                    shot["rationale"] = reason;
                }
                let arguments = json!({"path":"/p","command":{"op":"assemblePaperCut","shots":[shot],"keepAudio":false}});
                assert!(check(schema, &arguments, schema, "optional reason").is_ok());
                let parsed = request("edit.apply", arguments).expect("typed request");
                let serialized = serde_json::to_value(parsed).unwrap();
                assert!(serialized["command"]["shots"][0]["rationale"].is_string());
            }
            let invalid = json!({"path":"/p","command":{"op":"assemblePaperCut","shots":[{"mediaId":"m1","sourceIn":0.0,"sourceOut":2.0,"rationale":null}],"keepAudio":false}});
            assert!(check(schema, &invalid, schema, "null reason").is_err());
            assert!(request("edit.apply", invalid).is_err());
        }
    }

    #[test]
    fn factoring_every_tool_keeps_annotations_and_is_idempotent() {
        fn annotations(
            value: &Value,
            path: String,
            found: &mut std::collections::BTreeMap<String, Value>,
        ) {
            match value {
                Value::Object(map) => {
                    for (key, child) in map {
                        let at = format!("{path}/{key}");
                        if matches!(
                            key.as_str(),
                            "description" | "title" | "default" | "examples" | "$comment"
                        ) {
                            found.insert(at, child.clone());
                        } else {
                            annotations(child, at, found);
                        }
                    }
                }
                Value::Array(items) => {
                    for (index, child) in items.iter().enumerate() {
                        annotations(child, format!("{path}/{index}"), found);
                    }
                }
                _ => (),
            }
        }
        let schemas = Schemas::generate();
        for preserve in [false, true] {
            for tool in catalogue() {
                let original = input_schema(&schemas, &tool).expect("schema");
                let mut factored = original.clone();
                let factor = if preserve {
                    crate::schema_factor::factor_preserving_enum_types
                } else {
                    crate::schema_factor::factor
                };
                factor(&mut factored);
                let once = factored.clone();
                factor(&mut factored);
                assert_eq!(once, factored, "{} preserve={preserve}", tool.name);
                let mut before = std::collections::BTreeMap::new();
                let mut after = std::collections::BTreeMap::new();
                annotations(&original, String::new(), &mut before);
                annotations(&factored, String::new(), &mut after);
                assert_eq!(before, after, "{} preserve={preserve}", tool.name);
            }
        }
    }

    #[test]
    fn explicit_enum_type_fallback_accepts_every_existing_sample() {
        let toolbox = Toolbox::with_explicit_enum_types(true);
        for (name, sample) in samples() {
            let (_, schema) = toolbox.find(name).expect("tool");
            check(schema, &sample, schema, name).unwrap_or_else(|why| panic!("{why}"));
        }
        let (_, edit) = toolbox.find("edit_apply").unwrap();
        assert_eq!(
            edit["$defs"]["Command"]["oneOf"][0]["properties"]["op"]["type"],
            "string"
        );
    }

    #[test]
    fn fallback_all_tools_keep_literal_types_and_only_move_object_constraints() {
        fn erase_object_constraints(schema: &mut Value, check_literals: bool, at: &str) {
            let Some(map) = schema.as_object_mut() else {
                return;
            };
            if check_literals {
                if map.contains_key("const") {
                    assert!(map.contains_key("type"), "untyped const in {at}");
                }
                if let Some(Value::Array(values)) = map.get("enum")
                    && !values.is_empty()
                    && values.iter().all(Value::is_string)
                {
                    assert_eq!(
                        map.get("type").and_then(Value::as_str),
                        Some("string"),
                        "untyped enum in {at}"
                    );
                }
            }
            if map.get("type").is_some_and(|v| v == "object") {
                map.remove("type");
            }
            map.remove("required");
            for key in [
                "$defs",
                "properties",
                "patternProperties",
                "dependentSchemas",
            ] {
                if let Some(Value::Object(children)) = map.get_mut(key) {
                    for child in children.values_mut() {
                        erase_object_constraints(child, check_literals, at);
                    }
                }
            }
            for key in ["oneOf", "anyOf", "allOf", "prefixItems"] {
                if let Some(Value::Array(children)) = map.get_mut(key) {
                    for child in children {
                        erase_object_constraints(child, check_literals, at);
                    }
                }
            }
            for key in [
                "items",
                "additionalProperties",
                "contains",
                "propertyNames",
                "not",
                "if",
                "then",
                "else",
                "unevaluatedProperties",
                "unevaluatedItems",
            ] {
                if let Some(child) = map.get_mut(key) {
                    erase_object_constraints(child, check_literals, at);
                }
            }
        }
        let schemas = Schemas::generate();
        let toolbox = Toolbox::with_explicit_enum_types(true);
        for tool in catalogue() {
            let mut original = input_schema(&schemas, &tool).expect("schema");
            let mut fallback = toolbox.find(tool.name).expect("tool").1.clone();
            erase_object_constraints(&mut original, false, tool.name);
            erase_object_constraints(&mut fallback, true, tool.name);
            assert_eq!(
                original, fallback,
                "only object type/required may move: {}",
                tool.name
            );
        }
    }

    #[test]
    fn help_keeps_copyable_codec_file_and_bezier_identifiers() {
        let toolbox = Toolbox::new();
        let description = |name| toolbox.find(name).unwrap().0.description;
        for term in [".mp4", "x264", "h264/hevc/av1"] {
            assert!(description("export_start").contains(term));
        }
        assert!(description("keyframe_set").contains("[x1,y1,x2,y2]"));
        assert!(description("project_create").contains("1920x1080"));
        for tool in catalogue() {
            for damaged in [
                ".mp 4",
                "x 264",
                "h 264",
                "av 1",
                "[x 1",
                "1920x 1080",
                "1280pixels",
            ] {
                assert!(
                    !tool.description.contains(damaged),
                    "{}: {damaged}",
                    tool.name
                );
            }
        }
    }
}
