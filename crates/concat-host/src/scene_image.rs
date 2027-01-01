// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Jareer Abdullah and Concat contributors

//! Handing a picture he picked to a scene renderer.
//!
//! Some of the scenes are built around a picture: a product, a face, a
//! thumbnail he already has. He picks it out of his own library at the moment
//! he uses the tool, and the scene renders from it.
//!
//! Three things have to hold for that to be a hand-off and not an upload.
//!
//! - The path the picker returns is the path the renderer is given. Not a
//!   copy, not a resized one, not a re-encoded one: a cut-out product depends
//!   on its alpha channel, and anything that decodes and re-encodes the
//!   picture is a place for that alpha to be lost. Nothing here opens the
//!   file for writing.
//! - Nothing in the path can reach the network. A share, a UNC path or an
//!   address is refused with a sentence that says why, rather than quietly
//!   read: the promise that his media does not leave the machine is only
//!   worth what the code that could break it does.
//! - The renderer is a local program, started the way every other tool in the
//!   window is started, with the interpreter in isolated mode. It drives a
//!   browser to draw its frames, so the browser is named here rather than
//!   left to a search: Windows 10 and 11 ship Edge and the scene tool's own
//!   search does not find it, and a scene that quietly renders nothing looks
//!   like a render bug rather than a missing program.
//!
//! What this module does not do is render. The scene side reads the picture
//! and draws with it; this is only the part the window owns.

use std::path::{Path, PathBuf};
use std::process::Command;

/// The picture kinds a scene can be handed. PNG first because it is the one
/// that carries alpha, and a cut-out handed over without its alpha is a white
/// box on a client's video.
pub const KINDS: &[&str] = &["png", "webp", "jpg", "jpeg"];

/// The picture at `path`, as the renderer should be given it, or a sentence
/// saying why it cannot be. The path comes back unchanged - absolute if it
/// was relative - and the file is not touched.
pub fn accept(path: &Path) -> Result<PathBuf, String> {
    let text = path.to_string_lossy().trim().to_owned();
    if text.is_empty() {
        return Err("no picture was chosen".to_owned());
    }
    if text.contains("://") {
        return Err(format!(
            "a scene reads a picture on this machine, not an address: {text}"
        ));
    }
    if is_network(&text) {
        return Err(format!(
            "that picture is on another machine or a share, and a scene reads only this one's own drives: {text}"
        ));
    }
    if !path.exists() {
        return Err(format!("that picture is not there any more - choose it again: {text}"));
    }
    if !path.is_file() {
        return Err(format!("that is a folder, not a picture: {text}"));
    }
    let extension = path
        .extension()
        .map(|extension| extension.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    if !KINDS.contains(&extension.as_str()) {
        return Err(format!(
            "a scene takes a {} picture, and that is a {}",
            KINDS.join(", "),
            if extension.is_empty() { "file with no extension" } else { extension.as_str() }
        ));
    }
    let absolute = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir()
            .map_err(|error| format!("could not tell where {text} is: {error}"))?
            .join(path)
    };
    Ok(absolute)
}

/// A path that names another machine: a UNC path on Windows, or the same
/// thing written with forward slashes. `\\?\UNC\` is the long form of it.
fn is_network(text: &str) -> bool {
    let lowered = text.to_lowercase();
    lowered.starts_with(r"\\")
        || lowered.starts_with("//")
        || lowered.starts_with(r"\\?\unc\")
}

/// Which way the frame is. The scene side defaults to landscape, so the flag
/// is only passed when he asks for the other one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Aspect {
    Landscape,
    Portrait,
}

impl Aspect {
    /// What the scene tool calls it.
    pub fn name(self) -> &'static str {
        match self {
            Aspect::Landscape => "landscape",
            Aspect::Portrait => "portrait",
        }
    }
}

/// Everything a scene render needs from the window.
#[derive(Clone, Debug)]
pub struct Request {
    /// The picture he picked, already accepted by [`accept`].
    pub image: PathBuf,
    /// Where the clip lands.
    pub output: PathBuf,
    /// `None` leaves the scene side's own default, which is landscape.
    pub aspect: Option<Aspect>,
    /// A small JSON file with his own words for the frame; see [`data_file`].
    pub data: Option<PathBuf>,
    /// The browser the renderer drives; see [`browser`].
    pub browser: PathBuf,
}

impl Request {
    /// A request with no aspect, no words and the browser found on this
    /// machine.
    pub fn new(image: &Path, output: &Path) -> Result<Self, String> {
        Ok(Self {
            image: accept(image)?,
            output: output.to_path_buf(),
            aspect: None,
            data: None,
            browser: browser()?,
        })
    }
}

