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
//!   window is started, with the interpreter in isolated mode.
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

/// The command that hands `image` to `script`, run by `python`. Split out from
/// [`render`] so a test can read the argument list without starting anything.
pub fn command(
    python: &Path,
    script: &Path,
    image: &Path,
    output: &Path,
) -> Result<Command, String> {
    let image = accept(image)?;
    let mut command = Command::new(python);
    command
        .arg("-I")
        .arg("-X")
        .arg("utf8")
        .arg(script)
        .arg("--image")
        .arg(&image)
        .arg("--output")
        .arg(output);
    Ok(command)
}

/// Runs the scene renderer on `image`. Its standard output is what it has to
/// say; a failure carries its standard error, which is where the scene side
/// should write what went wrong.
pub fn render(
    python: &Path,
    script: &Path,
    image: &Path,
    output: &Path,
) -> Result<String, String> {
    let started = command(python, script, image, output)?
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

    #[test]
    fn the_renderer_is_given_the_path_verbatim() {
        let folder = scratch("arabic");
        let picture = folder.join("صورة المنتج.png");
        png_with_alpha(&picture);
        let output = folder.join("scene.mov");
        let command = command(
            Path::new(r"C:\studio\python\python.exe"),
            Path::new(r"C:\studio\resources\tools\scenes\render.py"),
            &picture,
            &output,
        )
        .expect("a command");
        let arguments: Vec<String> = command
            .get_args()
            .map(|argument| argument.to_string_lossy().into_owned())
            .collect();
        assert_eq!(
            arguments,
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

    #[test]
    fn the_renderer_cannot_be_started_on_an_address() {
        let refused = command(
            Path::new("python"),
            Path::new("render.py"),
            Path::new("http://example.com/a.png"),
            Path::new("out.mov"),
        )
        .unwrap_err();
        assert!(refused.contains("not an address"), "{refused}");
    }
}
