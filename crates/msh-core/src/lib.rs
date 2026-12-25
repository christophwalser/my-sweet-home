//! Core of My Sweet Home.
//!
//! Contains the open [`Document`] with undo/redo and the [`Registry`] of all
//! commands. UI, CLI and MCP server change homes exclusively through these
//! commands, so all of them offer the same functionality.

pub mod access;
pub mod catalog;
pub mod catalog_settings;
pub mod clipboard;
mod commands;
pub mod document;
pub mod mcp;
mod model_formats;
pub mod model_package;
pub mod patch;
pub mod paths;
pub mod registry;
mod texture_formats;

pub use commands::camera_path_len;
pub use document::Document;
pub use registry::{CommandError, CommandResult, CommandSpec, Registry};

use serde::Serialize;

/// Basic application information that every frontend can display.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AppInfo {
    pub name: &'static str,
    pub version: &'static str,
}

/// Returns the name and version of the core.
pub fn app_info() -> AppInfo {
    AppInfo {
        name: "My Sweet Home",
        version: env!("CARGO_PKG_VERSION"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn app_info_has_version() {
        let info = app_info();
        assert_eq!(info.name, "My Sweet Home");
        assert!(!info.version.is_empty());
    }
}
