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

/// Whether a file is a picture of a kind browsers show.
fn is_picture(data: &[u8]) -> bool {
    data.starts_with(b"\x89PNG\r\n\x1a\n") || data.starts_with(&[0xFF, 0xD8, 0xFF])
}

/// Addresses of the contents of a home.
#[derive(Debug, Clone, Default)]
pub(crate) struct Addresses {
    /// By the first part of the names
    pub groups: BTreeMap<String, String>,
    /// Pictures that are equal to another one: their names and that of the first one. Models
    /// bring their own copies of the same textures.
    pub copies: BTreeMap<String, String>,
    /// Hashes of the pictures by name
    pictures: BTreeMap<String, [u8; 32]>,
}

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
        let before = self.groups.len();
        self.groups.retain(|g, _| groups.contains(g.as_str()));
        let mut changed = self.groups.len() != before;
        let mut new: BTreeMap<&str, Vec<&ContentEntry>> = BTreeMap::new();
        for c in contents {
            let g = group(&c.name);
            if !self.groups.contains_key(g) {
                new.entry(g).or_default().push(c);
            }
        }
        for (g, mut entries) in new {
            entries.sort_by(|a, b| a.name.cmp(&b.name));
            let mut hash = Sha256::new();
            for e in entries {
                for part in [e.name.as_bytes(), &e.data] {
                    hash.update((part.len() as u64).to_le_bytes());
                    hash.update(part);
                }
                if is_picture(&e.data) {
                    self.pictures
                        .insert(e.name.clone(), Sha256::digest(&e.data).into());
                }
            }
            self.groups
                .insert(g.to_owned(), format!("{PREFIX}{}", short(hash)));
            changed = true;
        }
        if changed {
            self.pictures
                .retain(|name, _| self.groups.contains_key(group(name)));
            self.copies = copies(&self.pictures);
        }
        changed
    }
}

/// The names of equal pictures with that of the first one of them.
fn copies(pictures: &BTreeMap<String, [u8; 32]>) -> BTreeMap<String, String> {
    let mut first = BTreeMap::new();
    let mut copies = BTreeMap::new();
    for (name, hash) in pictures {
        let known = *first.entry(hash).or_insert(name);
        if known != name {
            copies.insert(name.clone(), known.clone());
        }
    }
    copies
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
