//! Addresses of resources that change with their content, so browsers can keep the files for
//! long. The desktop app does not use them.
//!
//! All files below the same first part of the entry name (`1/chair.obj`, `1/chair.mtl`) share
//! one address: a model finds its materials and textures by relative names.

use msh_format::ContentEntry;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;
use std::path::Path;
use std::time::SystemTime;

/// First letter of an address, which tells it from the number of an open home.
pub(crate) const PREFIX: char = 'h';

/// The first part of an entry name.
pub(crate) fn group(entry: &str) -> &str {
    entry.split('/').next().unwrap_or(entry)
}

/// The start of a hash as text: enough to tell files apart, short in an address.
fn short(hash: Sha256) -> String {
    hash.finalize()
        .iter()
        .take(8)
        .fold(String::new(), |mut text, byte| {
            let _ = write!(text, "{byte:02x}");
            text
        })
}

/// Addresses of the contents of a home by the first part of their names.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Addresses(pub BTreeMap<String, String>);

impl Addresses {
    pub fn of(contents: &[ContentEntry]) -> Self {
        let mut addresses = Self::default();
        addresses.follow(contents);
        addresses
    }

    /// Adds the addresses of new contents and drops those of removed ones. Contents never
    /// change under their name while a home is open. Returns whether anything changed.
    pub fn follow(&mut self, contents: &[ContentEntry]) -> bool {
        let groups: BTreeSet<&str> = contents.iter().map(|c| group(&c.name)).collect();
        let before = self.0.len();
        self.0.retain(|g, _| groups.contains(g.as_str()));
        let mut changed = self.0.len() != before;
        let new: Vec<&str> = groups
            .into_iter()
            .filter(|g| !self.0.contains_key(*g))
            .collect();
        if new.is_empty() {
            return changed;
        }
        let mut files: BTreeMap<&str, Vec<&ContentEntry>> = BTreeMap::new();
        for c in contents {
            let g = group(&c.name);
            if new.contains(&g) {
                files.entry(g).or_default().push(c);
            }
        }
        for (g, mut entries) in files {
            entries.sort_by(|a, b| a.name.cmp(&b.name));
            let mut hash = Sha256::new();
            for e in entries {
                for part in [e.name.as_bytes(), &e.data] {
                    hash.update((part.len() as u64).to_le_bytes());
                    hash.update(part);
                }
            }
            self.0
                .insert(g.to_owned(), format!("{PREFIX}{}", short(hash)));
            changed = true;
        }
        changed
    }
}

/// Size and time of change of a library file.
pub(crate) type Stamp = (u64, Option<SystemTime>);

pub(crate) fn stamp(path: &Path) -> Stamp {
    std::fs::metadata(path).map_or((0, None), |m| (m.len(), m.modified().ok()))
}

/// The version of a library file, part of the addresses of its contents.
pub(crate) fn library_version(path: &Path, stamp: &Stamp) -> String {
    let time = stamp
        .1
        .and_then(|t| t.duration_since(SystemTime::UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_nanos());
    let mut hash = Sha256::new();
    hash.update(path.to_string_lossy().as_bytes());
    hash.update(stamp.0.to_le_bytes());
    hash.update(time.to_le_bytes());
    short(hash)
}
