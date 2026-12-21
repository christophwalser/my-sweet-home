//! Named pipe server for live control by the CLI and the MCP server.
//!
//! Protocol and pipe name are defined in the `msh-ipc` crate; `msh-host` answers the requests.

use msh_host::Host;
use msh_ipc::{PIPE_NAME, Request, Response};
use std::sync::Arc;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::windows::named_pipe::{NamedPipeServer, ServerOptions};

/// Starts the pipe server in the background.
pub fn start(host: Arc<Host>) {
    tauri::async_runtime::spawn(async move {
        if let Err(e) = serve(host).await {
            // Typically another instance of the app already owns the pipe
            eprintln!("live control pipe not available: {e}");
        }
    });
}

async fn serve(host: Arc<Host>) -> std::io::Result<()> {
    let mut server = ServerOptions::new()
        .first_pipe_instance(true)
        .reject_remote_clients(true)
        .create(PIPE_NAME)?;
    loop {
        server.connect().await?;
        let connected = server;
        // Create the next instance before serving, so new clients can connect
        server = ServerOptions::new()
            .reject_remote_clients(true)
            .create(PIPE_NAME)?;
        let host = host.clone();
        tauri::async_runtime::spawn(async move {
            handle_client(host, connected).await;
        });
    }
}

async fn handle_client(host: Arc<Host>, pipe: NamedPipeServer) {
    let (reader, mut writer) = tokio::io::split(pipe);
    let mut lines = BufReader::new(reader).lines();
    while let Ok(Some(line)) = lines.next_line().await {
        let line = line.trim_start_matches('\u{feff}');
        if line.trim().is_empty() {
            continue;
        }
        let response = match serde_json::from_str::<Request>(line) {
            Ok(req) => host.answer(req).await,
            Err(e) => Response::err(0, format!("invalid request: {e}")),
        };
        let Ok(mut text) = serde_json::to_string(&response) else {
            break;
        };
        text.push('\n');
        if writer.write_all(text.as_bytes()).await.is_err() || writer.flush().await.is_err() {
            break;
        }
    }
}
