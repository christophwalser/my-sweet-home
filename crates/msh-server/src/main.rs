//! Homes of My Sweet Home in the browser, for one household (see docs/ARCHITECTURE.md).
//!
//! `folders` holds the files, `hub` the open homes and their browsers, `claude` the tools of MCP,
//! `web` HTTP and the WebSocket.

mod claude;
mod folders;
mod hub;
mod pictures;
#[cfg(test)]
mod testing;
mod web;

use clap::Parser;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::net::{IpAddr, SocketAddr};
use std::path::PathBuf;
use std::time::Duration;

#[derive(Parser)]
#[command(
    version,
    about = "Homes of My Sweet Home in the browser",
    long_about = "Homes of My Sweet Home in the browser.\n\n\
        There is no login: run it in the own network only, behind a reverse proxy that \
        speaks HTTPS, and never make it reachable from the internet."
)]
struct Args {
    /// Folder for homes, libraries, backup and recovery copies; created if it is missing
    #[arg(long)]
    data: PathBuf,
    /// Folder of the built user interface
    #[arg(long)]
    web: PathBuf,
    /// Address the browser shows, e.g. https://homes.example.org (can be given several times)
    #[arg(long, required = true)]
    origin: Vec<String>,
    /// Address of a machine that may connect, i.e. the reverse proxy; without it all may
    #[arg(long)]
    client: Vec<IpAddr>,
    #[arg(long, default_value = "127.0.0.1:8480")]
    listen: SocketAddr,
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args = Args::parse();
    let index = std::fs::read(args.web.join("index.html"))
        .map_err(|e| format!("{}: {e}", args.web.join("index.html").display()))?;
    // The page names its scripts by their content, so it changes with every build
    let mut build = DefaultHasher::new();
    index.hash(&mut build);

    let folders =
        folders::Folders::new(&args.data).map_err(|e| format!("{}: {e}", args.data.display()))?;
    msh_catalog::folders::set_data_dir(folders.root().to_owned());
    let times = hub::Times {
        unload: Duration::from_secs(30 * 60),
    };
    let hub = hub::Hub::new(folders, times, format!("{:016x}", build.finish()));
    let config = web::Config {
        web: args.web,
        origins: args
            .origin
            .iter()
            .map(|o| o.trim_end_matches('/').to_ascii_lowercase())
            .collect(),
        clients: args.client,
        ping: Duration::from_secs(30),
        broken,
    };
    tokio::runtime::Runtime::new()?.block_on(async {
        let listener = tokio::net::TcpListener::bind(args.listen).await?;
        println!("http://{}", listener.local_addr()?);
        let every_minute = hub.clone();
        tokio::spawn(async move {
            let mut minute = tokio::time::interval(Duration::from_secs(60));
            loop {
                minute.tick().await;
                let hub = every_minute.clone();
                let _ = tokio::task::spawn_blocking(move || hub.tick()).await;
                if every_minute.is_broken() {
                    broken();
                }
            }
        });
        web::serve(listener, hub, config, stop()).await
    })?;
    Ok(())
}

/// An error in the middle of a command: the open homes cannot be trusted any more. systemd starts
/// the server again, and the browsers come back with the recovery copies.
fn broken() {
    eprintln!("The open homes are damaged by an error, see above. Starting again.");
    std::process::exit(1);
}

/// Ends when the program is asked to stop (Ctrl+C, systemd).
async fn stop() {
    #[cfg(unix)]
    let terminated = async {
        use tokio::signal::unix::{SignalKind, signal};
        match signal(SignalKind::terminate()) {
            Ok(mut terminated) => {
                terminated.recv().await;
            }
            Err(_) => std::future::pending().await,
        }
    };
    #[cfg(not(unix))]
    let terminated = std::future::pending::<()>();
    tokio::select! {
        r = tokio::signal::ctrl_c() => {
            if r.is_err() {
                std::future::pending::<()>().await;
            }
        }
        () = terminated => {}
    }
}
