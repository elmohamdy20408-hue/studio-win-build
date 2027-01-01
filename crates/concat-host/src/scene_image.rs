// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Jareer Abdullah and Concat contributors

//! Handing a picture he picked, and his own words, to a scene renderer.
//!
//! The scenes are drawn outside the window: a local program drives a browser,
//! draws the frames and writes a clip. Some of them want a picture he chooses
//! out of his own library, some want his own words on the frame, and some
//! want nothing at all. This module is the window's half of that - the
//! registry of what each scene needs, the words written as the JSON the scene
//! side reads, and the command that starts it.
//!
//! Three rules hold throughout.
//!
//! - The path the picker returns is the path the renderer is given. Not a
//!   copy, not a resized one, not a re-encoded one: a cut-out product depends
//!   on its alpha channel, and anything that decodes and re-encodes the
//!   picture is a place for that alpha to be lost. Nothing here opens the
//!   picture for writing.
//! - Nothing in the path can reach the network. A share, a UNC path or an
//!   address is refused with a sentence that says why, rather than quietly
//!   read: the promise that his media does not leave the machine is only
//!   worth what the code that could break it does.
//! - The renderer is a local program, started the way every other tool in the
//!   window is started, with the interpreter in isolated mode, and the
//!   browser it drives is named rather than searched for: Windows 10 and 11
//!   ship Edge and the scene tool's own search does not find it, and a scene
//!   that quietly renders nothing looks like a render bug.
//!
//! What is offered comes from the scene side's own registry, not from a list
//! kept here: the four scenes that were abandoned are still code on that
//! side, and they must never appear in the window.

use std::path::{Path, PathBuf};
use std::process::Command;

/// The picture kinds a scene can be handed. PNG first because it is the one
/// that carries alpha, and a cut-out handed over without its alpha is a white
/// box on a client's video.
pub const KINDS: &[&str] = &["png", "webp", "jpg", "jpeg"];

/// The scene the scene side renders when none is named. Passing `--scene` is
/// what the registry's command line does, so this is only the fallback for a
/// request built without one.
pub const DEFAULT_SCENE: &str = "productSpin";

/// What a scene needs before it can be drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Need {
    /// Nothing beyond the output path.
    Nothing,
    /// His own words, which always exist: an empty shape still renders.
    Data,
    /// A picture he picks.
    Image,
}

impl Need {
    fn from_registry(text: &str) -> Option<Self> {
        match text {
            "none" => Some(Need::Nothing),
            "data" => Some(Need::Data),
            "image" => Some(Need::Image),
            _ => None,
        }
    }
}

/// One scene, as the scene side describes it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Scene {
    /// The id `--scene` takes.
    pub id: String,
    /// What it needs before it can be drawn.
    pub needs: Need,
    /// The `--data` keys it reads, in the registry's own spelling.
    pub keys: Vec<String>,
    /// What it does when one of them is absent, in the scene side's words.
    pub on_missing_key: String,
    /// The same need said in Arabic, when the registry carries it. Empty when
    /// it does not, and then the window writes its own English sentence: the
    /// panel shows the registry's words rather than translating them, so the
    /// sentence lives in one place and cannot drift.
    pub needs_ar: String,
    /// What the scene is called in Arabic, when the registry names it. The
    /// list shows this beside the id, so a person reads a name in their own
    /// language while the id stays on screen for our notes and the command
    /// line. Empty when the registry carries none, and then the id stands
    /// alone exactly as it did before.
    pub name_ar: String,
    /// Whether this scene is made to sit over footage and so must carry alpha.
    /// The registry states it per scene and this window does not guess: a
    /// title card asked for as alpha loses its ground and becomes white type
    /// on nothing, and an overlay that comes out opaque covers the shot it was
    /// made for. Absent in the registry means false, because the failure we
    /// can see and fix is the safe side to be wrong on.
    pub overlay: bool,
}