/// Where the browsers a scene can drive live on Windows, in the order they are
/// tried: Edge first because Windows 10 and 11 always have it.
fn browser_candidates() -> Vec<PathBuf> {
    let roots = ["ProgramFiles(x86)", "ProgramFiles", "ProgramW6432", "LOCALAPPDATA"];
    let mut found = Vec::new();
    for root in roots {
        let Ok(base) = std::env::var(root) else {
            continue;
        };
        found.push(
            PathBuf::from(&base)
                .join("Microsoft")
                .join("Edge")
                .join("Application")
                .join("msedge.exe"),
        );
        found.push(
            PathBuf::from(&base)
                .join("Google")
                .join("Chrome")
                .join("Application")
                .join("chrome.exe"),
        );
    }
    found
}

/// The browser a scene renderer drives. `CHROME`, when it is set, wins - and
/// a `CHROME` that points at nothing is an error rather than a fallback,
/// because the one thing worse than no browser is a render that looks like it
/// ran.
pub fn browser() -> Result<PathBuf, String> {
    let named = std::env::var_os("CHROME").map(PathBuf::from);
    resolve_browser(named.as_deref(), &browser_candidates())
}

/// The rule [`browser`] applies, with the machine's own paths passed in so a
/// test can say what it means by them.
fn resolve_browser(named: Option<&Path>, candidates: &[PathBuf]) -> Result<PathBuf, String> {
    if let Some(named) = named {
        if named.as_os_str().is_empty() {
            return Err("CHROME is set but empty - point it at msedge.exe or chrome.exe, or unset it".to_owned());
        }
        if !named.is_file() {
            return Err(format!(
                "CHROME points at {}, and there is no program there - point it at msedge.exe or chrome.exe, or unset it",
                named.display()
            ));
        }
        return Ok(named.to_path_buf());
    }
    candidates
        .iter()
        .find(|candidate| candidate.is_file())
        .cloned()
        .ok_or_else(|| {
            "no browser for the scene renderer: Windows ships Edge, so this usually means it was removed - set CHROME to msedge.exe or chrome.exe".to_owned()
        })
}

/// Writes the words that go on the frame, as the small JSON the scene side
/// reads with `--data`. Written beside the output rather than anywhere of its
/// own, so it is cleaned up with the render.
pub fn data_file(
    beside: &Path,
    title: &str,
    subtitle: &str,
    callouts: &[String],
) -> Result<PathBuf, String> {
    let mut json = String::from("{\n");
    json.push_str(&format!("  \"title\": {},\n", quoted(title)));
    json.push_str(&format!("  \"subtitle\": {},\n", quoted(subtitle)));
    json.push_str("  \"callouts\": [");
    for (index, callout) in callouts.iter().enumerate() {
        if index > 0 {
            json.push_str(", ");
        }
        json.push_str(&quoted(callout));
    }
    json.push_str("]\n}\n");
    let path = beside.join("scene-data.json");
    std::fs::write(&path, json)
        .map_err(|error| format!("could not write the words for the frame: {error}"))?;
    Ok(path)
}

/// A JSON string. His words are Arabic, English or both, and JSON carries
/// UTF-8 as it is; what it cannot carry is an unescaped quote, a backslash or
/// a raw control character.
fn quoted(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    out.push('"');
    for character in text.chars() {
        match character {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            character if (character as u32) < 0x20 => {
                out.push_str(&format!("\\u{:04x}", character as u32));
            }
            character => out.push(character),
        }
    }
    out.push('"');
    out
}

/// The command that hands the picture to `script`, run by `python`. Split out
/// from [`render`] so a test can read the argument list without starting
/// anything.
pub fn command(python: &Path, script: &Path, request: &Request) -> Result<Command, String> {
    let image = accept(&request.image)?;
    let mut command = Command::new(python);
    command
        .arg("-I")
        .arg("-X")
        .arg("utf8")
        .arg(script)
        .arg("--image")
        .arg(&image)
        .arg("--output")
        .arg(&request.output);
    if let Some(aspect) = request.aspect {
        command.arg("--aspect").arg(aspect.name());
    }
    if let Some(data) = &request.data {
        if !data.is_file() {
            return Err(format!(
                "the words for the frame are not there: {}",
                data.display()
            ));
        }
        command.arg("--data").arg(data);
    }
    command.env("CHROME", &request.browser);
    Ok(command)
}

