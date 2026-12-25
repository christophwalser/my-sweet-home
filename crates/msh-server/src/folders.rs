//! The data folder of the server.
//!
//! `homes/` holds the homes, one `.sh3d` file each; its name without the ending is the name of
//! the home. `backup/` holds the previous file of a replaced or deleted home, `tmp/` uploads.
//! `libraries/`, `settings/` and `recovery/` are the folders of `msh_catalog::folders`.
//!
//! Names come from browsers: every function checks them before it touches a file.

use msh_catalog::library_edit::HISTORY_DIR;
use msh_core::Document;
use std::fmt;
use std::path::{Component, Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const MAX_CHARS: usize = 100;
/// File systems allow 255 bytes, of which endings need some.
const MAX_BYTES: usize = 230;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    /// The name cannot be used for a home
    Name,
    /// There is no home of this name
    Missing,
    /// There is a home of this name already
    Exists,
    /// The uploaded file is not a home
    Unreadable(String),
    /// A file for an import is not there any more
    Gone,
    /// The file to import is no model
    Model(String),
    Io(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Name => f.write_str("this name cannot be used"),
            Self::Missing => f.write_str("there is no home of this name"),
            Self::Exists => f.write_str("a home of this name exists already"),
            Self::Unreadable(e) => write!(f, "the file cannot be read as a home: {e}"),
            Self::Gone => f.write_str("the uploaded file is gone"),
            Self::Model(e) | Self::Io(e) => f.write_str(e),
        }
    }
}

impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Self {
        Self::Io(e.to_string())
    }
}

/// What happens to an upload whose name is taken.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Conflict {
    Fail,
    /// The previous file becomes the backup copy
    Replace,
    /// The upload gets a number
    Keep,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HomeFile {
    pub name: String,
    pub size: u64,
    /// Time of the last change in milliseconds since 1970
    pub modified_ms: u64,
}

/// Whether a home may have this name.
pub fn check_name(name: &str) -> Result<(), Error> {
    if name.chars().count() > MAX_CHARS {
        return Err(Error::Name);
    }
    check_file_name(name)
}

