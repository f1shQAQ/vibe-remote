use std::path::PathBuf;

/// A folder in the home directory rather than AppData: packaged (MSIX) apps such as Claude desktop see a
/// private copy of AppData, and the hook they start has to read the same files as the app.
pub fn data_dir() -> PathBuf {
    match std::env::var_os("VIBE_REMOTE_HOME") {
        Some(dir) if !dir.is_empty() => PathBuf::from(dir),
        _ => home_dir().join(".vibe-remote"),
    }
}

pub fn home_dir() -> PathBuf {
    std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).map(PathBuf::from).unwrap_or_default()
}

pub fn config_file() -> PathBuf {
    data_dir().join("config.json")
}

/// Port and token of the running app; exists only while the app runs.
pub fn bridge_file() -> PathBuf {
    data_dir().join("bridge.json")
}

/// Exists once the user has been told that the app stays in the tray.
pub fn tray_hint_file() -> PathBuf {
    data_dir().join("tray-hint-shown")
}

/// Writes through a temporary file, so a crash never leaves half a file behind.
pub fn write_atomic(path: &std::path::Path, text: &str) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(".vibe-remote.tmp");
    let tmp = path.with_file_name(name);
    std::fs::write(&tmp, text)?;
    std::fs::rename(&tmp, path)
}
