import json
import pathlib

# ── the window: word the fault in the interface's language ────────────────
path = 'crates/concat/src/host.rs'
text = open(path).read()
old = """    fn error(&self, message: String) {
        let _ = slint::invoke_from_event_loop(move || {
            Shell::with(|shell, app| {
                shell.studio.borrow_mut().notify(&message, true);
                shell.studio.borrow().publish(&app, &shell.models);
            });
        });
    }"""
new = """    fn error(&self, fault: PlaybackFault) {
        // The sentence is written here, in the interface's language, and the
        // device's own words are carried inside it as a detail: an Arabic
        // window does not show an English error because a sound card failed.
        let message = match &fault {
            PlaybackFault::Decode { file, detail } => {
                i18n::tf("playback.decodeFailed", &[file, detail])
            }
            PlaybackFault::StreamFailed => i18n::t("playback.streamFailed"),
            PlaybackFault::NoOutput { detail } => i18n::tf("playback.noOutput", &[detail]),
            PlaybackFault::StreamError { detail } => i18n::tf("playback.streamError", &[detail]),
        };
        let _ = slint::invoke_from_event_loop(move || {
            Shell::with(|shell, app| {
                shell.studio.borrow_mut().notify(&message, true);
                shell.studio.borrow().publish(&app, &shell.models);
            });
        });
    }"""
assert text.count(old) == 1, 'window impl'
text = text.replace(old, new)
open(path, 'w').write(text)

# ── the phone: same faults, its own wording ───────────────────────────────
path = 'crates/concat-mobile/src/lib.rs'
text = open(path).read()
print('mobile impl present:', 'fn error(&self, message: String)' in text)
