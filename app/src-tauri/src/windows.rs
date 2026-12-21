//! The windows of the desktop app, as `msh-host` sees them.

use std::sync::{Arc, OnceLock};
use tauri::{AppHandle, Emitter, Manager};

/// Knows the app once it is set up: the open homes are managed by Tauri from the start, because
/// windows can send events before.
#[derive(Clone, Default)]
pub struct TauriWindows(Arc<OnceLock<AppHandle>>);

impl TauriWindows {
    pub fn set_app(&self, app: AppHandle) {
        let _ = self.0.set(app);
    }

    fn app(&self) -> Result<&AppHandle, String> {
        self.0
            .get()
            .ok_or_else(|| "the app is still starting".into())
    }
}

impl msh_host::Windows for TauriWindows {
    fn is_open(&self, window: &str) -> bool {
        self.app()
            .is_ok_and(|app| app.get_webview_window(window).is_some())
    }

    fn send(&self, window: &str, event: &str, json: String) -> Result<(), String> {
        self.app()?
            .emit_str_to(window, event, json)
            .map_err(|e| e.to_string())
    }

    fn send_all(&self, event: &str, json: String) -> Result<(), String> {
        self.app()?.emit_str(event, json).map_err(|e| e.to_string())
    }
}
