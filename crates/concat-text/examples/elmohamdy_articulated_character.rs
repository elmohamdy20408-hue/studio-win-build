//! Run with: cargo run -p concat-text --example elmohamdy_articulated_character -- OUT_DIR
//! Produces original RGBA skeleton PNGs only, never reads or copies footage.
#[path = "../src/elmohamdy_articulated_character.rs"]
mod rig;
use std::{fs, path::PathBuf};
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let out = PathBuf::from(
        std::env::args()
            .nth(1)
            .unwrap_or_else(|| "rig-preview".into()),
    );
    fs::create_dir_all(&out)?;
    for (name, motion) in [
        ("hinge", rig::Motion::Hinge),
        ("squat", rig::Motion::Squat),
        ("curl", rig::Motion::Curl),
        ("hold", rig::Motion::Hold),
    ] {
        let dir = out.join(name);
        fs::create_dir_all(&dir)?;
        for n in 0..96 {
            let pose = rig::sample(n as f64 / 24., motion).map_err(|e| format!("{e:?}"))?;
            let pix = rig::render(&pose, (540, 600)).map_err(|e| format!("{e:?}"))?;
            pix.save_png(dir.join(format!("{n:04}.png")))?;
        }
    }
    Ok(())
}
