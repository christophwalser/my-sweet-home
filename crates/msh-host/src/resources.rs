//! Models and textures for the windows.
//!
//! Addresses (the desktop app serves them as `http://msh.localhost/…`):
//! - `/doc/{docId}/{entry}` – resource inside an opened `.sh3d` file. If the
//!   entry is not part of the file (e.g. example projects that reference the
//!   Sweet Home 3D catalog by class path), the libraries are searched.
//! - `/lib/{libIndex}/{entry}` – resource inside a library file.
//! - `/doc/{address}/{entry}`, `/lib/{libIndex}-{version}/{entry}` – the same with an address
//!   that changes with the content (homes shared by browsers, see `addresses`).
//! - `/stage/{stageId}/{entry}` – file of a model in the import preview.
//!
//! Relative references inside models (OBJ → MTL → textures) resolve naturally
//! because the address mirrors the ZIP folder structure.

use crate::Host;
use crate::addresses::{self, Stamp};
use std::collections::HashMap;
use std::fs::File;
use std::io::BufReader;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};

type Archive = zip::ZipArchive<BufReader<File>>;

/// Opened library archives plus an index from entry name to library.
#[derive(Default)]
pub struct LibraryStore {
    pub paths: Vec<PathBuf>,
    /// Size and time of the files when the store was made
    stamps: Vec<Stamp>,
    archives: Mutex<HashMap<usize, Arc<Mutex<Archive>>>>,
    entry_index: OnceLock<HashMap<String, usize>>,
}

impl LibraryStore {
    pub fn new(paths: Vec<PathBuf>) -> Self {
        Self {
            stamps: paths.iter().map(|p| addresses::stamp(p)).collect(),
            paths,
            ..Default::default()
        }
    }

    /// Changes with the file of library `index`.
    pub fn version(&self, index: usize) -> Option<String> {
        let (path, stamp) = (self.paths.get(index)?, self.stamps.get(index)?);
        Some(addresses::library_version(path, stamp))
    }

    /// Whether these are still the library files of this machine, unchanged.
    pub(crate) fn is_current(&self) -> bool {
        msh_catalog::find_all_libraries(&[]) == self.paths
            && self
                .paths
                .iter()
                .zip(&self.stamps)
                .all(|(p, s)| addresses::stamp(p) == *s)
    }

    fn archive(&self, index: usize) -> Option<Arc<Mutex<Archive>>> {
        let mut archives = self.archives.lock().ok()?;
        if let Some(a) = archives.get(&index) {
            return Some(a.clone());
        }
        let path = self.paths.get(index)?;
        let file = File::open(path).ok()?;
        let archive = zip::ZipArchive::new(BufReader::new(file)).ok()?;
        let a = Arc::new(Mutex::new(archive));
        archives.insert(index, a.clone());
        Some(a)
    }

    /// Reads an entry from library `index`.
    pub fn read(&self, index: usize, entry: &str) -> Option<Vec<u8>> {
        let archive = self.archive(index)?;
        let mut archive = archive.lock().ok()?;
        let mut file = archive.by_name(entry.trim_start_matches('/')).ok()?;
        let declared = file.size();
        msh_format::limits::read_entry(&mut file, declared).ok()
    }

    /// Finds an entry in any library (first match wins).
    pub fn find(&self, entry: &str) -> Option<Vec<u8>> {
        let index = self.entry_index.get_or_init(|| self.build_index());
        let lib = *index.get(entry.trim_start_matches('/'))?;
        self.read(lib, entry)
    }

    fn build_index(&self) -> HashMap<String, usize> {
        let mut map = HashMap::new();
        for i in (0..self.paths.len()).rev() {
            if let Some(archive) = self.archive(i)
                && let Ok(archive) = archive.lock()
            {
                for name in archive.file_names().flatten() {
                    map.insert(name.into_owned(), i);
                }
            }
        }
        map
    }
}

/// A file for a window with the headers to send it with.
pub struct Resource {
    pub data: Vec<u8>,
    pub content_type: &'static str,
    pub cache_control: &'static str,
}

impl Host {
    /// The file at a percent-encoded path like `/doc/3/model.obj`.
    pub fn resource(&self, path: &str) -> Option<Resource> {
        let path = percent_encoding::percent_decode_str(path).decode_utf8_lossy();
        let mut parts = path.trim_start_matches('/').splitn(3, '/');
        let (kind, id, entry) = (parts.next()?, parts.next()?, parts.next()?);
        // Resources of a home can change while it is edited; library files do not. What is
        // under an address of its content never changes.
        const FOR_EVER: &str = "public, max-age=31536000, immutable";
        let (data, cache_control) = match kind {
            "doc" if id.starts_with(addresses::PREFIX) => (self.content_at(id, entry), FOR_EVER),
            "doc" => (
                self.doc_content(id.parse().ok()?, entry)
                    .or_else(|| self.libraries().find(entry)),
                "no-cache",
            ),
            "lib" => match id.split_once('-') {
                Some((index, version)) => {
                    let index = index.parse().ok()?;
                    let store = self.libraries();
                    let same = store.version(index).as_deref() == Some(version);
                    (same.then(|| store.read(index, entry)).flatten(), FOR_EVER)
                }
                None => (
                    self.libraries().read(id.parse().ok()?, entry),
                    "max-age=3600",
                ),
            },
            "stage" => (self.staged_file(id.parse().ok()?, entry), "max-age=3600"),
            _ => return None,
        };
        let data = data?;
        Some(Resource {
            content_type: content_type(entry, &data),
            data,
            cache_control,
        })
    }
}

fn content_type(name: &str, data: &[u8]) -> &'static str {
    let ext = Path::new(name)
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase);
    match ext.as_deref() {
        Some("png") => "image/png",
        Some("jpg" | "jpeg") => "image/jpeg",
        Some("gif") => "image/gif",
        Some("bmp") => "image/bmp",
        Some("svg") => "image/svg+xml",
        Some("obj" | "mtl") => "text/plain",
        Some("dae") => "model/vnd.collada+xml",
        _ if data.starts_with(&[0x89, b'P', b'N', b'G']) => "image/png",
        _ if data.starts_with(&[0xFF, 0xD8, 0xFF]) => "image/jpeg",
        _ => "application/octet-stream",
    }
}
