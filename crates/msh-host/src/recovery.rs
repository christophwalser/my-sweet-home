//! Copies of unsaved homes in the recovery folder: `<key>.sh3d` with `<key>.json`.

/// Removes the recovery copy of a home (saved or closed).
pub fn remove(key: &str) {
    if let Some(dir) = msh_catalog::folders::recovery_dir() {
        let _ = std::fs::remove_file(dir.join(format!("{key}.sh3d")));
        let _ = std::fs::remove_file(dir.join(format!("{key}.json")));
    }
}
