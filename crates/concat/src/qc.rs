//! هل الملف اللي التصدير كتبه سليم؟
//!
//! The check runs after the export, on the file itself: its length against the
//! timeline, its rate and size, whether there is sound and whether that sound
//! is silence, black frames where there should be picture, and a bitrate so low
//! the encoder gave up. The measuring lives in `tools/qc/qc.py` so the command
//! line can run the same check on the same file; this only runs it and carries
//! its answer back as the one line a person reads.

use std::path::Path;
use std::process::Command;

/// The sentence to show for `path`, measured against what the export promised.
///
/// A pass is one short line. A fault is the specific fault and where. If the
/// check itself cannot run, that is said plainly rather than reported as a pass:
/// a file nobody measured is not a sound file.
pub fn check(
    path: &Path,
    seconds: f64,
    fps: f64,
    width: u32,
    height: u32,
    cover_at: Option<f64>,
) -> String {
    let script = concat_ui::resources::resource_path("tools/qc/qc.py");
    let python = crate::python::executable();
    let mut command = Command::new(&python);
    // `-X utf8`: a Windows console hands Python an ASCII stdout, and it then
    // writes Arabic as \u0645 escapes - the sentence reaches the window
    // unreadable. The app's own folder is named outright, because an installed
    // copy has nothing called ffprobe on PATH: it ships one beside the exe.
    // Everything after the script path is the script's, never python's.
    command.arg("-I").arg("-X").arg("utf8").arg(&script);
    command
        .arg("--file")
        .arg(path)
        .arg("--expected-size")
        .arg(format!("{width}x{height}"));
    if seconds > 0.0 {
        command.arg("--expected-duration").arg(format!("{seconds:.3}"));
    }
    if fps > 0.0 {
        command.arg("--expected-fps").arg(format!("{fps:.3}"));
    }
    if let Ok(exe) = std::env::current_exe()
        && let Some(folder) = exe.parent()
    {
        command.arg("--tools-dir").arg(folder);
    }
    // The handoff pack, written by the same tool that measures the file: a
    // sheet and a poster frame beside the export, only for a file that
    // passed, so a broken file is never wrapped up as if it were finished.
    command.arg("--pack");
    // The frame the person picked, when they picked one; without it the
    // check takes the quarter-in frame the export has always used.
    if let Some(at) = cover_at.filter(|at| at.is_finite() && *at >= 0.0) {
        command.arg("--cover-at").arg(format!("{at:.3}"));
    }
    command.arg("--json");
    let output = match command.output() {
        Ok(output) => output,
        Err(error) => return format!("مشكلة: مش قدرت أفحص الملف: {error}"),
    };
    let said = String::from_utf8_lossy(&output.stdout);
    let parsed: serde_json::Value = match serde_json::from_str(said.trim()) {
        Ok(value) => value,
        Err(_) => {
            let why = String::from_utf8_lossy(&output.stderr);
            let why = why.trim();
            return if why.is_empty() {
                "مشكلة: الفحص مرجعش إجابة".to_owned()
            } else {
                format!("مشكلة: الفحص وقف: {why}")
            };
        }
    };
    let lines: Vec<String> = parsed
        .get("said")
        .and_then(|value| value.as_array())
        .map(|lines| {
            lines
                .iter()
                .filter_map(|line| line.as_str().map(str::to_owned))
                .collect()
        })
        .unwrap_or_default();
    // The numbers stay out of the way: in the log, where they cost nothing
    // and are there when something is wrong. The one sentence is the report.
    if let Some(measured) = parsed.get("measured") {
        log::info!("export qc measured: {measured}");
    }
    if let Some(cover) = parsed
        .get("pack")
        .and_then(|pack| pack.get("cover"))
        .and_then(|cover| cover.as_str())
        .filter(|cover| !cover.is_empty())
    {
        log::info!("export qc cover: {cover}");
    }
    if lines.is_empty() {
        "مشكلة: الفحص مرجعش إجابة".to_owned()
    } else {
        lines.join(" · ")
    }
}
