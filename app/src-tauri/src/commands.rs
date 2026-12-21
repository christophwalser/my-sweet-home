//! Tauri commands called by the frontend.
//!
//! Changes to the home go through `execute`, which runs a command of the
//! `msh-core` registry — the same commands the CLI and the MCP server use.

use crate::autosave::{self, RecoveryInfo};
use msh_catalog::{Catalog, CatalogKind, open_library};
use msh_core::catalog_settings::{CatalogSettings, ItemKind};
use msh_host::{HOME_CHANGED_EVENT, HomeView, Host};
use serde::Serialize;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tauri::{AppHandle, State, WebviewWindow};

type CmdResult<T> = Result<T, String>;

fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

#[tauri::command]
pub fn app_info() -> msh_core::AppInfo {
    msh_core::app_info()
}

/// File the window should open when it starts: the one passed on the command line
/// (`msh-app.exe house.sh3d`) for the first window, the chosen one for new windows.
#[tauri::command]
pub fn startup_file(window: WebviewWindow, state: State<'_, Arc<Host>>) -> Option<String> {
    if let Some(path) = state.take_pending_open(window.label()) {
        return Some(path.display().to_string());
    }
    if window.label() != "main" {
        return None;
    }
    file_argument(std::env::args().skip(1)).map(|p| p.display().to_string())
}

/// The home file among command line arguments (`msh-app.exe house.sh3d`, also what
/// Windows passes when a `.sh3d` file is opened by double click).
pub fn file_argument(args: impl IntoIterator<Item = String>) -> Option<PathBuf> {
    args.into_iter()
        .find(|a| !a.starts_with('-') && Path::new(a).is_file())
        .map(PathBuf::from)
}

/// The home of the window, if any (used when the frontend starts or reloads).
#[tauri::command]
pub fn current_home(window: WebviewWindow, state: State<'_, Arc<Host>>) -> Option<HomeView> {
    state.current(Some(window.label()))
}

/// Opens a `.sh3d` file or a standalone `Home.xml` in the window.
#[tauri::command]
pub async fn open_home(path: String, window: WebviewWindow, app: AppHandle) -> CmdResult<HomeView> {
    let host = app_state(&app).inner().clone();
    let a = host.clone();
    let label = window.label().to_owned();
    let l = label.clone();
    tauri::async_runtime::spawn_blocking(move || {
        a.execute(Some(&l), "home_open", json!({ "path": path }))
    })
    .await
    .map_err(err)??;
    host.current(Some(&label))
        .ok_or_else(|| "no home open".into())
}

/// Runs a registry command (e.g. `edit_undo`, `home_save`) on the home of the window.
#[tauri::command]
pub async fn execute(
    command: String,
    params: Value,
    window: WebviewWindow,
    host: State<'_, Arc<Host>>,
) -> CmdResult<Value> {
    let host = host.inner().clone();
    let label = window.label().to_owned();
    tauri::async_runtime::spawn_blocking(move || host.execute(Some(&label), &command, params))
        .await
        .map_err(err)?
}

/// File a performance run writes its report to, if the app was started for one
/// (environment variable MSH_PERF_OUT, see scripts/perf.ps1).
#[tauri::command]
pub fn perf_out() -> Option<String> {
    msh_host::perf_on()
        .then(|| std::env::var("MSH_PERF_OUT").ok())
        .flatten()
}

/// Timings of the core for the commands run since the last call (performance run).
#[tauri::command]
pub fn perf_backend() -> Vec<Value> {
    msh_host::take_perf()
}

/// Writes the report of a performance run (also while it runs) and ends the app when done.
#[tauri::command]
pub fn perf_write(text: String, done: bool, app: AppHandle) -> CmdResult<()> {
    let path = std::env::var("MSH_PERF_OUT").map_err(err)?;
    std::fs::write(path, text).map_err(err)?;
    if done {
        app.exit(0);
    }
    Ok(())
}

/// Opens a new window for another home: empty, with the file `path`, or with the
/// recovered home `recovery`.
#[tauri::command]
pub async fn new_window(
    path: Option<String>,
    recovery: Option<String>,
    app: AppHandle,
) -> CmdResult<String> {
    open_window(&app, path.map(PathBuf::from), recovery)
}

