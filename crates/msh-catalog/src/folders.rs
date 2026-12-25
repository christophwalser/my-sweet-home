//! Folders of the operating system the user's data lies in. Nothing else in the workspace
//! knows them.
//!
//! | | Windows | Linux | with `MSH_DATA_DIR` |
//! |---|---|---|---|
//! | Settings, recovery copies | `%APPDATA%\ch.mysweethome.app` | `~/.local/share/ch.mysweethome.app` (`$XDG_DATA_HOME`) | `settings`, `recovery` |
//! | Libraries, shared with Sweet Home 3D | `%APPDATA%\eTeks\Sweet Home 3D` | `~/.eteks/sweethome3d` | `libraries` |
//! | Temporary files | that of the system | that of the system | `tmp` |
//!
//! `MSH_DATA_DIR` puts these below one folder, for a server and for tests. The browser storage
//! and the window positions of the desktop app stay in the profile of the user.
//! `MSH_CATALOG_SETTINGS` names the file with the catalog settings alone.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// Folder name of My Sweet Home, the identifier of the desktop app.
const APP: &str = "ch.mysweethome.app";

/// Folder given by the program instead of `MSH_DATA_DIR`.
static DATA_DIR: OnceLock<PathBuf> = OnceLock::new();

/// Puts all folders below one, like `MSH_DATA_DIR`. For the start of a program: the first call
/// counts.
pub fn set_data_dir(dir: PathBuf) {
    let _ = DATA_DIR.set(dir);
}

/// Settings and recovery copies of My Sweet Home.
pub fn data_dir() -> Option<PathBuf> {
    current().data
}

/// Folder with the user's `furniture` and `textures` libraries.
pub fn libraries_dir() -> Option<PathBuf> {
    current().libraries
}

/// File with the hidden libraries and the categories the user chose.
pub fn catalog_settings_file() -> Option<PathBuf> {
    current().catalog_settings
}

/// Folder of the copies of unsaved homes.
pub fn recovery_dir() -> Option<PathBuf> {
    current().recovery
}

/// Whether all data lies in one folder of its own, as on a server.
pub fn is_server() -> bool {
    current().temp.is_some()
}

/// Folder for temporary files: that of the system, or `tmp` below the data folder if there is
/// one. On a server the folder of the system is often kept in memory.
pub fn temp_dir() -> PathBuf {
    current().temp.unwrap_or_else(std::env::temp_dir)
}

