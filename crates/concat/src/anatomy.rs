//! Bundled static anatomy reference assets, with required sidecar provenance.
use std::path::PathBuf;

pub(crate) fn materialize(index: i32) -> Result<PathBuf, String> {
    let dir = std::env::var_os("XDG_DATA_HOME").map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|p| PathBuf::from(p).join(".local/share")))
        .ok_or_else(|| "No application-data directory available".to_string())?
        .join("elmohamdy-studio/anatomy-references");
    materialize_in(index, &dir)
}

fn materialize_in(index: i32, dir: &std::path::Path) -> Result<PathBuf, String> {
    let (name, image, credits): (&str, &[u8], &[u8]) = match index {
        0 => ("triceps", include_bytes!("../../../assets/anatomy/camera-overlays/triceps.png"), include_bytes!("../../../assets/anatomy/camera-overlays/CREDITS.txt")),
        1 => ("biceps", include_bytes!("../../../assets/anatomy/camera-overlays/biceps.png"), include_bytes!("../../../assets/anatomy/camera-overlays/CREDITS.txt")),
        2 => ("deltoid", include_bytes!("../../../assets/anatomy/camera-overlays/deltoid.png"), include_bytes!("../../../assets/anatomy/camera-overlays/CREDITS.txt")),
        3 => ("lats", include_bytes!("../../../assets/anatomy/camera-overlays/lats.png"), include_bytes!("../../../assets/anatomy/camera-overlays/CREDITS.txt")),
        4 => ("traps", include_bytes!("../../../assets/anatomy/camera-overlays/traps.png"), include_bytes!("../../../assets/anatomy/camera-overlays/CREDITS.txt")),
        5 => ("serratus", include_bytes!("../../../assets/anatomy/camera-overlays/serratus.png"), include_bytes!("../../../assets/anatomy/camera-overlays/CREDITS.txt")),
        6 => ("calf", include_bytes!("../../../assets/anatomy/camera-overlays/calf.png"), include_bytes!("../../../assets/anatomy/camera-overlays/CREDITS.txt")),
        7 => ("glute-med", include_bytes!("../../../assets/anatomy/camera-overlays/glute-med.png"), include_bytes!("../../../assets/anatomy/camera-overlays/CREDITS.txt")),
        8 => ("glute-min", include_bytes!("../../../assets/anatomy/camera-overlays/glute-min.png"), include_bytes!("../../../assets/anatomy/camera-overlays/CREDITS.txt")),
        9 => ("pec-min", include_bytes!("../../../assets/anatomy/camera-overlays/pec-min.png"), include_bytes!("../../../assets/anatomy/camera-overlays/CREDITS.txt")),
        10 => ("pec-major", include_bytes!("../../../assets/anatomy/camera-overlays/pec-major.png"), include_bytes!("../../../assets/anatomy/camera-overlays/CREDITS.txt")),
        11 => ("quads", include_bytes!("../../../assets/anatomy/camera-overlays/quads.png"), include_bytes!("../../../assets/anatomy/camera-overlays/CREDITS.txt")),
        12 => ("hams", include_bytes!("../../../assets/anatomy/camera-overlays/hams.png"), include_bytes!("../../../assets/anatomy/camera-overlays/CREDITS.txt")),
        13 => ("glute-max", include_bytes!("../../../assets/anatomy/camera-overlays/glute-max.png"), include_bytes!("../../../assets/anatomy/camera-overlays/CREDITS.txt")),
        14 => ("forearm", include_bytes!("../../../assets/anatomy/camera-overlays/forearm.png"), include_bytes!("../../../assets/anatomy/camera-overlays/CREDITS.txt")),
        15 => ("rectus", include_bytes!("../../../assets/anatomy/rectus-camera-overlay.png"), include_bytes!("../../../assets/anatomy/rectus-source/CREDITS.txt")),
        _ => return Err("Unknown anatomy reference".into()),
    };
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    // A version gets its own folder; existing projects never silently change
    // when a later build embeds a different image or attribution sidecar.
    let mut fingerprint = 0xcbf29ce484222325u64;
    for byte in image.iter().chain(credits.iter()) {
        fingerprint = (fingerprint ^ u64::from(*byte)).wrapping_mul(0x100000001b3);
    }
    let dir = dir.join(format!("{name}-{fingerprint:016x}"));
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let image_path = dir.join(format!("{name}.png"));
    write_once(&image_path, image)?;
    write_once(&dir.join(format!("{name}-CREDITS.txt")), credits)?;
    Ok(image_path)
}

fn write_once(path: &std::path::Path, bytes: &[u8]) -> Result<(), String> {
    use std::io::Write;
    match std::fs::OpenOptions::new().write(true).create_new(true).open(path) {
        Ok(mut file) => {
            if let Err(error) = file.write_all(bytes).and_then(|_| file.sync_all()) {
                let _ = std::fs::remove_file(path);
                return Err(error.to_string());
            }
            Ok(())
        }
        Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {
            let meta = std::fs::symlink_metadata(path).map_err(|e| e.to_string())?;
            if !meta.file_type().is_file() { return Err("Reference path is not a regular file".into()); }
            if std::fs::read(path).map_err(|e| e.to_string())? != bytes {
                return Err("Existing reference differs; it was not overwritten".into());
            }
            Ok(())
        }
        Err(error) => Err(error.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn existing_file_is_never_overwritten() {
        let path = std::env::temp_dir().join(format!("studio-anatomy-write-test-{}", std::process::id()));
        let _ = std::fs::remove_file(&path);
        write_once(&path, b"original").unwrap();
        write_once(&path, b"original").unwrap();
        assert!(write_once(&path, b"replacement").is_err());
        assert_eq!(std::fs::read(&path).unwrap(), b"original");
        std::fs::remove_file(path).unwrap();
    }
    #[test]
    fn all_bundled_references_materialize_with_credits() {
        let dir = std::env::temp_dir().join(format!("studio-anatomy-all-test-{}", std::process::id()));
        for index in 0..16 {
            let path = materialize_in(index, &dir).expect("bundled reference");
            let bytes = std::fs::read(&path).unwrap();
            assert_eq!(&bytes[..8], b"\x89PNG\r\n\x1a\n");
            let stem = path.file_stem().unwrap().to_str().unwrap();
            let credits = std::fs::read_to_string(path.with_file_name(format!("{stem}-CREDITS.txt"))).unwrap();
            assert!(credits.contains("creativecommons.org"));
        }
        assert!(materialize_in(-1, &dir).is_err());
        assert!(materialize_in(16, &dir).is_err());
        std::fs::remove_dir_all(dir).unwrap();
    }
}
