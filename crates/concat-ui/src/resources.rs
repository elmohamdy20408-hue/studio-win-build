//! Resource paths for a relocated native package. Never use the process cwd.
use std::path::{Path, PathBuf};

fn root_for(executable: Option<&Path>, development: &Path, allow_development: bool) -> PathBuf {
    if let Some(parent) = executable.and_then(Path::parent) {
        let packaged = parent.join("resources/studio");
        // A marker selects a debug package even if a resource is missing.
        // Release packages never fall back to the build machine's source tree.
        if !allow_development || packaged.join("RESOURCE-LAYOUT-V1").is_file() {
            return packaged;
        }
    }
    if allow_development {
        development.to_path_buf()
    } else {
        // current_exe() failing must not disclose or load the build tree either.
        panic!("Cannot locate the running executable for packaged resources")
    }
}

pub fn resource_path(relative: &str) -> PathBuf {
    let executable = std::env::current_exe().ok();
    let development = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    root_for(executable.as_deref(), &development, cfg!(debug_assertions)).join(relative)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn development_without_package() {
        assert_eq!(
            root_for(Some(Path::new("/qa/bin/app.exe")), Path::new("/qa/source"), true),
            PathBuf::from("/qa/source")
        );
    }

    #[test]
    fn release_never_uses_build_tree() {
        let exe = std::env::temp_dir().join("studio-missing-package-test/app.exe");
        assert_eq!(
            root_for(Some(&exe), Path::new("/buildtree"), false),
            exe.parent().unwrap().join("resources/studio")
        );
        assert!(std::panic::catch_unwind(|| root_for(None, Path::new("/buildtree"), false)).is_err());
    }

    #[test]
    fn relocated_package_marker_wins_even_if_resource_missing() {
        let temp = std::env::temp_dir().join(format!("studio-resource-test-{}", std::process::id()));
        let package = temp.join("resources/studio");
        std::fs::create_dir_all(&package).unwrap();
        std::fs::write(package.join("RESOURCE-LAYOUT-V1"), b"1").unwrap();
        assert_eq!(root_for(Some(&temp.join("app.exe")), Path::new("/missing/buildtree"), true), package);
        std::fs::remove_file(package.join("RESOURCE-LAYOUT-V1")).unwrap();
        std::fs::remove_dir(package).unwrap();
        std::fs::remove_dir(temp.join("resources")).unwrap();
        std::fs::remove_dir(temp).unwrap();
    }
}
