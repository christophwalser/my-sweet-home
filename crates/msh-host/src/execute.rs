//! Running commands on the open homes and telling the windows what changed.

use crate::document::ActiveDoc;
use crate::{CATALOG_CHANGED_EVENT, HOME_CHANGED_EVENT, Host, VIEW3D_PREFIX, home_label};
use msh_core::Document;
use serde::Serialize;
use serde_json::Value;
use std::sync::{Mutex, MutexGuard, PoisonError};

/// Commands after which the windows have to read the catalog again.
const CHANGES_LIBRARIES: [&str; 18] = [
    "library_import",
    "library_remove",
    "library_set_visible",
    "catalog_set_category",
    "texture_import",
    "furniture_import",
    "library_create",
    "library_rename",
    "library_update_item",
    "library_update_items",
    "library_move_items",
    "library_copy_items",
    "library_remove_items",
    "library_add_category",
    "library_set_icon",
    "library_add_from_home",
    "library_undo",
    "library_redo",
];

fn changes_libraries(command: &str) -> bool {
    CHANGES_LIBRARIES.contains(&command)
}

/// What a command works with. On a server, commands of different lanes do not wait for each other:
/// asking the internet or copying large files must not hold up the open homes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lane {
    /// Uses the home
    Home,
    /// Reads or changes only libraries
    Libraries,
    /// Only asks the internet
    Internet,
}

pub fn lane(command: &str) -> Lane {
    match command {
        "online_search" | "online_download" | "location_search" => Lane::Internet,
        "library_add_from_home" => Lane::Home,
        "furniture_import" | "texture_import" | "catalog_set_category" => Lane::Libraries,
        c if c.starts_with("library_") => Lane::Libraries,
        _ => Lane::Home,
    }
}

/// Answer to a command for a home nobody opened.
pub const NOT_OPEN: &str = "the home is not open";

/// Timings of the commands of a performance run (see `perf_on`).
static PERF: Mutex<Vec<Value>> = Mutex::new(Vec::new());

/// A performance run is going on: the app was started with MSH_PERF_OUT (scripts/perf.ps1).
pub fn perf_on() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("MSH_PERF_OUT").is_some_and(|v| !v.is_empty()))
}

fn epoch_ms(t: std::time::SystemTime) -> f64 {
    t.duration_since(std::time::UNIX_EPOCH)
        .map_or(0.0, |d| d.as_secs_f64() * 1000.0)
}

/// The timings recorded since the last call.
pub fn take_perf() -> Vec<Value> {
    PERF.lock()
        .map(|mut log| std::mem::take(&mut *log))
        .unwrap_or_default()
}

impl Host {
    /// Sends an event to a home window and its separate 3D window.
    pub fn send_home<S: Serialize>(
        &self,
        label: &str,
        event: &str,
        payload: &S,
    ) -> Result<(), String> {
        let json = serde_json::to_string(payload).map_err(|e| e.to_string())?;
        self.send_json(label, event, json)
    }

    pub(crate) fn send_json(&self, label: &str, event: &str, json: String) -> Result<(), String> {
        let view3d = format!("{VIEW3D_PREFIX}{label}");
        if !self.windows.is_open(&view3d) {
            return self.windows.send(label, event, json);
        }
        self.windows.send(label, event, json.clone())?;
        self.windows.send(&view3d, event, json)
    }

    /// Executes a registry command on the home of a window (`None`: the focused one),
    /// creating an empty home if the window has none, and notifies that window if the home
    /// changed.
    pub fn execute(
        &self,
        window: Option<&str>,
        name: &str,
        params: Value,
    ) -> Result<Value, String> {
        let label = window.map_or_else(|| self.focused(), home_label);
        self.run(&label, true, None, name, params)
    }

    /// Executes a registry command on an open home shared by browsers. `by`: the browser that
    /// runs it, named in the update all of them get.
    pub fn execute_as(
        &self,
        home: &str,
        by: Option<&str>,
        name: &str,
        params: Value,
    ) -> Result<Value, String> {
        self.run(home, false, by, name, params)
    }

