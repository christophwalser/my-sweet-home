//! MCP server (Model Context Protocol) on stdin/stdout.
//!
//! The messages (`msh_core::mcp`) are delimited by newlines. Every registry command
//! is offered as a tool; its JSON schema is the tool's input schema.
//!
//! Two backends:
//! - local (default): one document in memory; `home_save` writes it
//! - live (`--live`): every tool call is forwarded to the running app, so the
//!   changes appear in its window; an extra tool `view_3d_image` returns a
//!   screenshot of the app's 3D view

use anyhow::Result;
use msh_core::mcp::{self, Tools, VIEW_3D_TOOL};
use msh_core::{Document, Registry};
use serde_json::{Value, json};
use std::io::{BufRead, Write};
use std::path::PathBuf;

/// Name of the live-only tool for the OBJ export of the 3D view.
const EXPORT_OBJ_TOOL: &str = "export_obj";
/// Name of the live-only tool for photos of the 3D view.
const PHOTO_TOOL: &str = "render_photo";
/// Name of the live-only tool for videos along the camera path.
const VIDEO_TOOL: &str = "render_video";
/// Number of tools that only exist in live mode.
const LIVE_TOOLS: usize = 4;

enum Backend {
    Local(Box<Document>),
    Live(msh_ipc::Client),
}

impl Backend {
    fn execute(&mut self, registry: &Registry, name: &str, args: Value) -> Result<Value, String> {
        match self {
            Backend::Local(doc) => registry.execute(doc, name, args).map_err(|e| e.to_string()),
            Backend::Live(client) => if name == VIEW_3D_TOOL {
                client.call("capture_3d", args)
            } else if name == EXPORT_OBJ_TOOL {
                client.call("export_obj", args)
            } else if name == PHOTO_TOOL {
                client.call("render_photo", args)
            } else if name == VIDEO_TOOL {
                client.call("render_video", args)
            } else {
                client.execute(name, args)
            }
            .map_err(|e| e.to_string()),
        }
    }

    fn is_live(&self) -> bool {
        matches!(self, Backend::Live(_))
    }
}

pub fn serve(registry: &Registry, file: Option<PathBuf>, live: bool) -> Result<()> {
    let backend = if live {
        let mut client = msh_ipc::Client::connect()?;
        if let Some(p) = &file {
            client.execute("home_open", json!({ "path": p }))?;
        }
        Backend::Live(client)
    } else {
        Backend::Local(Box::new(match &file {
            Some(p) if p.exists() => Document::open(p)?,
            Some(p) => {
                let mut d = Document::default();
                d.path = Some(p.clone());
                d
            }
            None => Document::default(),
        }))
    };
    eprintln!(
        "my-sweet-home MCP server ready ({} tools, {})",
        registry.list().len() + if live { LIVE_TOOLS } else { 0 },
        if live {
            "live: controlling the running app"
        } else {
            "local document"
        }
    );

    let mut session = Session { registry, backend };
    let stdin = std::io::stdin();
    let mut stdout = std::io::stdout().lock();
    for line in stdin.lock().lines() {
        let line = line?;
        // Some shells prepend a UTF-8 byte order mark when piping
        let line = line.trim_start_matches('\u{feff}');
        if line.trim().is_empty() {
            continue;
        }
        let response = match serde_json::from_str::<Value>(line) {
            Ok(msg) => mcp::handle(&mut session, &msg),
            Err(e) => Some(mcp::error(
                Value::Null,
                -32700,
                &format!("parse error: {e}"),
            )),
        };
        if let Some(resp) = response {
            writeln!(stdout, "{}", serde_json::to_string(&resp)?)?;
            stdout.flush()?;
        }
    }
    Ok(())
}

/// The commands, and in live mode what only the running app can do.
struct Session<'a> {
    registry: &'a Registry,
    backend: Backend,
}

impl Tools for Session<'_> {
    fn instructions(&self) -> String {
        let mut s = mcp::conventions("home_new (or home_open)");
        if self.backend.is_live() {
            s.push_str(
                "\nLive mode: every change is applied to the home shown in the running My Sweet Home app \
                 and appears in its window immediately. Use view_3d_image to see the 3D view, \
                 render_photo for a photo of it and render_video for a video along the camera path.",
            );
        }
        s
    }

    fn list(&self) -> Vec<Value> {
        let mut tools: Vec<Value> = self.registry.list().iter().map(mcp::tool).collect();
        if self.backend.is_live() {
            tools.push(mcp::view_3d_tool(
                "Returns a screenshot of the 3D view of the running app (aerial view or virtual visit).",
            ));
            tools.push(json!({
                "name": PHOTO_TOOL,
                "description": "Renders a photo of the current 3D view of the running app: \"draft\" (rasterized with sun shadows, seconds), \"good\" or \"best\" (GPU path tracing with soft shadows and indirect light; up to minutes). Returns the image, or writes it to path.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "width": { "type": "integer", "description": "Width in pixels (default 1600)" },
                        "height": { "type": "integer", "description": "Height in pixels (default 1200)" },
                        "quality": { "type": "string", "enum": ["draft", "good", "best"], "description": "Default \"good\"" },
                        "path": { "type": "string", "description": "PNG file to write instead of returning the image" },
                    },
                },
                "annotations": { "readOnlyHint": true },
            }));
            tools.push(json!({
                "name": VIDEO_TOOL,
                "description": "Renders a video (MP4) along the camera path of the home in the running app and writes it to path. Add key points first with camera_path_add (at least two); camera_path_get shows the path, the video settings and the resulting duration. \"draft\" is rasterized (fast), \"good\" and \"best\" are path traced (slow: seconds per frame).",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "path": { "type": "string", "description": "MP4 file to write" },
                        "quality": { "type": "string", "enum": ["draft", "good", "best"], "description": "Default \"draft\"" },
                        "width": { "type": "integer", "description": "Width in pixels (default: video settings of the home)" },
                        "height": { "type": "integer", "description": "Height in pixels (default: from the aspect ratio)" },
                        "frame_rate": { "type": "integer", "description": "Frames per second (default: video settings of the home)" },
                    },
                    "required": ["path"],
                },
                "annotations": { "readOnlyHint": false },
            }));
            tools.push(json!({
                "name": EXPORT_OBJ_TOOL,
                "description": "Exports the walls, rooms and furniture shown in the 3D view of the running app as Wavefront OBJ file with MTL file and textures next to it (cm, y axis up).",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "path": { "type": "string", "description": "OBJ file to write" },
                    },
                    "required": ["path"],
                },
                "annotations": { "readOnlyHint": false },
            }));
        }
        tools
    }

    fn call(&mut self, name: &str, params: Value) -> Result<Value, String> {
        self.backend.execute(self.registry, name, params)
    }
}
