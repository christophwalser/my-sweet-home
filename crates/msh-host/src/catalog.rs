//! The furniture and texture catalog for the windows, and models to import.

use crate::Host;
use msh_catalog::{Catalog, CatalogKind, open_library};
use msh_core::catalog_settings::{CatalogSettings, ItemKind};
use serde::Serialize;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LibraryDto {
    pub index: usize,
    pub path: PathBuf,
    pub name: Option<String>,
    pub kind: CatalogKind,
    pub license: Option<String>,
    /// Not shown in the catalog (the library editor still lists it)
    pub hidden: bool,
    /// Its items can be changed (libraries in the user's library folders)
    pub editable: bool,
    /// Changes with the file: part of the addresses for browsers (`/lib/{index}-{version}/`)
    #[serde(skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CatalogItemDto {
    pub library: usize,
    /// Index of the item in its library (for the library_* commands)
    pub index: u32,
    pub kind: CatalogKind,
    pub id: Option<String>,
    pub name: String,
    pub category: String,
    pub creator: Option<String>,
    pub license: Option<String>,
    pub tags: Vec<String>,
    /// Entry of the icon (furniture) or image (texture) inside the library
    pub icon: Option<String>,
    pub model: Option<String>,
    pub width: f32,
    pub depth: f32,
    pub height: f32,
    pub door_or_window: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CatalogDto {
    pub libraries: Vec<LibraryDto>,
    pub items: Vec<CatalogItemDto>,
    pub errors: Vec<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StagedModel {
    pub id: u32,
    /// Main model file, served at msh://stage/{id}/{main}
    pub main: String,
    /// Size along x, y (up) and z in cm, if it could be computed (OBJ, glTF)
    pub size_cm: Option<[f32; 3]>,
    /// Center of the model's box in cm from the zero point of its file (with `size_cm`)
    pub center_cm: Option<[f64; 3]>,
    /// Centimeters per unit of the file that the size and the center assume
    pub unit_cm: f32,
    pub files: Vec<String>,
}

/// Parsed libraries by path and language, with the file's size and time when it was read.
type LibraryCache = HashMap<(PathBuf, String), (u64, Option<std::time::SystemTime>, Vec<Catalog>)>;

/// Reads a library, or takes it from the cache if the file did not change since: after an
/// edit in the library editor only the changed library is read again.
fn open_library_cached(path: &Path, lang: &str) -> Result<Vec<Catalog>, msh_catalog::CatalogError> {
    static CACHE: std::sync::Mutex<Option<LibraryCache>> = std::sync::Mutex::new(None);
    let meta = std::fs::metadata(path).ok();
    let stamp = (
        meta.as_ref().map_or(0, std::fs::Metadata::len),
        meta.and_then(|m| m.modified().ok()),
    );
    let key = (path.to_owned(), lang.to_owned());
    if let Some((len, time, catalogs)) = CACHE
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get_or_insert_with(HashMap::new)
        .get(&key)
        && (*len, *time) == stamp
        && stamp.1.is_some()
    {
        return Ok(catalogs.clone());
    }
    let catalogs = open_library(path, Some(lang))?;
    CACHE
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get_or_insert_with(HashMap::new)
        .insert(key, (stamp.0, stamp.1, catalogs.clone()));
    Ok(catalogs)
}

impl Host {
    /// All furniture and texture catalogs found on this machine, in a language like `de`.
    pub fn catalog(&self, lang: &str) -> CatalogDto {
        // On a server, libraries are also copied into the folder by hand while it runs
        if self.shared && !self.libraries().is_current() {
            self.reload_libraries();
            msh_core::catalog::CatalogIndex::reload();
        }
        let store = self.libraries();
        let mut dto = CatalogDto {
            libraries: Vec::new(),
            items: Vec::new(),
            errors: Vec::new(),
        };
        // Hidden libraries are left out; categories chosen by the user replace the library's own
        let settings = CatalogSettings::load();
        for (index, path) in store.paths.iter().enumerate() {
            let hidden = settings.is_hidden(path);
            let editable = msh_catalog::library_edit::is_editable(path);
            let catalogs = match open_library_cached(path, lang) {
                Ok(c) => c,
                Err(e) => {
                    dto.errors.push(e.to_string());
                    continue;
                }
            };
            for c in catalogs {
                // Empty libraries are listed too: the editor shows new ones
                let _ = (c.furniture.is_empty(), c.textures.is_empty());
                dto.libraries.push(LibraryDto {
                    index,
                    path: path.clone(),
                    name: c.name.clone(),
                    kind: c.kind,
                    license: c.license.clone(),
                    hidden,
                    editable,
                    version: self.shared.then(|| store.version(index)).flatten(),
                });
                dto.items.extend(c.furniture.into_iter().map(|f| {
                    CatalogItemDto {
                        library: index,
                        index: f.index,
                        kind: CatalogKind::Furniture,
                        category: settings
                            .category(ItemKind::Furniture, f.id.as_deref())
                            .map_or(f.category, str::to_owned),
                        id: f.id,
                        name: f.name,
                        creator: f.creator,
                        license: f.license.or_else(|| c.license.clone()),
                        tags: f.tags,
                        icon: f.icon,
                        model: f.model,
                        width: f.width,
                        depth: f.depth,
                        height: f.height,
                        door_or_window: f.door_or_window,
                    }
                }));
                dto.items.extend(c.textures.into_iter().map(|t| {
                    CatalogItemDto {
                        library: index,
                        index: t.index,
                        kind: CatalogKind::Textures,
                        category: settings
                            .category(ItemKind::Textures, t.id.as_deref())
                            .map_or(t.category, str::to_owned),
                        id: t.id,
                        name: t.name,
                        creator: t.creator,
                        license: c.license.clone(),
                        tags: Vec::new(),
                        icon: Some(t.image),
                        model: None,
                        width: t.width,
                        depth: 0.0,
                        height: t.height,
                        door_or_window: false,
                    }
                }));
            }
        }
        dto
    }

    /// Collects a 3D model with its files for the furniture import preview.
    pub fn stage(&self, path: &Path) -> Result<StagedModel, String> {
        let package = msh_core::model_package::collect(path).map_err(|e| e.to_string())?;
        let mut staged = StagedModel {
            id: 0,
            main: package.main.clone(),
            size_cm: package.size_cm,
            center_cm: package.center_cm,
            unit_cm: package.unit_cm,
            files: package.files.iter().map(|(n, _)| n.clone()).collect(),
        };
        staged.id = self.stage_model(package);
        Ok(staged)
    }
}