impl Scene {
    /// The container to ask the renderer for: ProRes 4444 with alpha for a
    /// scene that sits over footage, H.264 with its own ground for one that is
    /// its own frame. The renderer picks alpha from the extension, so this is
    /// the only place the choice is made.
    pub fn extension(&self) -> &'static str {
        if self.overlay { "mov" } else { "mp4" }
    }
}

/// The scenes the window offers, read from the scene side's registry.
///
/// A registry that cannot be read is an error rather than an empty list: a
/// menu with nothing in it looks like the feature was never built, and the
/// four abandoned scenes are only kept out because this list is the
/// registry's and not a list of our own.
pub fn scenes(registry: &str) -> Result<Vec<Scene>, String> {
    let value: serde_json::Value = serde_json::from_str(registry)
        .map_err(|error| format!("the scene registry is not JSON: {error}"))?;
    let listed = value
        .get("scenes")
        .and_then(|scenes| scenes.as_array())
        .ok_or_else(|| "the scene registry has no scenes list".to_owned())?;
    let mut scenes = Vec::with_capacity(listed.len());
    for entry in listed {
        let id = entry
            .get("id")
            .and_then(|id| id.as_str())
            .ok_or_else(|| "a scene in the registry has no id".to_owned())?;
        let needs = entry
            .get("needs")
            .and_then(|needs| needs.as_str())
            .and_then(Need::from_registry)
            .ok_or_else(|| format!("scene {id} says it needs something this window does not know"))?;
        let keys = entry
            .get("data_keys")
            .and_then(|keys| keys.as_array())
            .map(|keys| {
                keys.iter()
                    .filter_map(|key| key.as_str().map(str::to_owned))
                    .collect()
            })
            .unwrap_or_default();
        let on_missing_key = entry
            .get("on_missing_key")
            .and_then(|said| said.as_str())
            .unwrap_or_default()
            .to_owned();
        let needs_ar = entry
            .get("needs_ar")
            .and_then(|said| said.as_str())
            .unwrap_or_default()
            .to_owned();
        let name_ar = entry
            .get("name_ar")
            .and_then(|said| said.as_str())
            .unwrap_or_default()
            .to_owned();
        let overlay = entry
            .get("overlay")
            .and_then(|said| said.as_bool())
            .unwrap_or(false);
        scenes.push(Scene {
            id: id.to_owned(),
            needs,
            keys,
            on_missing_key,
            needs_ar,
            name_ar,
            overlay,
        });
    }
    if scenes.is_empty() {
        return Err("the scene registry lists no scenes".to_owned());
    }
    Ok(scenes)
}

/// Which way the frame is. The scene side names them by shape, and landscape
/// is its default, so the flag is only passed when he asks for the other one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Aspect {
    Wide,
    Tall,
}

impl Aspect {
    /// What the scene tool calls it.
    pub fn name(self) -> &'static str {
        match self {
            Aspect::Wide => "16x9",
            Aspect::Tall => "9x16",
        }
    }
}

/// One line of a scene's content: a label, a number, a moment, a right answer,
/// a colour. Every scene reads the fields it wants and ignores the rest, which
/// is why they are all optional here.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Item {
    pub label: Option<String>,
    pub value: Option<String>,
    pub value2: Option<String>,
    pub time: Option<String>,
    pub correct: Option<bool>,
    pub colour: Option<String>,
}