/// Whether a file may have this name. The rules of Windows count as well, because homes are
/// downloaded there.
pub fn check_file_name(name: &str) -> Result<(), Error> {
    const RESERVED: [&str; 4] = ["con", "prn", "aux", "nul"];
    let ends = |c: char| c == '.' || c.is_whitespace();
    let device = name.split('.').next().unwrap_or("").to_lowercase();
    let port = device
        .strip_prefix("com")
        .or_else(|| device.strip_prefix("lpt"))
        .is_some_and(|n| n.len() == 1 && n.as_bytes()[0].is_ascii_digit());
    let valid = !name.is_empty()
        && name.len() <= MAX_BYTES
        && !name.starts_with(ends)
        && !name.ends_with(ends)
        && !name.contains(|c: char| c.is_control() || r#"/\:*?"<>|"#.contains(c))
        && !RESERVED.contains(&device.as_str())
        && !port;
    if valid { Ok(()) } else { Err(Error::Name) }
}

pub struct Folders {
    root: PathBuf,
}

impl Folders {
    /// Creates what is missing.
    pub fn new(root: &Path) -> std::io::Result<Self> {
        for dir in [
            "homes",
            "backup",
            "tmp",
            "libraries",
            "settings",
            "recovery",
        ] {
            std::fs::create_dir_all(root.join(dir))?;
        }
        // Without links and relative parts, so it can be found in texts of errors
        let root = root.canonicalize()?;
        // The steps that could be undone ended with the program before
        let _ = std::fs::remove_dir_all(root.join("tmp").join(HISTORY_DIR));
        Ok(Self { root })
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Where the file of a home with a checked name is.
    pub fn path(&self, name: &str) -> PathBuf {
        self.root.join("homes").join(format!("{name}.sh3d"))
    }

    pub fn homes(&self) -> Result<Vec<HomeFile>, Error> {
        let mut homes: Vec<HomeFile> = std::fs::read_dir(self.root.join("homes"))?
            .filter_map(Result::ok)
            .filter_map(|entry| {
                let file = entry.file_name().into_string().ok()?;
                let name = file.strip_suffix(".sh3d")?;
                check_name(name).ok()?;
                // Of the entry itself: a link is no file
                let data = entry.metadata().ok().filter(|m| m.is_file())?;
                let changed = data.modified().ok()?.duration_since(UNIX_EPOCH).ok()?;
                Some(HomeFile {
                    name: name.to_owned(),
                    size: data.len(),
                    modified_ms: u64::try_from(changed.as_millis()).ok()?,
                })
            })
            .collect();
        homes.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(homes)
    }

    /// The file of an existing home.
    pub fn file(&self, name: &str) -> Result<PathBuf, Error> {
        check_name(name)?;
        // The list compares the name exactly, also where the file system does not
        if self.homes()?.iter().any(|h| h.name == name) {
            Ok(self.path(name))
        } else {
            Err(Error::Missing)
        }
    }

    /// The file of a home that does not exist yet.
    pub fn new_file(&self, name: &str) -> Result<PathBuf, Error> {
        check_name(name)?;
        let path = self.path(name);
        if path.symlink_metadata().is_ok() {
            return Err(Error::Exists);
        }
        Ok(path)
    }

    /// The name itself or, if it is taken, the first free one with a number.
    pub fn free_name(&self, name: &str) -> Result<String, Error> {
        match self.new_file(name) {
            Ok(_) => return Ok(name.to_owned()),
            Err(Error::Exists) => {}
            Err(e) => return Err(e),
        }
        let base = name
            .strip_suffix(')')
            .and_then(|n| n.rsplit_once(" ("))
            .filter(|(_, number)| number.parse::<u32>().is_ok())
            .map_or(name, |(base, _)| base);
        for number in 2..10_000 {
            let ending = format!(" ({number})");
            let mut start = base.to_owned();
            while start.chars().count() + ending.len() > MAX_CHARS
                || start.len() + ending.len() > MAX_BYTES
            {
                start.pop();
            }
            let free = format!("{}{ending}", start.trim_end());
            if self.new_file(&free).is_ok() {
                return Ok(free);
            }
        }
        Err(Error::Exists)
    }

    pub fn create(&self, name: &str, wall_height: f32) -> Result<(), Error> {
        let path = self.new_file(name)?;
        Document::new_home(None, wall_height)
            .file
            .save(path)
            .map_err(|e| Error::Io(e.to_string()))
    }

    pub fn rename(&self, from: &str, to: &str) -> Result<(), Error> {
        let from = self.file(from)?;
        Ok(std::fs::rename(from, self.new_file(to)?)?)
    }

    /// Copies the saved file; returns the name of the copy.
    pub fn duplicate(&self, name: &str) -> Result<String, Error> {
        let from = self.file(name)?;
        let copy = self.free_name(name)?;
        self.copy(&from, &self.path(&copy))?;
        Ok(copy)
    }

    /// Moves the file of a home to `backup/`, which needs no space: deleting works on a full
    /// disk. Its unsaved state is kept as well, if there is one and space for it.
    pub fn remove(&self, name: &str, unsaved: Option<&Path>) -> Result<(), Error> {
        let file = self.file(name)?;
        let dir = self.root.join("backup");
        if let Some(unsaved) = unsaved {
            let _ = self.copy(unsaved, &dir.join(format!("{name} (unsaved).sh3d")));
        }
        Ok(std::fs::rename(file, dir.join(format!("{name}.sh3d")))?)
    }

    /// Keeps the file of a home, and its unsaved state if there is one, in `backup/`. Only the
    /// last copy is kept.
    pub fn backup(&self, name: &str, unsaved: Option<&Path>) -> Result<(), Error> {
        let dir = self.root.join("backup");
        self.copy(&self.file(name)?, &dir.join(format!("{name}.sh3d")))?;
        if let Some(unsaved) = unsaved {
            self.copy(unsaved, &dir.join(format!("{name} (unsaved).sh3d")))?;
        }
        Ok(())
    }

    /// Copies a file so that the target is complete or as before.
    fn copy(&self, from: &Path, to: &Path) -> Result<(), Error> {
        let part = self.new_upload()?;
        let copied = std::fs::copy(from, &part)
            .and_then(|_| std::fs::File::options().write(true).open(&part)?.sync_all())
            .and_then(|()| std::fs::rename(&part, to));
        self.drop_upload(&part);
        Ok(copied?)
    }

    /// A path in `tmp/` in a folder of its own.
    pub fn new_upload(&self) -> Result<PathBuf, Error> {
        Ok(self.new_upload_folder()?.1.join("upload.sh3d"))
    }

    fn new_upload_folder(&self) -> Result<(String, PathBuf), Error> {
        let id = uuid::Uuid::new_v4().simple().to_string();
        let dir = self.root.join("tmp").join(&id);
        std::fs::create_dir(&dir)?;
        Ok((id, dir))
    }

    /// Where a file for an import goes, and how browsers call it. `with`: the folder of a file
    /// uploaded before, for files that belong together (a model and its textures).
    pub fn new_file_upload(
        &self,
        name: &str,
        with: Option<&str>,
    ) -> Result<(PathBuf, String), Error> {
        check_file_name(name)?;
        let (id, dir) = match with {
            Some(id) => {
                let known = id.len() == 32 && id.bytes().all(|b| b.is_ascii_hexdigit());
                let dir = self.root.join("tmp").join(id);
                if !known || !dir.is_dir() {
                    return Err(Error::Gone);
                }
                (id.to_owned(), dir)
            }
            None => self.new_upload_folder()?,
        };
        Ok((dir.join(name), format!("tmp/{id}/{name}")))
    }

    /// The file for an import a browser names: only what lies in a folder of `tmp/`.
    pub fn file_to_import(&self, shown: &str) -> Result<PathBuf, Error> {
        let tmp = self.root.join("tmp");
        let mut path = self.root.clone();
        for part in Path::new(shown).components() {
            let Component::Normal(part) = part else {
                return Err(Error::Gone);
            };
            path.push(part);
        }
        // A link could lead anywhere
        path.canonicalize()
            .ok()
            .filter(|p| p.is_file() && p.starts_with(&tmp) && p.parent() != Some(&tmp))
            .ok_or(Error::Gone)
    }

    /// Deletes an upload with its folder.
    pub fn drop_upload(&self, upload: &Path) {
        if let Some(dir) = upload.parent() {
            let _ = std::fs::remove_dir_all(dir);
        }
    }

    /// Makes an upload a home, if it can be read, and returns the name it got. `unsaved` is the
    /// unsaved state of a home that is replaced. The upload is gone afterwards.
    pub fn take_upload(
        &self,
        upload: &Path,
        name: &str,
        conflict: Conflict,
        unsaved: Option<&Path>,
    ) -> Result<String, Error> {
        let taken = self.place(upload, name, conflict, unsaved);
        self.drop_upload(upload);
        taken
    }

    fn place(
        &self,
        upload: &Path,
        name: &str,
        conflict: Conflict,
        unsaved: Option<&Path>,
    ) -> Result<String, Error> {
        check_name(name)?;
        Document::open(upload).map_err(|e| Error::Unreadable(e.to_string()))?;
        let name = match (self.new_file(name), conflict) {
            (Err(Error::Exists), Conflict::Replace) => {
                self.backup(name, unsaved)?;
                name.to_owned()
            }
            (_, Conflict::Keep) => self.free_name(name)?,
            (free, _) => free.map(|_| name.to_owned())?,
        };
        std::fs::File::options()
            .write(true)
            .open(upload)?
            .sync_all()?;
        std::fs::rename(upload, self.path(&name))?;
        Ok(name)
    }

    /// Deletes uploads nobody finished.
    pub fn clean(&self, older_than: Duration) {
        let Ok(entries) = std::fs::read_dir(self.root.join("tmp")) else {
            return;
        };
        let entries = entries.filter_map(Result::ok);
        // Undo ends with the program, not after some time
        for entry in entries.filter(|e| e.file_name() != HISTORY_DIR) {
            let age = entry
                .metadata()
                .and_then(|m| m.modified())
                .ok()
                .and_then(|t| SystemTime::now().duration_since(t).ok());
            if age.is_some_and(|a| a > older_than) {
                let _ = std::fs::remove_dir_all(entry.path());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A data folder of its own, deleted at the end.
    struct Data(PathBuf);

    impl Data {
        fn new() -> (Self, Folders) {
            let root = std::env::temp_dir()
                .join("msh-tests")
                .join(format!("folders-{}", uuid::Uuid::new_v4()));
            let folders = Folders::new(&root).unwrap();
            (Self(root), folders)
        }

        fn read(&self, file: &str) -> Vec<u8> {
            std::fs::read(self.0.join(file)).unwrap_or_default()
        }
    }

    impl Drop for Data {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// An upload with a home of this wall height, so files can be told apart.
    fn upload(f: &Folders, wall_height: f32) -> PathBuf {
        let path = f.new_upload().unwrap();
        Document::new_home(None, wall_height)
            .file
            .save(&path)
            .unwrap();
        path
    }

    fn names(f: &Folders) -> Vec<String> {
        f.homes().unwrap().into_iter().map(|h| h.name).collect()
    }

    fn height(path: &Path) -> Option<f32> {
        Document::open(path).unwrap().home().attrs.wall_height
    }

    #[test]
    fn names_that_lead_elsewhere_are_refused() {
        let (_data, f) = Data::new();
        std::fs::write(f.root().join("outside.sh3d"), "x").unwrap();
        for name in [
            "",
            ".",
            "..",
            "../outside",
            "..\\outside",
            "/etc/passwd",
            "a/b",
            "a\\b",
            "C:x",
            "a.",
            ".a",
            " a",
            "a ",
            "con",
            "NUL.txt",
            "com1",
            "\0",
            "a\nb",
            "a?",
            &"a".repeat(101),
            &"\u{1F3E0}".repeat(60),
        ] {
            assert_eq!(check_name(name), Err(Error::Name), "{name:?}");
            assert_eq!(f.file(name), Err(Error::Name), "{name:?}");
            assert_eq!(f.new_file(name), Err(Error::Name), "{name:?}");
            assert_eq!(f.remove(name, None), Err(Error::Name), "{name:?}");
            assert_eq!(f.create(name, 250.0), Err(Error::Name), "{name:?}");
            assert_eq!(
                f.take_upload(&upload(&f, 1.0), name, Conflict::Keep, None),
                Err(Error::Name),
                "{name:?}"
            );
        }
        assert!(names(&f).is_empty());
    }

    #[test]
    fn usual_names_are_accepted() {
        let (_data, f) = Data::new();
        let long = "ä".repeat(100);
        for name in [
            "Haus Variante B",
            "Müller & Söhne 100%",
            "EG #2",
            "v1.2",
            "console",
            "$(x) 'y'; z",
            &long,
        ] {
            f.create(name, 250.0).unwrap();
            assert!(f.file(name).unwrap().is_file(), "{name}");
        }
        assert_eq!(names(&f).len(), 7);
        assert_eq!(f.create("EG #2", 250.0), Err(Error::Exists));
    }

    #[test]
    fn only_homes_are_listed() {
        let (data, f) = Data::new();
        f.create("b", 250.0).unwrap();
        f.create("A", 250.0).unwrap();
        for other in ["a.sh3d.tmp", "notes.txt", ".sh3d", ".hidden.sh3d"] {
            std::fs::write(data.0.join("homes").join(other), "x").unwrap();
        }
        std::fs::create_dir(data.0.join("homes/folder.sh3d")).unwrap();
        let homes = f.homes().unwrap();
        assert_eq!(names(&f), ["A", "b"]);
        assert!(homes[0].size > 100);
        let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
        assert!(homes[0].modified_ms.abs_diff(now.as_millis() as u64) < 60_000);
        assert_eq!(f.file("folder"), Err(Error::Missing));
    }

    #[cfg(unix)]
    #[test]
    fn a_link_is_no_home() {
        let (data, f) = Data::new();
        f.create("real", 250.0).unwrap();
        let link = data.0.join("homes/link.sh3d");
        std::os::unix::fs::symlink(data.0.join("homes/real.sh3d"), link).unwrap();
        assert_eq!(names(&f), ["real"]);
        assert_eq!(f.file("link"), Err(Error::Missing));
        assert_eq!(f.new_file("link"), Err(Error::Exists));
    }

    #[test]
    fn an_unreadable_upload_changes_nothing() {
        let (data, f) = Data::new();
        f.create("Haus", 250.0).unwrap();
        let before = data.read("homes/Haus.sh3d");
        for content in ["", "no zip"] {
            let path = f.new_upload().unwrap();
            std::fs::write(&path, content).unwrap();
            let r = f.take_upload(&path, "Haus", Conflict::Replace, None);
            assert!(matches!(r, Err(Error::Unreadable(_))), "{r:?}");
            assert!(!path.exists());
        }
        assert_eq!(data.read("homes/Haus.sh3d"), before);
        assert!(data.read("backup/Haus.sh3d").is_empty());
    }

    #[test]
    fn an_upload_does_not_replace_unasked() {
        let (_data, f) = Data::new();
        f.create("Haus", 250.0).unwrap();
        let path = upload(&f, 300.0);
        let r = f.take_upload(&path, "Haus", Conflict::Fail, None);
        assert_eq!(r, Err(Error::Exists));
        assert_eq!(height(&f.file("Haus").unwrap()), Some(250.0));
        assert!(!path.exists());
    }

    #[test]
    fn replacing_keeps_one_backup_copy() {
        let (data, f) = Data::new();
        f.create("Haus", 1.0).unwrap();
        let unsaved = upload(&f, 1.5);
        for new in [2.0, 3.0] {
            let path = upload(&f, new);
            let r = f.take_upload(&path, "Haus", Conflict::Replace, Some(&unsaved));
            assert_eq!(r, Ok("Haus".into()));
        }
        assert_eq!(height(&f.file("Haus").unwrap()), Some(3.0));
        assert_eq!(height(&data.0.join("backup/Haus.sh3d")), Some(2.0));
        let kept = data.0.join("backup/Haus (unsaved).sh3d");
        assert_eq!(height(&kept), Some(1.5));
        let count = std::fs::read_dir(data.0.join("backup")).unwrap().count();
        assert_eq!(count, 2);
    }

    #[test]
    fn keeping_both_adds_a_number() {
        let (_data, f) = Data::new();
        let keep = |name: &str| {
            f.take_upload(&upload(&f, 1.0), name, Conflict::Keep, None)
                .unwrap()
        };
        assert_eq!(keep("Haus"), "Haus");
        assert_eq!(keep("Haus"), "Haus (2)");
        assert_eq!(keep("Haus"), "Haus (3)");
        assert_eq!(keep("Haus (2)"), "Haus (4)");
        // A number that belongs to the name
        assert_eq!(keep("Plan (alt)"), "Plan (alt)");
        assert_eq!(keep("Plan (alt)"), "Plan (alt) (2)");
        let long = "x".repeat(100);
        keep(&long);
        let numbered = keep(&long);
        assert!(numbered.ends_with("x (2)") && check_name(&numbered).is_ok());
        assert_eq!(f.duplicate("Plan (alt)").unwrap(), "Plan (alt) (3)");
        assert_eq!(f.duplicate("other"), Err(Error::Missing));
    }

    #[test]
    fn a_failed_backup_keeps_the_home() {
        let (data, f) = Data::new();
        f.create("Haus", 250.0).unwrap();
        std::fs::remove_dir(data.0.join("backup")).unwrap();
        std::fs::write(data.0.join("backup"), "in the way").unwrap();
        let r = f.take_upload(&upload(&f, 300.0), "Haus", Conflict::Replace, None);
        assert!(matches!(r, Err(Error::Io(_))), "{r:?}");
        assert_eq!(height(&f.file("Haus").unwrap()), Some(250.0));
    }

    #[test]
    fn renaming_to_an_existing_name_fails() {
        let (_data, f) = Data::new();
        f.create("a", 1.0).unwrap();
        f.create("b", 2.0).unwrap();
        assert_eq!(f.rename("a", "b"), Err(Error::Exists));
        assert_eq!(height(&f.file("b").unwrap()), Some(2.0));
        assert_eq!(f.rename("missing", "c"), Err(Error::Missing));
        f.rename("a", "Ä 1").unwrap();
        assert_eq!(names(&f), ["b", "Ä 1"]);
    }

    #[test]
    fn a_removed_home_is_kept_in_the_backup() {
        let (data, f) = Data::new();
        f.create("a", 1.0).unwrap();
        f.create("b", 2.0).unwrap();
        let unsaved = upload(&f, 1.5);
        f.remove("a", Some(&unsaved)).unwrap();
        assert_eq!(names(&f), ["b"]);
        assert_eq!(height(&data.0.join("backup/a.sh3d")), Some(1.0));
        let kept = data.0.join("backup/a (unsaved).sh3d");
        assert_eq!(height(&kept), Some(1.5));
        assert_eq!(f.remove("a", None), Err(Error::Missing));
    }

    #[test]
    fn old_uploads_are_deleted() {
        let (data, f) = Data::new();
        let path = upload(&f, 1.0);
        f.clean(Duration::from_secs(3600));
        assert!(path.exists());
        std::thread::sleep(Duration::from_millis(20));
        f.clean(Duration::from_millis(1));
        assert_eq!(std::fs::read_dir(data.0.join("tmp")).unwrap().count(), 0);
    }
}