    fn run(
        &self,
        label: &str,
        create: bool,
        by: Option<&str>,
        name: &str,
        params: Value,
    ) -> Result<Value, String> {
        let entered = std::time::SystemTime::now();
        let spec = self
            .registry
            .get(name)
            .ok_or_else(|| format!("unknown command '{name}'"))?;
        if self.shared && lane(name) != Lane::Home {
            return self.run_beside(name, params);
        }
        // `library_add_from_home` changes a library too
        let _changing = (self.shared && changes_libraries(name)).then(|| self.changing_libraries());
        let mut obsolete_recovery = None;
        let run_us;
        let view_started;
        let (result, view) = {
            let mut docs = self.docs.lock().map_err(|e| e.to_string())?;
            if !create && !docs.contains_key(label) {
                return Err(NOT_OPEN.into());
            }
            let active = docs
                .entry(label.to_owned())
                .or_insert_with(|| ActiveDoc::new(self.new_id(), Document::default()));
            // The clipboard is shared by all homes
            active.doc.clipboard = self.clipboard.lock().ok().and_then(|mut c| c.take());
            let started = std::time::Instant::now();
            let result = self.registry.execute(&mut active.doc, name, params);
            run_us = started.elapsed().as_micros();
            if let Ok(mut c) = self.clipboard.lock() {
                *c = active.doc.clipboard.take();
            }
            let result = result.map_err(|e| e.to_string())?;
            if matches!(name, "camera_set" | "viewpoint_go") {
                active.camera_moves = active.camera_moves.wrapping_add(1);
            }
            let replaced = matches!(name, "home_new" | "home_open");
            if replaced {
                active.id = self.new_id();
                // The replaced home's recovery files are no longer needed
                obsolete_recovery = Some(std::mem::replace(
                    &mut active.recovery_key,
                    uuid::Uuid::new_v4().to_string(),
                ));
                active.revision = 0;
                active.autosaved = 0;
            }
            if spec.modifies || matches!(name, "edit_undo" | "edit_redo") {
                active.revision += 1;
            }
            if name == "home_save" {
                obsolete_recovery = Some(active.recovery_key.clone());
                active.autosaved = active.revision;
            }
            let changed = replaced
                || spec.modifies
                || matches!(name, "edit_undo" | "edit_redo" | "home_save");
            view_started = std::time::Instant::now();
            // The next command may start, but its update waits until this one was sent
            let update = changed.then(|| (active.update(by), self.sending()));
            (result, update)
        };
        let view_us = view_started.elapsed().as_micros();
        if let Some((view, sending)) = view {
            let emit_started = std::time::Instant::now();
            // Serialized once for all windows of the home
            let sent = serde_json::to_string(&view)
                .map_err(|e| e.to_string())
                .and_then(|json| {
                    let bytes = json.len();
                    self.send_json(label, HOME_CHANGED_EVENT, json)?;
                    Ok(bytes)
                });
            drop(sending);
            let emit_us = emit_started.elapsed().as_micros();
            let end_ms = epoch_ms(std::time::SystemTime::now());
            if perf_on()
                && let Ok(mut log) = PERF.lock()
            {
                log.push(serde_json::json!({
                    "command": name,
                    "emitted": sent.as_ref().err(),
                    // Wall clock, to place the core between the times of the window
                    "start_ms": epoch_ms(entered),
                    "end_ms": end_ms,
                    "run_us": run_us,
                    "view_us": view_us,
                    "emit_us": emit_us,
                    "bytes": sent.as_ref().ok(),
                }));
            }
        }
        if let Some(key) = obsolete_recovery {
            self.remove_copy(&key);
        }
        self.catalog_changed_by(name);
        Ok(result)
    }

    /// Runs a command that does not use the home, while others work on the homes. Changes of
    /// libraries still come one after another.
    fn run_beside(&self, name: &str, params: Value) -> Result<Value, String> {
        let result = {
            let _changing = changes_libraries(name).then(|| self.changing_libraries());
            self.registry
                .execute(&mut Document::default(), name, params)
                .map_err(|e| e.to_string())?
        };
        self.catalog_changed_by(name);
        Ok(result)
    }

    /// Library commands of a shared host wait while this is held.
    pub fn changing_libraries(&self) -> MutexGuard<'_, ()> {
        self.changing_libraries
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    fn catalog_changed_by(&self, command: &str) {
        if changes_libraries(command) {
            self.reload_libraries();
            let _ = self.windows.send_all(CATALOG_CHANGED_EVENT, "null".into());
        }
    }
}