/// Opens a new home window, optionally with a file or a recovered home to open.
pub fn open_window(
    app: &AppHandle,
    path: Option<PathBuf>,
    recovery: Option<String>,
) -> CmdResult<String> {
    let state = app_state(app);
    let label = state.new_window_label();
    if let Some(p) = path {
        state.set_pending_open(&label, p);
    }
    if let Some(key) = recovery {
        state.set_pending_recovery(&label, key);
    }
    tauri::WebviewWindowBuilder::new(app, &label, tauri::WebviewUrl::App("index.html".into()))
        .title("My Sweet Home")
        .inner_size(1280.0, 800.0)
        .min_inner_size(640.0, 480.0)
        .drag_and_drop(false)
        .build()
        .map_err(err)?;
    Ok(label)
}

/// Recovered home the window should open when it starts, if any.
#[tauri::command]
pub fn startup_recovery(window: WebviewWindow, state: State<'_, Arc<Host>>) -> Option<String> {
    state.take_pending_recovery(window.label())
}

/// Unsaved homes left by an earlier session (after a crash).
#[tauri::command]
pub fn recovery_list(app: AppHandle) -> Vec<RecoveryInfo> {
    autosave::list(&app)
}

/// Opens a recovered home in the window.
#[tauri::command]
pub async fn recovery_open(
    key: String,
    window: WebviewWindow,
    app: AppHandle,
) -> CmdResult<HomeView> {
    let label = window.label().to_owned();
    let a = app.clone();
    let k = key.clone();
    let doc = tauri::async_runtime::spawn_blocking(move || autosave::open(&a, &k))
        .await
        .map_err(err)??;
    let host = app_state(&app);
    let view = host.install_doc(&label, doc, Some(key));
    let _ = host.send_home(&label, HOME_CHANGED_EVENT, &view);
    Ok(view)
}

/// Deletes recovered homes the user does not want back.
#[tauri::command]
pub fn recovery_discard(keys: Vec<String>, app: AppHandle) {
    for key in keys {
        autosave::remove_recovery(&app, &key);
    }
}

/// Writes the files of an OBJ export: the OBJ at `path`, the MTL and the texture
/// images (base64 PNG) next to it. Returns the written paths.
#[tauri::command]
pub fn write_obj_files(
    path: String,
    obj: String,
    mtl: String,
    textures: std::collections::HashMap<String, String>,
) -> Result<Vec<String>, String> {
    use base64::Engine;
    let obj_path = std::path::PathBuf::from(&path);
    let dir = obj_path
        .parent()
        .map(std::path::Path::to_path_buf)
        .unwrap_or_default();
    let write = |p: &std::path::Path, data: &[u8]| {
        std::fs::write(p, data).map_err(|e| format!("cannot write {}: {e}", p.display()))
    };
    let mut written = Vec::new();
    write(&obj_path, obj.as_bytes())?;
    written.push(obj_path.display().to_string());
    let mtl_path = obj_path.with_extension("mtl");
    write(&mtl_path, mtl.as_bytes())?;
    written.push(mtl_path.display().to_string());
    for (name, data) in textures {
        // Texture names come from the exporter ("texture_N.png"); never leave the folder
        let file = std::path::Path::new(&name)
            .file_name()
            .ok_or_else(|| format!("invalid texture name '{name}'"))?;
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(data)
            .map_err(|e| e.to_string())?;
        let p = dir.join(file);
        write(&p, &bytes)?;
        written.push(p.display().to_string());
    }
    Ok(written)
}

/// Writes an image given as data URL (e.g. a photo) to a file.
#[tauri::command]
pub fn save_image(path: String, data_url: String) -> Result<(), String> {
    use base64::Engine;
    let data = data_url
        .split_once(',')
        .map_or(data_url.as_str(), |(_, b)| b);
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(data)
        .map_err(|e| e.to_string())?;
    std::fs::write(&path, bytes).map_err(|e| format!("cannot write {path}: {e}"))
}

/// Whether a file exists (e.g. an entry of the recent homes).
#[tauri::command]
pub fn file_exists(path: String) -> bool {
    Path::new(&path).is_file()
}

/// Reads a file chosen by the user (e.g. a background image or PDF) as raw bytes.
#[tauri::command]
pub fn read_file(path: String) -> Result<tauri::ipc::Response, String> {
    std::fs::read(&path)
        .map(tauri::ipc::Response::new)
        .map_err(|e| format!("cannot read {path}: {e}"))
}