/// Runs the scene renderer. Its standard output is what it has to say; a
/// failure carries its standard error, which is where the scene side should
/// write what went wrong.
pub fn render(python: &Path, script: &Path, request: &Request) -> Result<String, String> {
    let started = command(python, script, request)?
        .output()
        .map_err(|error| format!("could not start the scene renderer: {error}"))?;
    if started.status.success() {
        return Ok(String::from_utf8_lossy(&started.stdout).trim().to_owned());
    }
    let said = String::from_utf8_lossy(&started.stderr).trim().to_owned();
    Err(if said.is_empty() {
        format!("the scene renderer failed ({})", started.status)
    } else {
        said
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let folder = std::env::temp_dir().join(format!(
            "concat-scene-image-{}-{name}",
            std::process::id()
        ));
        std::fs::create_dir_all(&folder).expect("a scratch folder");
        folder
    }

    /// A two-pixel PNG with an alpha channel: one opaque red, one fully
    /// transparent. Written with the encoder the app already carries, so the
    /// bytes in the test are a real PNG rather than a hand-rolled one.
    fn png_with_alpha(path: &Path) {
        let file = std::fs::File::create(path).expect("the picture is created");
        let mut encoder = png::Encoder::new(std::io::BufWriter::new(file), 2, 1);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header().expect("a PNG header");
        writer
            .write_image_data(&[255, 0, 0, 255, 0, 0, 0, 0])
            .expect("the pixels");
    }

    #[test]
    fn an_address_is_not_a_file() {
        let refused = accept(Path::new("https://example.com/photo.png")).unwrap_err();
        assert!(refused.contains("not an address"), "{refused}");
    }

    #[test]
    fn a_share_is_not_this_machine() {
        for share in [r"\\server\share\photo.png", "//server/share/photo.png"] {
            let refused = accept(Path::new(share)).unwrap_err();
            assert!(refused.contains("share"), "{share}: {refused}");
        }
    }

    #[test]
    fn a_picture_that_is_not_there_is_refused() {
        let missing = scratch("missing").join("gone.png");
        let refused = accept(&missing).unwrap_err();
        assert!(refused.contains("not there"), "{refused}");
    }

    #[test]
    fn a_folder_is_not_a_picture() {
        let folder = scratch("folder").join("holiday.png");
        std::fs::create_dir_all(&folder).expect("a folder with a picture's name");
        let refused = accept(&folder).unwrap_err();
        assert!(refused.contains("folder"), "{refused}");
    }

    #[test]
    fn something_that_is_not_a_picture_is_refused() {
        let film = scratch("film").join("take.mp4");
        std::fs::write(&film, b"not a picture").expect("a file");
        let refused = accept(&film).unwrap_err();
        assert!(refused.contains("mp4"), "{refused}");
    }

    /// The whole point of handing a path rather than pixels: what the renderer
    /// opens is the file he chose, byte for byte, alpha included.
    #[test]
    fn the_picture_is_passed_through_untouched() {
        let picture = scratch("alpha").join("cut-out.png");
        png_with_alpha(&picture);
        let before = std::fs::read(&picture).expect("the picture");
        let accepted = accept(&picture).expect("a PNG with alpha is a picture");
        let after = std::fs::read(&accepted).expect("the picture, after");
        assert_eq!(before, after, "the hand-off changed the file");
        // IHDR byte 9 is the colour type, and 6 is RGBA - the alpha a
        // cut-out product depends on.
        assert_eq!(after[25], 6, "the picture is not RGBA");
    }

    /// A request for `picture`, with the browser a test can name.
    fn request(picture: &Path, output: &Path) -> Request {
        Request {
            image: accept(picture).expect("a picture"),
            output: output.to_path_buf(),
            aspect: None,
            data: None,
            browser: PathBuf::from(r"C:\Program Files\Microsoft\Edge\Application\msedge.exe"),
        }
    }

    fn arguments(command: &Command) -> Vec<String> {
        command
            .get_args()
            .map(|argument| argument.to_string_lossy().into_owned())
            .collect()
    }

    #[test]
    fn the_renderer_is_given_the_path_verbatim() {
        let folder = scratch("arabic");
        let picture = folder.join("صورة المنتج.png");
        png_with_alpha(&picture);
        let output = folder.join("scene.mov");
        let command = command(
            Path::new(r"C:\studio\python\python.exe"),
            Path::new(r"C:\studio\resources\tools\scenes\render.py"),
            &request(&picture, &output),
        )
        .expect("a command");
        assert_eq!(
            arguments(&command),
            vec![
                "-I".to_owned(),
                "-X".to_owned(),
                "utf8".to_owned(),
                r"C:\studio\resources\tools\scenes\render.py".to_owned(),
                "--image".to_owned(),
                picture.to_string_lossy().into_owned(),
                "--output".to_owned(),
                output.to_string_lossy().into_owned(),
            ]
        );
        assert_eq!(
            command.get_program().to_string_lossy(),
            r"C:\studio\python\python.exe"
        );
    }

    /// The browser is named on the command, not left to the scene tool's
    /// search: the search finds nothing for Edge on Windows.
    #[test]
    fn the_browser_is_named_on_the_command() {
        let folder = scratch("browser");
        let picture = folder.join("cut-out.png");
        png_with_alpha(&picture);
        let command = command(
            Path::new("python"),
            Path::new("render.py"),
            &request(&picture, &folder.join("scene.mov")),
        )
        .expect("a command");
        let named = command
            .get_envs()
            .find(|(key, _)| *key == "CHROME")
            .map(|(_, value)| value.expect("a value").to_string_lossy().into_owned());
        assert_eq!(
            named.as_deref(),
            Some(r"C:\Program Files\Microsoft\Edge\Application\msedge.exe")
        );
    }

    /// Landscape is the scene side's own default, so asking for it adds
    /// nothing, and asking for portrait adds one flag.
    #[test]
    fn the_aspect_is_only_passed_when_it_is_not_the_default() {
        let folder = scratch("aspect");
        let picture = folder.join("cut-out.png");
        png_with_alpha(&picture);
        let mut asked = request(&picture, &folder.join("scene.mov"));
        let python = Path::new("python");
        let script = Path::new("render.py");
        assert!(!arguments(&command(python, script, &asked).expect("a command")).contains(&"--aspect".to_owned()));
        asked.aspect = Some(Aspect::Portrait);
        let with_flag = arguments(&command(python, script, &asked).expect("a command"));
        let position = with_flag.iter().position(|argument| argument == "--aspect").expect("--aspect");
        assert_eq!(with_flag[position + 1], "portrait");
    }

    /// His own words for the frame, as the scene side reads them.
    #[test]
    fn the_words_for_the_frame_are_written_as_json() {
        let folder = scratch("words");
        let path = data_file(
            &folder,
            "افتتاح أكبر استوديو مونتاج",
            "حلقة \"الجزء الثاني\"",
            &["أول نقطة".to_owned(), "second point".to_owned()],
        )
        .expect("a data file");
        let written = std::fs::read_to_string(&path).expect("the file");
        assert!(written.contains("افتتاح أكبر استوديو مونتاج"), "{written}");
        assert!(written.contains("\\\"الجزء الثاني\\\""), "{written}");
        assert!(written.contains("\"callouts\": [\"أول نقطة\", \"second point\"]"), "{written}");
    }

    #[test]
    fn a_data_file_that_is_not_there_is_refused() {
        let folder = scratch("nodata");
        let picture = folder.join("cut-out.png");
        png_with_alpha(&picture);
        let mut asked = request(&picture, &folder.join("scene.mov"));
        asked.data = Some(folder.join("not-written.json"));
        let refused = command(Path::new("python"), Path::new("render.py"), &asked).unwrap_err();
        assert!(refused.contains("not there"), "{refused}");
    }

    /// A `CHROME` that points at nothing is an error, not a fallback: a render
    /// that quietly does nothing looks like a render bug.
    #[test]
    fn a_chrome_that_points_at_nothing_is_an_error() {
        let folder = scratch("chrome");
        let refused = resolve_browser(Some(&folder.join("chrome.exe")), &[]).unwrap_err();
        assert!(refused.contains("no program there"), "{refused}");
        let empty = resolve_browser(Some(Path::new("")), &[]).unwrap_err();
        assert!(empty.contains("empty"), "{empty}");
    }

    #[test]
    fn the_first_browser_that_is_there_is_the_one_used() {
        let folder = scratch("candidates");
        let second = folder.join("chrome.exe");
        std::fs::write(&second, b"not really a browser").expect("a stand-in");
        let candidates = vec![folder.join("msedge.exe"), second.clone()];
        assert_eq!(resolve_browser(None, &candidates).expect("a browser"), second);
        let named = resolve_browser(Some(&second), &candidates).expect("the named one");
        assert_eq!(named, second);
        let none = resolve_browser(None, &candidates[..1]).unwrap_err();
        assert!(none.contains("no browser"), "{none}");
    }

    #[test]
    fn the_renderer_cannot_be_started_on_an_address() {
        let folder = scratch("address");
        let refused = command(
            Path::new("python"),
            Path::new("render.py"),
            &Request {
                image: PathBuf::from("http://example.com/a.png"),
                output: folder.join("out.mov"),
                aspect: None,
                data: None,
                browser: PathBuf::from("msedge.exe"),
            },
        )
        .unwrap_err();
        assert!(refused.contains("not an address"), "{refused}");
    }
}