/// The path as a key for comparisons: Windows does not tell upper from lower case.
pub fn path_key(path: &Path) -> String {
    let text = path.to_string_lossy();
    if cfg!(windows) {
        text.to_lowercase()
    } else {
        text.into_owned()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Os {
    Windows,
    Unix,
}

#[derive(Debug, Default, PartialEq, Eq)]
struct Folders {
    data: Option<PathBuf>,
    libraries: Option<PathBuf>,
    catalog_settings: Option<PathBuf>,
    recovery: Option<PathBuf>,
    temp: Option<PathBuf>,
}

fn current() -> Folders {
    let os = if cfg!(windows) { Os::Windows } else { Os::Unix };
    resolve(os, |name| match (name, DATA_DIR.get()) {
        ("MSH_DATA_DIR", Some(dir)) => Some(dir.into()),
        _ => std::env::var_os(name),
    })
}

/// The folders of a system with the given environment variables.
fn resolve(os: Os, var: impl Fn(&str) -> Option<OsString>) -> Folders {
    let folder = |name: &str| var(name).filter(|v| !v.is_empty()).map(PathBuf::from);
    let mut folders = if let Some(root) = folder("MSH_DATA_DIR") {
        Folders {
            libraries: Some(root.join("libraries")),
            catalog_settings: Some(root.join("settings").join("catalog.json")),
            recovery: Some(root.join("recovery")),
            temp: Some(root.join("tmp")),
            data: Some(root),
        }
    } else {
        let (data, libraries) = match os {
            Os::Windows => {
                let roaming = folder("APPDATA");
                (
                    roaming.as_ref().map(|r| r.join(APP)),
                    roaming.map(|r| r.join("eTeks").join("Sweet Home 3D")),
                )
            }
            Os::Unix => {
                let home = folder("HOME");
                let xdg = folder("XDG_DATA_HOME").filter(|p| p.to_string_lossy().starts_with('/'));
                (
                    xdg.or_else(|| home.as_ref().map(|h| h.join(".local").join("share")))
                        .map(|d| d.join(APP)),
                    home.map(|h| h.join(".eteks").join("sweethome3d")),
                )
            }
        };
        Folders {
            libraries,
            catalog_settings: data.as_ref().map(|d| d.join("catalog.json")),
            recovery: data.as_ref().map(|d| d.join("recovery")),
            temp: None,
            data,
        }
    };
    if let Some(file) = folder("MSH_CATALOG_SETTINGS") {
        folders.catalog_settings = Some(file);
    }
    folders
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Looks variables up in a list instead of the environment.
    fn vars<'a>(list: &'a [(&str, &str)]) -> impl Fn(&str) -> Option<OsString> + 'a {
        move |name| {
            list.iter()
                .find(|(n, _)| *n == name)
                .map(|(_, v)| OsString::from(v))
        }
    }

    #[test]
    fn windows_folders_are_those_of_earlier_versions() {
        let roaming = Path::new("C:/Users/me/AppData/Roaming");
        let f = resolve(
            Os::Windows,
            vars(&[
                ("APPDATA", "C:/Users/me/AppData/Roaming"),
                ("HOME", "/home/me"),
            ]),
        );
        let ours = roaming.join("ch.mysweethome.app");
        assert_eq!(f.catalog_settings, Some(ours.join("catalog.json")));
        assert_eq!(f.recovery, Some(ours.join("recovery")));
        assert_eq!(f.data, Some(ours));
        assert_eq!(
            f.libraries,
            Some(roaming.join("eTeks").join("Sweet Home 3D"))
        );
    }

    #[test]
    fn linux_folders_follow_xdg() {
        let f = resolve(
            Os::Unix,
            vars(&[("HOME", "/home/me"), ("XDG_DATA_HOME", "/data")]),
        );
        let ours = Path::new("/data").join("ch.mysweethome.app");
        assert_eq!(f.catalog_settings, Some(ours.join("catalog.json")));
        assert_eq!(f.recovery, Some(ours.join("recovery")));
        assert_eq!(f.data, Some(ours));
        // Sweet Home 3D does not follow XDG
        assert_eq!(
            f.libraries,
            Some(Path::new("/home/me").join(".eteks").join("sweethome3d"))
        );
    }

    #[test]
    fn linux_folders_without_xdg_are_below_home() {
        let ours = Path::new("/home/me")
            .join(".local")
            .join("share")
            .join("ch.mysweethome.app");
        // A relative XDG folder is invalid and ignored, as the XDG specification says
        for list in [
            &[("HOME", "/home/me")][..],
            &[("HOME", "/home/me"), ("XDG_DATA_HOME", "data")][..],
        ] {
            assert_eq!(resolve(Os::Unix, vars(list)).data, Some(ours.clone()));
        }
    }

    #[test]
    fn the_data_folder_holds_everything() {
        for os in [Os::Windows, Os::Unix] {
            let f = resolve(
                os,
                vars(&[
                    ("MSH_DATA_DIR", "/srv/msh"),
                    ("APPDATA", "C:/Roaming"),
                    ("HOME", "/home/me"),
                ]),
            );
            let root = Path::new("/srv/msh");
            assert_eq!(f.data, Some(root.to_owned()));
            assert_eq!(f.libraries, Some(root.join("libraries")));
            assert_eq!(
                f.catalog_settings,
                Some(root.join("settings").join("catalog.json"))
            );
            assert_eq!(f.recovery, Some(root.join("recovery")));
        }
    }

    #[test]
    fn the_catalog_settings_can_lie_elsewhere() {
        let f = resolve(
            Os::Unix,
            vars(&[
                ("MSH_CATALOG_SETTINGS", "/etc/catalog.json"),
                ("MSH_DATA_DIR", "/srv/msh"),
            ]),
        );
        assert_eq!(f.catalog_settings, Some(PathBuf::from("/etc/catalog.json")));
        assert_eq!(f.data, Some(PathBuf::from("/srv/msh")));
    }

    #[test]
    fn empty_variables_are_ignored() {
        let f = resolve(
            Os::Windows,
            vars(&[
                ("MSH_DATA_DIR", ""),
                ("MSH_CATALOG_SETTINGS", ""),
                ("APPDATA", "C:/Roaming"),
            ]),
        );
        let ours = Path::new("C:/Roaming").join("ch.mysweethome.app");
        assert_eq!(f.catalog_settings, Some(ours.join("catalog.json")));
        assert_eq!(resolve(Os::Unix, vars(&[("HOME", "")])), Folders::default());
    }

    #[test]
    fn without_any_variable_there_are_no_folders() {
        for os in [Os::Windows, Os::Unix] {
            assert_eq!(resolve(os, vars(&[])), Folders::default());
        }
    }

    #[test]
    fn only_windows_ignores_case_in_paths() {
        let same = path_key(Path::new("Lib/Chairs.sh3f")) == path_key(Path::new("lib/chairs.sh3f"));
        assert_eq!(same, cfg!(windows));
    }
}