/// Writes binary data sent as raw request body (e.g. a video) to the file named by the
/// percent-encoded `path` header.
#[tauri::command]
pub fn save_file(request: tauri::ipc::Request<'_>) -> Result<(), String> {
    let tauri::ipc::InvokeBody::Raw(data) = request.body() else {
        return Err("expected binary data".into());
    };
    let header = request
        .headers()
        .get("path")
        .and_then(|v| v.to_str().ok())
        .ok_or("missing path")?;
    let path = percent_encoding::percent_decode_str(header)
        .decode_utf8()
        .map_err(|e| e.to_string())?;
    // Temporary folders (dropped files, converted models) may not exist yet
    if let Some(parent) = std::path::Path::new(path.as_ref()).parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("cannot create {path}: {e}"))?;
    }
    std::fs::write(path.as_ref(), data).map_err(|e| format!("cannot write {path}: {e}"))
}

/// PNG (base64) of the 3D view, rendered by the window that shows it.
#[tauri::command]
pub async fn capture_3d_image(
    window: WebviewWindow,
    app: tauri::AppHandle,
) -> Result<String, String> {
    let image = crate::pipe::capture_3d(&app, Some(window.label()), None).await?;
    image["image_base64"]
        .as_str()
        .map(str::to_owned)
        .ok_or_else(|| "no image".to_string())
}

/// Exports the 3D view as OBJ in a unit, or as glTF binary for a path ending in .glb (from
/// the export dialog); the window showing the 3D view builds and writes the files.
#[tauri::command]
pub async fn export_obj(
    path: String,
    unit: Option<String>,
    window: WebviewWindow,
    app: tauri::AppHandle,
) -> Result<serde_json::Value, String> {
    crate::pipe::export_obj(&app, Some(window.label()), Some(&path), unit.as_deref()).await
}

/// Writes a binary file given as base64 (e.g. a glTF export). Returns the written path.
#[tauri::command]
pub fn write_binary_file(path: String, data: String) -> Result<Vec<String>, String> {
    use base64::Engine;
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(data)
        .map_err(|e| e.to_string())?;
    std::fs::write(&path, bytes).map_err(|e| format!("cannot write {path}: {e}"))?;
    Ok(vec![path])
}

/// Result of a 3D capture requested over the pipe: a PNG data URL or an error.
#[tauri::command]
pub fn capture_result(
    request_id: u64,
    data: Option<String>,
    error: Option<String>,
    state: State<'_, Arc<Host>>,
) {
    let result = match (data, error) {
        (Some(d), _) => Ok(d),
        (None, e) => Err(e.unwrap_or_else(|| "capture failed".into())),
    };
    state.finish_capture(request_id, result);
}

fn app_state(app: &AppHandle) -> tauri::State<'_, Arc<Host>> {
    use tauri::Manager;
    app.state::<Arc<Host>>()
}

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

/// Collects a 3D model with its files for the furniture import preview.
#[tauri::command]
pub async fn model_stage(path: PathBuf, state: State<'_, Arc<Host>>) -> CmdResult<StagedModel> {
    let package = tauri::async_runtime::spawn_blocking(move || {
        msh_core::model_package::collect(&path).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())??;
    let main = package.main.clone();
    let size_cm = package.size_cm;
    let center_cm = package.center_cm;
    let unit_cm = package.unit_cm;
    let files = package.files.iter().map(|(n, _)| n.clone()).collect();
    let id = state.stage_model(package);
    Ok(StagedModel {
        id,
        main,
        size_cm,
        center_cm,
        unit_cm,
        files,
    })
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

/// Loads all furniture and texture catalogs found on this machine.
#[tauri::command]
pub async fn catalog_load(lang: String, state: State<'_, Arc<Host>>) -> CmdResult<CatalogDto> {
    let store = state.libraries();
    tauri::async_runtime::spawn_blocking(move || {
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
            let catalogs = match open_library_cached(path, &lang) {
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
    })
    .await
    .map_err(err)
}

/// Sets the autosave interval (preference of the user) in seconds; 0 turns autosave off.
#[tauri::command]
pub fn set_autosave_interval(seconds: u64) {
    crate::autosave::set_interval(seconds);
}
