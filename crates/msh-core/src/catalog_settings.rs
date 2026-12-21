//! The user's catalog settings of My Sweet Home: libraries that are hidden from the catalog
//! and categories the user gave catalog items (e.g. by dragging them to another category).
//!
//! They are kept apart from the library files, so libraries of the Sweet Home 3D installation
//! (read-only) can be changed as well and Sweet Home 3D's own files stay untouched. Stored in
//! `catalog.json` in the folder of `msh_catalog::folders`.

use msh_catalog::folders::path_key;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// Kind of catalog item a category belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ItemKind {
    Furniture,
    Textures,
}

impl ItemKind {
    fn prefix(self) -> &'static str {
        match self {
            ItemKind::Furniture => "furniture",
            ItemKind::Textures => "textures",
        }
    }
}

#[derive(Debug, Default, Clone, Serialize, Deserialize, PartialEq)]
pub struct CatalogSettings {
    /// Library files that are not shown in the catalog
    #[serde(default)]
    pub hidden_libraries: Vec<PathBuf>,
    /// Category chosen by the user, by "<kind>:<catalog ID>"
    #[serde(default)]
    pub categories: BTreeMap<String, String>,
    /// Categories the user created in a library before any item was moved there, by the
    /// key of the library path (`path_key`)
    #[serde(default)]
    pub library_categories: BTreeMap<String, Vec<String>>,
}

/// Whether two paths name the same file (without case on Windows).
fn same_path(a: &Path, b: &Path) -> bool {
    path_key(a) == path_key(b)
}

fn key(kind: ItemKind, id: &str) -> String {
    format!("{}:{id}", kind.prefix())
}

impl CatalogSettings {
    /// File the settings are stored in.
    pub fn path() -> Option<PathBuf> {
        msh_catalog::folders::catalog_settings_file()
    }

    /// The stored settings; defaults when there are none or the file cannot be read.
    pub fn load() -> Self {
        Self::path()
            .and_then(|p| std::fs::read(p).ok())
            .and_then(|data| serde_json::from_slice(&data).ok())
            .unwrap_or_default()
    }

    pub fn save(&self) -> Result<(), String> {
        let path = Self::path().ok_or("the settings folder is unknown")?;
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
        let data = serde_json::to_vec_pretty(self).map_err(|e| e.to_string())?;
        std::fs::write(&path, data).map_err(|e| e.to_string())
    }

    pub fn is_hidden(&self, library: &Path) -> bool {
        self.hidden_libraries.iter().any(|h| same_path(h, library))
    }

    pub fn set_hidden(&mut self, library: &Path, hidden: bool) {
        self.hidden_libraries.retain(|h| !same_path(h, library));
        if hidden {
            self.hidden_libraries.push(library.to_path_buf());
        }
    }

    /// Categories created in a library that may not have items yet.
    pub fn library_categories(&self, library: &Path) -> Vec<String> {
        self.library_categories
            .get(&path_key(library))
            .cloned()
            .unwrap_or_default()
    }

    /// Adds a category to a library; returns false if it exists already.
    pub fn add_library_category(&mut self, library: &Path, name: &str) -> bool {
        let list = self
            .library_categories
            .entry(path_key(library))
            .or_default();
        if list.iter().any(|c| c.eq_ignore_ascii_case(name)) {
            return false;
        }
        list.push(name.to_owned());
        true
    }

    /// Category the user chose for an item, if any.
    pub fn category(&self, kind: ItemKind, id: Option<&str>) -> Option<&str> {
        self.categories.get(&key(kind, id?)).map(String::as_str)
    }

    /// Sets the category of an item; `None` (or an empty name) restores the library's own.
    pub fn set_category(&mut self, kind: ItemKind, id: &str, category: Option<&str>) {
        match category.map(str::trim).filter(|c| !c.is_empty()) {
            Some(c) => {
                self.categories.insert(key(kind, id), c.to_owned());
            }
            None => {
                self.categories.remove(&key(kind, id));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn categories_and_hidden_libraries() {
        let mut s = CatalogSettings::default();
        s.set_category(ItemKind::Furniture, "eTeks#bed", Some(" Bedroom "));
        assert_eq!(
            s.category(ItemKind::Furniture, Some("eTeks#bed")),
            Some("Bedroom")
        );
        assert_eq!(s.category(ItemKind::Textures, Some("eTeks#bed")), None);
        s.set_category(ItemKind::Furniture, "eTeks#bed", Some(""));
        assert!(s.categories.is_empty());

        s.set_hidden(Path::new("/Lib/A.sh3f"), true);
        assert!(s.is_hidden(Path::new("/Lib/A.sh3f")));
        s.set_hidden(Path::new("/Lib/A.sh3f"), false);
        assert!(s.hidden_libraries.is_empty());
    }

    /// Two files on Linux, the same one on Windows.
    #[test]
    fn libraries_that_differ_in_case() {
        let (upper, lower) = (Path::new("/lib/Chairs.sh3f"), Path::new("/lib/chairs.sh3f"));
        let mut s = CatalogSettings::default();
        s.set_hidden(upper, true);
        assert!(s.is_hidden(upper));
        assert_eq!(s.is_hidden(lower), cfg!(windows));
        assert!(s.add_library_category(upper, "Office"));
        assert_eq!(
            s.library_categories(lower).len(),
            usize::from(cfg!(windows))
        );
    }
}
