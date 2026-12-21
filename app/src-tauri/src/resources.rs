//! Resource access for the frontend through the custom `msh` URI scheme.
//!
//! URLs (on Windows the scheme is served as `http://msh.localhost/…`):
//! - `/doc/{docId}/{entry}` – resource inside an opened `.sh3d` file. If the
//!   entry is not part of the file (e.g. example projects that reference the
//!   Sweet Home 3D catalog by class path), the libraries are searched.
//! - `/lib/{libIndex}/{entry}` – resource inside a library file.
//!
//! Relative references inside models (OBJ → MTL → textures) resolve naturally
//! because the URL mirrors the ZIP folder structure.

use msh_host::Host;
use std::path::Path;
use std::sync::Arc;
use tauri::http::{Request, Response, StatusCode};
use tauri::{AppHandle, Manager, Runtime};

/// Handles a request of the `msh` URI scheme.
pub fn handle<R: Runtime>(app: &AppHandle<R>, request: &Request<Vec<u8>>) -> Response<Vec<u8>> {
    let path = percent_decode(request.uri().path());
    let mut parts = path.trim_start_matches('/').splitn(3, '/');
    let (kind, id, entry) = (parts.next(), parts.next(), parts.next());
    let state = app.state::<Arc<Host>>();

    let data = match (kind, id.and_then(|i| i.parse::<usize>().ok()), entry) {
        (Some("doc"), Some(doc_id), Some(entry)) => state
            .doc_content(doc_id as u32, entry)
            .or_else(|| state.libraries().find(entry)),
        (Some("lib"), Some(lib), Some(entry)) => state.libraries().read(lib, entry),
        (Some("stage"), Some(stage), Some(entry)) => state.staged_file(stage as u32, entry),
        _ => None,
    };

    // Resources of a home can change while it is edited; library files do not
    let cache = if kind == Some("doc") {
        "no-cache"
    } else {
        "max-age=3600"
    };
    let builder = Response::builder()
        .header("Access-Control-Allow-Origin", "*")
        .header("Cache-Control", cache);
    match data {
        Some(bytes) => builder
            .status(StatusCode::OK)
            .header("Content-Type", content_type(entry.unwrap_or(""), &bytes))
            .body(bytes),
        None => builder.status(StatusCode::NOT_FOUND).body(Vec::new()),
    }
    .unwrap_or_else(|_| Response::new(Vec::new()))
}

fn content_type(name: &str, data: &[u8]) -> &'static str {
    let ext = Path::new(name)
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase);
    match ext.as_deref() {
        Some("png") => "image/png",
        Some("jpg" | "jpeg") => "image/jpeg",
        Some("gif") => "image/gif",
        Some("bmp") => "image/bmp",
        Some("svg") => "image/svg+xml",
        Some("obj" | "mtl") => "text/plain",
        Some("dae") => "model/vnd.collada+xml",
        _ if data.starts_with(&[0x89, b'P', b'N', b'G']) => "image/png",
        _ if data.starts_with(&[0xFF, 0xD8, 0xFF]) => "image/jpeg",
        _ => "application/octet-stream",
    }
}

fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && let Ok(b) = u8::from_str_radix(&s[i + 1..i + 3], 16)
        {
            out.push(b);
            i += 3;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_percent_escapes() {
        assert_eq!(
            percent_decode("/doc/1/a%20b/%C3%A4.obj"),
            "/doc/1/a b/ä.obj"
        );
        assert_eq!(percent_decode("/plain"), "/plain");
    }
}
