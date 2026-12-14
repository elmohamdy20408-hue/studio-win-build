// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Jareer Abdullah and Concat contributors

//! A record of the edits a person makes.
//!
//! The automatic edit is the program's taste; what someone changes after it
//! is theirs, and until now it lived only in that session's undo history.
//! This appends one line per edit to `<app data>/edit-log.jsonl`: which
//! operation, which clips, the parameters exactly as the command carried
//! them, when it happened, and how long after the last automatic edit. A line
//! per edit, never rewritten, so a later pass can learn from real decisions
//! instead of from rules someone wrote down.
//!
//! Nothing here decides anything. A file that cannot be written is logged and
//! forgotten: an edit must never fail because its record did.

use std::io::Write;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use concat_project::Command;

use crate::AppDirs;

/// Where the record is kept, inside the app's data folder.
pub const FILE_NAME: &str = "edit-log.jsonl";

/// The edits made this session, on their way to a file.
pub struct EditLog {
    path: PathBuf,
    /// When the last automatic edit was applied, for the "seconds after it"
    /// figure every manual line carries.
    last_auto: Mutex<Option<SystemTime>>,
}

impl EditLog {
    /// The log in `dirs`' data folder. The file is made on the first line,
    /// not here: a session that edits nothing leaves nothing behind.
    pub fn open(dirs: &AppDirs) -> EditLog {
        EditLog {
            path: dirs.data.join(FILE_NAME),
            last_auto: Mutex::new(None),
        }
    }

    /// Where the lines go.
    pub fn path(&self) -> &std::path::Path {
        &self.path
    }

    /// Records one applied edit.
    ///
    /// An automatic edit - the montage the program makes on its own - is
    /// marked `auto`, and becomes the instant every later line is measured
    /// from.
    pub fn record(&self, command: &Command) {
        let Ok(value) = serde_json::to_value(command) else {
            return;
        };
        let op = value
            .get("op")
            .and_then(|op| op.as_str())
            .unwrap_or("unknown")
            .to_owned();
        let auto = is_automatic(&op);
        let now = SystemTime::now();
        let mut last = match self.last_auto.lock() {
            Ok(last) => last,
            Err(poisoned) => poisoned.into_inner(),
        };
        if auto {
            *last = Some(now);
        }
        let since = last.and_then(|at| now.duration_since(at).ok()).map(|gap| gap.as_secs_f64());
        let line = serde_json::json!({
            "atMs": now.duration_since(UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0),
            "op": op,
            "auto": auto,
            "sinceAutoEditSeconds": since,
            "clipIds": clip_ids(&value),
            "command": value,
        });
        let written = std::fs::create_dir_all(&self.path.parent().unwrap_or(&self.path))
            .and_then(|()| {
                std::fs::OpenOptions::new()
                    .create(true)
                    .append(true)
                    .open(&self.path)
            })
            .and_then(|mut file| writeln!(file, "{line}"));
        if let Err(error) = written {
            log::warn!("edit log: {error}");
        }
    }
}

/// Whether `op` is one of the program's own passes rather than a person's
/// edit: the montage it assembles, and the two cuts it makes from a take's
/// sound. Everything after one of those is measured from it.
fn is_automatic(op: &str) -> bool {
    op.starts_with("assemble") || op == "cutSilences" || op == "cutPauses"
}

/// Every clip a command names, by the field names the commands use.
fn clip_ids(value: &serde_json::Value) -> Vec<String> {
    fn walk(value: &serde_json::Value, out: &mut Vec<String>) {
        match value {
            serde_json::Value::Object(map) => {
                for (key, item) in map {
                    match (key.as_str(), item) {
                        ("clipId", serde_json::Value::String(id)) => out.push(id.clone()),
                        ("clipIds", serde_json::Value::Array(ids)) => {
                            for id in ids {
                                if let serde_json::Value::String(id) = id {
                                    out.push(id.clone());
                                }
                            }
                        }
                        _ => walk(item, out),
                    }
                }
            }
            serde_json::Value::Array(items) => {
                for item in items {
                    walk(item, out);
                }
            }
            _ => {}
        }
    }
    let mut ids = Vec::new();
    walk(value, &mut ids);
    ids.dedup();
    ids
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_clips_a_command_names_are_found() {
        let value = serde_json::json!({
            "op": "splitClips",
            "clipIds": ["c1", "c2"],
            "nested": { "clipId": "c3" }
        });
        assert_eq!(clip_ids(&value), vec!["c1", "c2", "c3"]);
        assert!(clip_ids(&serde_json::json!({"op": "undo"})).is_empty());
    }

    #[test]
    fn a_line_is_written_with_the_operation_and_its_clips() {
        let dir = std::env::temp_dir().join(format!("edit-log-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let log = EditLog::open(&AppDirs { config: dir.clone(), data: dir.clone() });
        log.record(&Command::RemoveClips {
            clip_ids: vec!["c1".into(), "c2".into()],
            ripple: true,
        });
        let text = std::fs::read_to_string(log.path()).unwrap();
        let line: serde_json::Value = serde_json::from_str(text.lines().next().unwrap()).unwrap();
        assert_eq!(line["op"], "removeClips");
        assert_eq!(line["auto"], false);
        assert_eq!(line["clipIds"], serde_json::json!(["c1", "c2"]));
        assert!(line["sinceAutoEditSeconds"].is_null());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