/// Everything a scene render needs from the window.
#[derive(Clone, Debug)]
pub struct Request {
    /// The scene's id, from [`scenes`].
    pub scene: String,
    /// The picture he picked, for the scenes that need one.
    pub image: Option<PathBuf>,
    /// Where the clip lands. An output ending in `.mov` is ProRes 4444 with
    /// alpha and one ending in `.mp4` is H.264 with its own ground; which one
    /// a scene gets comes from its registry entry through [`Scene::extension`].
    pub output: PathBuf,
    /// `None` leaves the scene side's own default, which is 16x9.
    pub aspect: Option<Aspect>,
    /// The words for the frame; see [`data_file`].
    pub data: PathBuf,
    /// The browser the renderer drives; see [`browser`].
    pub browser: PathBuf,
}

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
    lowered.starts_with(r"\\") || lowered.starts_with("//") || lowered.starts_with(r"\\?\unc\")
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
            return Err(
                "CHROME is set but empty - point it at msedge.exe or chrome.exe, or unset it"
                    .to_owned(),
            );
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

/// Writes the words that go on the frame, as the JSON the scene side reads
/// with `--data`: a title, a subtitle, and the items each scene reads the keys
/// it wants from. Written beside the output so it is cleaned up with the
/// render.
pub fn data_file(
    beside: &Path,
    title: &str,
    subtitle: &str,
    items: &[Item],
) -> Result<PathBuf, String> {
    let items: Vec<serde_json::Value> = items
        .iter()
        .map(|item| {
            let mut written = serde_json::Map::new();
            if let Some(label) = &item.label {
                written.insert("label".to_owned(), serde_json::Value::String(label.clone()));
            }
            if let Some(value) = &item.value {
                written.insert("value".to_owned(), serde_json::Value::String(value.clone()));
            }
            if let Some(value2) = &item.value2 {
                written.insert("value2".to_owned(), serde_json::Value::String(value2.clone()));
            }
            if let Some(time) = &item.time {
                written.insert("time".to_owned(), serde_json::Value::String(time.clone()));
            }
            if let Some(correct) = item.correct {
                written.insert("correct".to_owned(), serde_json::Value::Bool(correct));
            }
            if let Some(colour) = &item.colour {
                written.insert("colour".to_owned(), serde_json::Value::String(colour.clone()));
            }
            serde_json::Value::Object(written)
        })
        .collect();
    let shape = serde_json::json!({
        "title": title,
        "subtitle": subtitle,
        "items": items,
    });
    let path = beside.join("scene-data.json");
    let text = serde_json::to_string_pretty(&shape)
        .map_err(|error| format!("could not write the words for the frame: {error}"))?;
    std::fs::write(&path, text)
        .map_err(|error| format!("could not write the words for the frame: {error}"))?;
    // What the scene is handed, in the log: a render that falls back to its
    // own words is indistinguishable from one that never got any, unless the
    // document that was written is on the record.
    match std::fs::read_to_string(&path) {
        Ok(text) => log::info!("scene data written to {}: {}", path.display(), text.trim()),
        Err(error) => log::warn!("scene data at {} could not be read back: {error}", path.display()),
    }
    Ok(path)
}

/// The items typed into the panel, one per line: the label, then the value
/// after a bar, then whichever of the remaining fields the scene reads, in
/// the registry's order. A line with nothing on it is not an item, and a
/// field past the end of a line is simply absent.
pub fn items_from_lines(text: &str) -> Vec<Item> {
    text.lines()
        .filter(|line| !line.trim().is_empty())
        .map(|line| {
            let fields: Vec<&str> = line.split('|').map(str::trim).collect();
            let field = |index: usize| {
                fields
                    .get(index)
                    .map(|value| value.trim())
                    .filter(|value| !value.is_empty())
                    .map(str::to_owned)
            };
            Item {
                label: field(0),
                value: field(1),
                value2: field(2),
                time: field(3),
                correct: field(4).map(|said| {
                    matches!(said.to_lowercase().as_str(), "true" | "yes" | "1" | "صح" | "نعم")
                }),
                colour: field(5),
            }
        })
        .collect()
}

/// The command that renders `scene` with `request`, run by `python`. Split out
/// from [`render`] so a test can read the argument list without starting
/// anything.
pub fn command(python: &Path, script: &Path, request: &Request) -> Result<Command, String> {
    let scene = if request.scene.trim().is_empty() {
        DEFAULT_SCENE
    } else {
        request.scene.trim()
    };
    let mut command = Command::new(python);
    command
        .arg("-I")
        .arg("-X")
        .arg("utf8")
        .arg(script)
        .arg("--scene")
        .arg(scene)
        .arg("--output")
        .arg(&request.output);
    if let Some(image) = &request.image {
        command.arg("--image").arg(accept(image)?);
    }
    if !request.data.is_file() {
        return Err(format!(
            "the words for the frame are not there: {}",
            request.data.display()
        ));
    }
    command.arg("--data").arg(&request.data);
    // The encoder ships beside the application, and the renderer resolves it
    // rather than assuming it is on PATH - but the application is the one that
    // knows where its own copy sits, so it says: an optional --ffmpeg, used
    // when given, with the renderer's own search as the fallback.
    if let Ok(exe) = std::env::current_exe() {
        if let Some(folder) = exe.parent() {
            let beside = folder.join(if cfg!(windows) { "ffmpeg.exe" } else { "ffmpeg" });
            if beside.is_file() {
                command.arg("--ffmpeg").arg(&beside);
            }
        }
    }
    if let Some(aspect) = request.aspect {
        command.arg("--aspect").arg(aspect.name());
    }
    command.env("CHROME", &request.browser);
    // The renderer encodes with `ffmpeg` and measures with `ffprobe`, named
    // plainly, and both ship beside the application - not on the system's
    // PATH, which is what a freshly installed copy has. Without this the
    // child starts, draws every frame, and dies at the encode with
    // FileNotFoundError: [WinError 2] - a failure that reads like a missing
    // encoder rather than a missing PATH entry. The application's own folder
    // goes first, so the ffmpeg it shipped with is the one it uses.
    if let Ok(exe) = std::env::current_exe() {
        if let Some(folder) = exe.parent() {
            let current = std::env::var_os("PATH").unwrap_or_default();
            let joined = std::env::join_paths(
                std::iter::once(folder.to_path_buf()).chain(std::env::split_paths(&current)),
            );
            if let Ok(path) = joined {
                command.env("PATH", path);
            }
        }
    }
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

    fn arguments(command: &Command) -> Vec<String> {
        command
            .get_args()
            .map(|argument| argument.to_string_lossy().into_owned())
            .collect()
    }

    /// A request for `scene` with the words already written beside `output`.
    fn request(folder: &Path, scene: &str, picture: Option<&Path>) -> Request {
        let data = data_file(folder, "عنوان", "سطر", &[Item { label: Some("أول".to_owned()), ..Item::default() }])
            .expect("the words");
        Request {
            scene: scene.to_owned(),
            image: picture.map(Path::to_path_buf),
            output: folder.join("scene.mov"),
            aspect: None,
            data,
            browser: PathBuf::from(r"C:\Program Files\Microsoft\Edge\Application\msedge.exe"),
        }
    }

    const REGISTRY: &str = r#"{
      "schema": 1,
      "scene_count": 3,
      "scenes": [
        {"id": "kinetic", "name_ar": "التايبوجرافي الحركي", "needs": "none", "data_keys": ["title"], "on_missing_key": "falls back"},
        {"id": "lineStory", "needs": "data", "data_keys": ["title", "items[].label"], "on_missing_key": "draws nothing"},
        {"id": "productSpin", "needs": "image", "data_keys": ["title"], "on_missing_key": "uses a cube"}
      ]
    }"#;

    #[test]
    fn the_registry_says_what_each_scene_needs() {
        let scenes = scenes(REGISTRY).expect("a registry");
        assert_eq!(scenes.len(), 3);
        assert_eq!(scenes[0].id, "kinetic");
        assert_eq!(scenes[0].needs, Need::Nothing);
        assert_eq!(scenes[1].needs, Need::Data);
        assert_eq!(scenes[1].keys, vec!["title".to_owned(), "items[].label".to_owned()]);
        assert_eq!(scenes[2].needs, Need::Image);
        assert_eq!(scenes[2].on_missing_key, "uses a cube");
        // The Arabic name comes from the registry or it is absent; a registry
        // without one must not make the list show an empty row.
        assert_eq!(scenes[0].name_ar, "التايبوجرافي الحركي");
        assert_eq!(scenes[1].name_ar, "");
    }

    #[test]
    fn a_registry_that_is_not_a_registry_is_an_error() {
        assert!(scenes("not json").unwrap_err().contains("not JSON"));
        assert!(scenes("{}").unwrap_err().contains("no scenes list"));
        assert!(scenes(r#"{"scenes": []}"#).unwrap_err().contains("no scenes"));
        assert!(scenes(r#"{"scenes": [{"id": "x", "needs": "video"}]}"#)
            .unwrap_err()
            .contains("does not know"));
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

    #[test]
    fn the_renderer_is_given_the_scene_and_the_path_verbatim() {
        let folder = scratch("arabic");
        let picture = folder.join("صورة المنتج.png");
        png_with_alpha(&picture);
        let asked = request(&folder, "productSpin", Some(&picture));
        let command = command(
            Path::new(r"C:\studio\python\python.exe"),
            Path::new(r"C:\studio\resources\tools\scenes\render.py"),
            &asked,
        )
        .expect("a command");
        let given = arguments(&command);
        assert_eq!(
            given,
            vec![
                "-I".to_owned(),
                "-X".to_owned(),
                "utf8".to_owned(),
                r"C:\studio\resources\tools\scenes\render.py".to_owned(),
                "--scene".to_owned(),
                "productSpin".to_owned(),
                "--output".to_owned(),
                asked.output.to_string_lossy().into_owned(),
                "--image".to_owned(),
                picture.to_string_lossy().into_owned(),
                "--data".to_owned(),
                asked.data.to_string_lossy().into_owned(),
            ]
        );
    }

    /// The registry's own default, so a request built without a scene still
    /// renders the one the scene side defaults to.
    #[test]
    fn a_request_with_no_scene_names_the_default() {
        let folder = scratch("default");
        let mut asked = request(&folder, "", None);
        asked.scene.clear();
        let command = command(Path::new("python"), Path::new("render.py"), &asked).expect("a command");
        let given = arguments(&command);
        let position = given.iter().position(|argument| argument == "--scene").expect("--scene");
        assert_eq!(given[position + 1], DEFAULT_SCENE);
    }

    /// A scene that needs nothing is not handed a picture it did not ask for.
    #[test]
    fn a_scene_that_needs_no_picture_gets_no_image_flag() {
        let folder = scratch("noimage");
        let asked = request(&folder, "kinetic", None);
        let command = command(Path::new("python"), Path::new("render.py"), &asked).expect("a command");
        assert!(!arguments(&command).contains(&"--image".to_owned()));
    }

    /// The browser is named on the command, not left to the scene tool's
    /// search: the search finds nothing for Edge on Windows.
    #[test]
    fn the_browser_is_named_on_the_command() {
        let folder = scratch("browser");
        let asked = request(&folder, "kinetic", None);
        let command = command(Path::new("python"), Path::new("render.py"), &asked).expect("a command");
        let named = command
            .get_envs()
            .find(|(key, _)| *key == "CHROME")
            .map(|(_, value)| value.expect("a value").to_string_lossy().into_owned());
        assert_eq!(
            named.as_deref(),
            Some(r"C:\Program Files\Microsoft\Edge\Application\msedge.exe")
        );
    }

    /// 16x9 is the scene side's own default, so asking for it adds nothing,
    /// and 9x16 adds one flag in the registry's own spelling.
    #[test]
    fn the_aspect_is_only_passed_when_it_is_not_the_default() {
        let folder = scratch("aspect");
        let mut asked = request(&folder, "kinetic", None);
        let python = Path::new("python");
        let script = Path::new("render.py");
        assert!(!arguments(&command(python, script, &asked).expect("a command"))
            .contains(&"--aspect".to_owned()));
        asked.aspect = Some(Aspect::Tall);
        let with_flag = arguments(&command(python, script, &asked).expect("a command"));
        let position = with_flag
            .iter()
            .position(|argument| argument == "--aspect")
            .expect("--aspect");
        assert_eq!(with_flag[position + 1], "9x16");
        assert_eq!(Aspect::Wide.name(), "16x9");
    }

    /// The words for the frame, in the shape every scene reads: a title, a
    /// subtitle, and items that carry whichever of the six fields a scene
    /// wants and nothing else.
    #[test]
    fn the_words_for_the_frame_are_written_in_the_registrys_shape() {
        let folder = scratch("words");
        let path = data_file(
            &folder,
            "افتتاح أكبر استوديو مونتاج",
            "حلقة \"الجزء الثاني\"",
            &[
                Item {
                    label: Some("أول نقطة".to_owned()),
                    value: Some("42".to_owned()),
                    correct: Some(true),
                    ..Item::default()
                },
                Item {
                    label: Some("second point".to_owned()),
                    colour: Some("#ff0000".to_owned()),
                    ..Item::default()
                },
            ],
        )
        .expect("a data file");
        let written: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&path).expect("the file"))
                .expect("valid JSON");
        assert_eq!(written["title"], "افتتاح أكبر استوديو مونتاج");
        assert_eq!(written["subtitle"], "حلقة \"الجزء الثاني\"");
        let items = written["items"].as_array().expect("items");
        assert_eq!(items.len(), 2);
        assert_eq!(items[0]["label"], "أول نقطة");
        assert_eq!(items[0]["value"], "42");
        assert_eq!(items[0]["correct"], true);
        assert!(items[0].get("colour").is_none(), "an absent field is absent, not null");
        assert_eq!(items[1]["colour"], "#ff0000");
    }

    /// What he types in the panel becomes items, and a field he leaves out is
    /// absent rather than empty: a scene that draws a value does not draw an
    /// empty box.
    #[test]
    fn the_typed_lines_become_items() {
        let items = items_from_lines(
            "الاسم | 42\nsecond point | 7 | 8 | 00:12 | yes | #ff0000\n\n   \nبلا قيمة",
        );
        assert_eq!(items.len(), 3);
        assert_eq!(items[0].label.as_deref(), Some("الاسم"));
        assert_eq!(items[0].value.as_deref(), Some("42"));
        assert_eq!(items[0].time, None);
        assert_eq!(items[1].value2.as_deref(), Some("8"));
        assert_eq!(items[1].time.as_deref(), Some("00:12"));
        assert_eq!(items[1].correct, Some(true));
        assert_eq!(items[1].colour.as_deref(), Some("#ff0000"));
        assert_eq!(items[2].label.as_deref(), Some("بلا قيمة"));
        assert_eq!(items[2].value, None);
    }

    #[test]
    fn a_data_file_that_is_not_there_is_refused() {
        let folder = scratch("nodata");
        let mut asked = request(&folder, "kinetic", None);
        asked.data = folder.join("not-written.json");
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
        assert_eq!(
            resolve_browser(Some(&second), &candidates).expect("the named one"),
            second
        );
        let none = resolve_browser(None, &candidates[..1]).unwrap_err();
        assert!(none.contains("no browser"), "{none}");
    }

    #[test]
    fn the_renderer_cannot_be_started_on_an_address() {
        let folder = scratch("address");
        let mut asked = request(&folder, "productSpin", None);
        asked.image = Some(PathBuf::from("http://example.com/a.png"));
        let refused = command(Path::new("python"), Path::new("render.py"), &asked).unwrap_err();
        assert!(refused.contains("not an address"), "{refused}");
    }
}
