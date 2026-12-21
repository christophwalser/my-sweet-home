//! Models and textures in the libraries.

use std::collections::HashMap;
use std::fs::File;
use std::io::BufReader;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock};

type Archive = zip::ZipArchive<BufReader<File>>;

/// Opened library archives plus an index from entry name to library.
#[derive(Default)]
pub struct LibraryStore {
    pub paths: Vec<PathBuf>,
    archives: Mutex<HashMap<usize, Arc<Mutex<Archive>>>>,
    entry_index: OnceLock<HashMap<String, usize>>,
}

impl LibraryStore {
    pub fn new(paths: Vec<PathBuf>) -> Self {
        Self {
            paths,
            ..Default::default()
        }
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
