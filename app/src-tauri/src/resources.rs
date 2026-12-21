//! Models and textures for the frontend through the custom `msh` URI scheme (on Windows served
//! as `http://msh.localhost/…`). The addresses are described in `msh_host`.

use msh_host::Host;
use tauri::http::{Request, Response, StatusCode};

/// Handles a request of the `msh` URI scheme.
pub fn handle(host: &Host, request: &Request<Vec<u8>>) -> Response<Vec<u8>> {
    let builder = Response::builder().header("Access-Control-Allow-Origin", "*");
    match host.resource(request.uri().path()) {
        Some(r) => builder
            .status(StatusCode::OK)
            .header("Cache-Control", r.cache_control)
            .header("Content-Type", r.content_type)
            .body(r.data),
        None => builder
            .status(StatusCode::NOT_FOUND)
            .header("Cache-Control", "no-cache")
            .body(Vec::new()),
    }
    .unwrap_or_else(|_| Response::new(Vec::new()))
}
