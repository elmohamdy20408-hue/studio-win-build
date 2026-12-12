//! The Python that ships beside the app, never the one on PATH.
pub fn executable() -> std::path::PathBuf {
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            for name in ["python/python.exe", "python/python3.exe"] {
                let candidate = dir.join(name);
                if candidate.is_file() {
                    return candidate;
                }
            }
        }
    }
    // Development builds fall back to the system interpreter.
    std::path::PathBuf::from("python3")
}
