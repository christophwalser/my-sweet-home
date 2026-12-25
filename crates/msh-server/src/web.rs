//! HTTP and WebSocket of the server.
//!
//! There is no login: the server is for the own network behind a reverse proxy. What protects
//! it are the machines that may connect (`clients`), the name it is called by (`Host`, so a
//! foreign name cannot be pointed at it) and the page that asks (`Origin`, so a foreign page in
//! the same browser cannot change anything). `/mcp` is for programs, which have no page; one that
//! names a foreign page is refused there too.

use crate::claude::Claude;
use crate::folders::{Conflict, Error};
use crate::hub::Hub;
use crate::pictures;
use axum::body::Body;
use axum::extract::ws::{
    Message, Utf8Bytes, WebSocket, WebSocketUpgrade, rejection::WebSocketUpgradeRejection,
};
use axum::extract::{ConnectInfo, DefaultBodyLimit, Json, Path as UrlPath, Query, Request, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode, Uri, header};
use axum::middleware::{self, Next};
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post, put};
use axum::{Router, ServiceExt};
use futures_util::{SinkExt, StreamExt, TryStreamExt};
use msh_core::access::Access;
use msh_core::mcp;
use msh_host::Lane;
use msh_host::Resource;
use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, utf8_percent_encode};
use serde::Deserialize;
use serde_json::{Value, json};
use std::convert::Infallible;
use std::net::{IpAddr, SocketAddr};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};
use tokio::io::AsyncWriteExt;
use tokio::net::TcpListener;
use tokio::sync::Semaphore;
use tower_http::compression::CompressionLayer;
use tower_http::services::{ServeDir, ServeFile};

const FOR_EVER: HeaderValue = HeaderValue::from_static("public, max-age=31536000, immutable");
const CHECK_AGAIN: HeaderValue = HeaderValue::from_static("no-cache");
const NEVER: HeaderValue = HeaderValue::from_static("no-store");
/// Commands of a browser that wait for the one that runs.
const WAITING_COMMANDS: usize = 64;
/// Searches and downloads of one browser at the same time.
const AT_ONCE_ONLINE: usize = 4;
/// Photos for the plan are sent as part of a command.
const MAX_MESSAGE: usize = 96 * 1024 * 1024;
/// Pictures made smaller at the same time.
static PICTURES: Semaphore = Semaphore::const_new(2);
const MAX_UPLOAD: u64 = 2 * 1024 * 1024 * 1024;

pub struct Config {
    /// The built user interface
    pub web: PathBuf,
    /// Addresses of the page as the browser shows them, e.g. `https://homes.example.org`
    pub origins: Vec<String>,
    /// Machines that may connect besides this one (the reverse proxy); empty: all
    pub clients: Vec<IpAddr>,
    /// How often an idle connection is kept alive (proxies close it after a while)
    pub ping: Duration,
    /// Called when the open homes cannot be used any more; ends the program
    pub broken: fn(),
}

#[derive(Clone)]
struct App {
    hub: Arc<Hub>,
    config: Arc<Config>,
}

pub fn router(hub: Arc<Hub>, config: Config) -> Router {
    let index = ServeFile::new(config.web.join("index.html"));
    let page = Router::new()
        .route_service("/home/{name}", index)
        .fallback_service(ServeDir::new(&config.web))
        .layer(middleware::from_fn(cache_files));
    let app = App {
        hub,
        config: Arc::new(config),
    };
    Router::new()
        .route("/api/health", get(health))
        .route("/api/homes", get(list).post(create))
        .route("/api/homes/{name}", get(view).delete(delete))
        .route("/api/homes/{name}/rename", post(rename))
        .route("/api/homes/{name}/duplicate", post(duplicate))
        .route("/api/homes/{name}/save", post(save))
        .route("/api/homes/{name}/discard", post(discard))
        .route("/api/homes/{name}/save-as", post(save_as))
        .route("/api/catalog", get(catalog))
        .route("/api/stage", post(stage))
        .route("/api/uploads/{name}", put(upload_file))
        .route("/res/{kind}/{key}/{*entry}", get(resource))
        .route("/small/{kind}/{key}/{*entry}", get(small_resource))
        .merge(page)
        .layer(CompressionLayer::new())
        // Homes are compressed already
        .route("/api/homes/{name}/file", put(upload).get(download))
        .route("/ws", get(websocket))
        .route(
            "/mcp",
            post(talk_to_claude).layer(DefaultBodyLimit::max(MAX_MESSAGE)),
        )
        .layer(middleware::from_fn_with_state(app.clone(), known))
        .with_state(app)
}

/// Serves until `stop`; unsaved changes are kept then.
pub async fn serve(
    listener: TcpListener,
    hub: Arc<Hub>,
    config: Config,
    stop: impl Future<Output = ()> + Send + 'static,
) -> std::io::Result<()> {
    let app = router(hub.clone(), config);
    let (stopping, stopped) = tokio::sync::oneshot::channel::<()>();
    let closing = hub.clone();
    let server = axum::serve(
        listener,
        ServiceExt::<Request>::into_make_service_with_connect_info::<SocketAddr>(app),
    )
    .with_graceful_shutdown(async move {
        stop.await;
        // Connections of browsers would never end by themselves
        let _ = tokio::task::spawn_blocking(move || closing.shut_down()).await;
        drop(stopping);
    });
    let result = tokio::select! {
        r = async { server.await } => r,
        // Requests that hang do not stop the machine from shutting down
        () = async {
            let _ = stopped.await;
            tokio::time::sleep(Duration::from_secs(5)).await;
        } => Ok(()),
    };
    // What requests changed in between
    let _ = tokio::task::spawn_blocking(move || hub.shut_down()).await;
    result
}

/// The machine without its port, in lower case.
fn host_of(authority: &str) -> String {
    let host = match authority.strip_prefix('[') {
        Some(v6) => v6.split(']').next().unwrap_or(""),
        None => authority.split(':').next().unwrap_or(""),
    };
    host.to_ascii_lowercase()
}

/// Why a request of another machine, name or page is refused.
fn refusal(config: &Config, request: &Request) -> Option<&'static str> {
    let peer = request.extensions().get::<ConnectInfo<SocketAddr>>();
    let peer = peer.map(|p| p.0.ip().to_canonical());
    if !config.clients.is_empty()
        && !peer.is_some_and(|p| p.is_loopback() || config.clients.contains(&p))
    {
        return Some("this machine may not connect (see --client)");
    }
    let text = |name| request.headers().get(name).and_then(|v| v.to_str().ok());
    let host = host_of(text(header::HOST).unwrap_or_default());
    let known_host = matches!(host.as_str(), "localhost" | "127.0.0.1" | "::1")
        || config.origins.iter().any(|o| {
            let authority = o.split_once("://").map_or(o.as_str(), |(_, a)| a);
            host_of(authority) == host
        });
    if !known_host {
        return Some("the server is not known by this name (see --origin)");
    }
    let path = request.uri().path();
    let changes = !request.method().is_safe() || path == "/ws";
    let own_page = match request.headers().get(header::ORIGIN) {
        // Browsers always name the page here, so this is a program
        None => path == "/mcp",
        Some(o) => config.origins.iter().any(|a| a.as_bytes() == o.as_bytes()),
    };
    if changes && !own_page {
        return Some("this page may not change anything (see --origin)");
    }
    None
}

async fn known(State(app): State<App>, request: Request, next: Next) -> Response {
    if let Some(why) = refusal(&app.config, &request) {
        return (StatusCode::FORBIDDEN, why).into_response();
    }
    let mut response = next.run(request).await;
    let headers = response.headers_mut();
    let nosniff = HeaderValue::from_static("nosniff");
    headers.insert(header::X_CONTENT_TYPE_OPTIONS, nosniff);
    let deny = HeaderValue::from_static("DENY");
    headers.insert(header::X_FRAME_OPTIONS, deny);
    response
}

/// The names of the assets change with their content; the page itself is checked each time.
async fn cache_files(request: Request, next: Next) -> Response {
    let asset = request.uri().path().starts_with("/assets/");
    let mut response = next.run(request).await;
    let keep = asset && response.status().is_success();
    let value = if keep { FOR_EVER } else { CHECK_AGAIN };
    response.headers_mut().insert(header::CACHE_CONTROL, value);
    response
}

impl Error {
    /// Word for the pages.
    fn code(&self) -> &'static str {
        match self {
            Self::Name => "name",
            Self::Missing => "missing",
            Self::Exists => "exists",
            Self::Unreadable(_) => "unreadable",
            Self::Gone => "gone",
            Self::Model(_) => "model",
            Self::Io(_) => "io",
        }
    }
}

impl IntoResponse for Error {
    fn into_response(self) -> Response {
        let status = match self {
            Self::Name => StatusCode::BAD_REQUEST,
            Self::Missing | Self::Gone => StatusCode::NOT_FOUND,
            Self::Exists => StatusCode::CONFLICT,
            Self::Unreadable(_) | Self::Model(_) => StatusCode::UNPROCESSABLE_ENTITY,
            Self::Io(_) => StatusCode::INTERNAL_SERVER_ERROR,
        };
        let body = json!({ "error": self.to_string(), "code": self.code() });
        (status, [(header::CACHE_CONTROL, NEVER)], Json(body)).into_response()
    }
}

/// Runs work of the hub (files, large homes) beside the network.
async fn work<T: Send + 'static>(
    app: &App,
    f: impl FnOnce(&Hub) -> Result<T, Error> + Send + 'static,
) -> Result<T, Error> {
    let hub = app.hub.clone();
    let done = tokio::task::spawn_blocking(move || f(&hub)).await;
    if app.hub.is_broken() {
        (app.config.broken)();
    }
    done.map_err(|e| Error::Io(e.to_string()))?
}

/// An answer that is JSON text already.
fn json_text(text: String) -> Response {
    let json = HeaderValue::from_static("application/json");
    let headers = [(header::CONTENT_TYPE, json), (header::CACHE_CONTROL, NEVER)];
    (headers, text).into_response()
}

fn name_of(name: &str) -> Response {
    json_text(json!({ "name": name }).to_string())
}

async fn health(State(app): State<App>) -> Response {
    let version = msh_core::app_info().version;
    json_text(json!({ "version": version, "build": app.hub.build() }).to_string())
}

async fn list(State(app): State<App>) -> Result<Response, Error> {
    let homes = work(&app, |hub| hub.list()).await?;
    Ok(json_text(json!(homes).to_string()))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct NewHome {
    name: String,
    wall_height: f32,
}

async fn create(State(app): State<App>, Json(new): Json<NewHome>) -> Result<Response, Error> {
    let name = new.name.clone();
    work(&app, move |hub| hub.create(&new.name, new.wall_height)).await?;
    Ok((StatusCode::CREATED, name_of(&name)).into_response())
}

async fn view(State(app): State<App>, UrlPath(name): UrlPath<String>) -> Result<Response, Error> {
    work(&app, move |hub| hub.view(&name)).await.map(json_text)
}

async fn delete(
    State(app): State<App>,
    UrlPath(name): UrlPath<String>,
) -> Result<StatusCode, Error> {
    work(&app, move |hub| hub.delete(&name)).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
struct Rename {
    to: String,
}

async fn rename(
    State(app): State<App>,
    UrlPath(name): UrlPath<String>,
    Json(Rename { to }): Json<Rename>,
) -> Result<Response, Error> {
    let answer = name_of(&to);
    work(&app, move |hub| hub.rename(&name, &to)).await?;
    Ok(answer)
}

async fn duplicate(
    State(app): State<App>,
    UrlPath(name): UrlPath<String>,
) -> Result<Response, Error> {
    let copy = work(&app, move |hub| hub.duplicate(&name)).await?;
    Ok(name_of(&copy))
}

async fn save(State(app): State<App>, UrlPath(name): UrlPath<String>) -> Result<Response, Error> {
    let answer = name_of(&name);
    work(&app, move |hub| hub.save(&name)).await?;
    Ok(answer)
}

async fn discard(
    State(app): State<App>,
    UrlPath(name): UrlPath<String>,
) -> Result<Response, Error> {
    let answer = name_of(&name);
    work(&app, move |hub| hub.discard(&name)).await?;
    Ok(answer)
}

#[derive(Deserialize)]
struct SaveAs {
    client: String,
    to: String,
    conflict: Conflict,
}

async fn save_as(State(app): State<App>, Json(to): Json<SaveAs>) -> Result<Response, Error> {
    let name = work(&app, move |hub| {
        hub.save_as(&to.client, &to.to, to.conflict)
    })
    .await?;
    Ok(name_of(&name))
}

#[derive(Deserialize)]
struct Upload {
    conflict: Conflict,
}

async fn upload(
    State(app): State<App>,
    UrlPath(name): UrlPath<String>,
    Query(Upload { conflict }): Query<Upload>,
    body: Body,
) -> Result<Response, Error> {
    crate::folders::check_name(&name)?;
    let file = work(&app, |hub| hub.folders().new_upload()).await?;
    if let Err(e) = receive(&file, body).await {
        app.hub.folders().drop_upload(&file);
        return Err(e.into());
    }
    let name = work(&app, move |hub| hub.upload(&file, &name, conflict)).await?;
    Ok(name_of(&name))
}

#[derive(Deserialize)]
struct FileUpload {
    /// Folder of a file uploaded before
    with: Option<String>,
}

/// A file for an import. The answer is the path the commands take.
async fn upload_file(
    State(app): State<App>,
    UrlPath(name): UrlPath<String>,
    Query(FileUpload { with }): Query<FileUpload>,
    body: Body,
) -> Result<Response, Error> {
    let place = move |hub: &Hub| hub.folders().new_file_upload(&name, with.as_deref());
    let (file, shown) = work(&app, place).await?;
    if let Err(e) = receive(&file, body).await {
        let _ = tokio::fs::remove_file(&file).await;
        return Err(e.into());
    }
    Ok((
        StatusCode::CREATED,
        json_text(json!({ "path": shown }).to_string()),
    )
        .into_response())
}

#[derive(Deserialize)]
struct Stage {
    path: String,
}

async fn stage(
    State(app): State<App>,
    Json(Stage { path }): Json<Stage>,
) -> Result<Response, Error> {
    work(&app, move |hub| hub.stage(&path)).await.map(json_text)
}

async fn receive(file: &std::path::Path, body: Body) -> std::io::Result<()> {
    let mut file = tokio::io::BufWriter::new(tokio::fs::File::create(file).await?);
    let mut parts = body.into_data_stream();
    let mut size = 0;
    while let Some(part) = parts.next().await {
        let part = part.map_err(std::io::Error::other)?;
        size += part.len() as u64;
        if size > MAX_UPLOAD {
            return Err(std::io::Error::other("the file is too large"));
        }
        file.write_all(&part).await?;
    }
    file.flush().await
}

async fn download(
    State(app): State<App>,
    UrlPath(name): UrlPath<String>,
    request: Request,
) -> Result<Response, Error> {
    /// What may stand unencoded in `filename*`
    const PLAIN: &AsciiSet = &NON_ALPHANUMERIC.remove(b'-').remove(b'.').remove(b'_');
    let encoded = utf8_percent_encode(&name, PLAIN).to_string();
    let file = work(&app, move |hub| hub.folders().file(&name)).await?;
    let mut response = ServeFile::new(file)
        .try_call(request)
        .await?
        .into_response();
    let disposition =
        format!("attachment; filename=\"home.sh3d\"; filename*=UTF-8''{encoded}.sh3d");
    if let Ok(value) = HeaderValue::from_str(&disposition) {
        response
            .headers_mut()
            .insert(header::CONTENT_DISPOSITION, value);
    }
    response.headers_mut().insert(header::CACHE_CONTROL, NEVER);
    Ok(response)
}

#[derive(Deserialize)]
struct Language {
    lang: String,
}

async fn catalog(
    State(app): State<App>,
    Query(Language { lang }): Query<Language>,
) -> Result<Response, Error> {
    work(&app, move |hub| hub.catalog(&lang))
        .await
        .map(json_text)
}

/// `/res/doc/…`, `/res/lib/…` and `/res/stage/…`, see `msh_host::Host::resource`.
async fn resource(State(app): State<App>, uri: Uri) -> Response {
    resource_answer(find_resource(&app, "/res", uri).await)
}

/// The same as `/res/…` with smaller pictures, for the viewer.
async fn small_resource(State(app): State<App>, uri: Uri) -> Response {
    let mut found = find_resource(&app, "/small", uri).await;
    if let Some(r) = found
        .as_mut()
        .filter(|r| pictures::picture(&r.data).is_some())
    {
        let data = std::mem::take(&mut r.data);
        // Not through `work`: a picture that cannot be handled is no reason to stop
        let made = in_turn(&PICTURES, move || {
            let small = std::panic::catch_unwind(|| pictures::small(&data));
            (small.ok().flatten(), data)
        })
        .await;
        match made {
            Ok((Some(small), _)) => {
                r.data = small.data;
                r.content_type = small.content_type;
            }
            Ok((None, data)) => r.data = data,
            Err(_) => found = None,
        }
    }
    resource_answer(found)
}

/// Runs heavy work, as much at once as there are `turns`: a page asks for many pictures, and they
/// must not fill the memory. Work that nobody waits for any more keeps its turn until it is done.
async fn in_turn<T: Send + 'static>(
    turns: &'static Semaphore,
    work: impl FnOnce() -> T + Send + 'static,
) -> Result<T, tokio::task::JoinError> {
    let turn = turns.acquire().await;
    tokio::task::spawn_blocking(move || {
        let _turn = turn;
        work()
    })
    .await
}

async fn find_resource(app: &App, prefix: &'static str, uri: Uri) -> Option<Resource> {
    let found = work(app, move |hub| {
        let path = uri.path().strip_prefix(prefix).unwrap_or_default();
        let kinds = ["/doc/", "/lib/", "/stage/"];
        let public = kinds.iter().any(|k| path.starts_with(k));
        Ok(public.then(|| hub.resource(path)).flatten())
    });
    found.await.ok().flatten()
}

fn resource_answer(found: Option<Resource>) -> Response {
    let Some(r) = found else {
        return (
            StatusCode::NOT_FOUND,
            [(header::CACHE_CONTROL, CHECK_AGAIN)],
        )
            .into_response();
    };
    let cache = if r.cache_control.contains("immutable") {
        FOR_EVER
    } else {
        CHECK_AGAIN
    };
    // Files of a home come from anywhere; opened as a page they must not act as this one
    let sandbox = "sandbox; default-src 'none'; style-src 'unsafe-inline'";
    let headers = [
        (
            header::CONTENT_TYPE,
            HeaderValue::from_static(r.content_type),
        ),
        (header::CACHE_CONTROL, cache),
        (
            header::CONTENT_SECURITY_POLICY,
            HeaderValue::from_static(sandbox),
        ),
    ];
    (headers, r.data).into_response()
}

/// A message of MCP (protocol 2025-11-25, "Streamable HTTP", without sessions).
async fn talk_to_claude(
    State(app): State<App>,
    headers: HeaderMap,
    Json(message): Json<Value>,
) -> Response {
    let version = headers.get("mcp-protocol-version");
    if version.is_some_and(|v| !mcp::VERSIONS.iter().any(|known| v == known)) {
        let known = mcp::VERSIONS.join(", ");
        let why = format!("this version of MCP is not known here (known: {known})");
        return (StatusCode::BAD_REQUEST, why).into_response();
    }
    if !message.is_object() {
        return (StatusCode::BAD_REQUEST, "not a single message").into_response();
    }
    let Some(id) = message.get("id").cloned() else {
        return StatusCode::ACCEPTED.into_response();
    };
    let runs_a_tool = message["method"] == "tools/call";
    let mut claude = Claude {
        hub: app.hub.clone(),
        origin: app.config.origins.first().cloned().unwrap_or_default(),
    };
    let answer = async move {
        let answer = work(&app, move |_| Ok(mcp::handle(&mut claude, &message))).await;
        match answer {
            Ok(answer) => answer.unwrap_or_default(),
            Err(e) => mcp::error(id, -32603, &e.to_string()),
        }
    };
    if !runs_a_tool {
        return json_text(answer.await.to_string());
    }
    // The work goes on when nobody waits for the answer any more
    let running = tokio::spawn(answer);
    let event = futures_util::stream::once(async move {
        let answer = running.await.unwrap_or_default();
        Ok::<_, Infallible>(Event::default().event("message").data(answer.to_string()))
    });
    // Clients wait a minute for the start of an answer, so it starts before the work is done
    let alive = KeepAlive::new().interval(Duration::from_secs(15));
    let now = [("x-accel-buffering", HeaderValue::from_static("no"))];
    (now, Sse::new(event).keep_alive(alive)).into_response()
}

#[derive(Deserialize)]
struct Enter {
    home: String,
    role: Role,
}

#[derive(Deserialize, Clone, Copy)]
#[serde(rename_all = "lowercase")]
enum Role {
    Editor,
    Viewer,
}

async fn websocket(
    State(app): State<App>,
    Query(enter): Query<Enter>,
    upgrade: Result<WebSocketUpgrade, WebSocketUpgradeRejection>,
) -> Response {
    match upgrade {
        Ok(upgrade) => upgrade
            .max_message_size(MAX_MESSAGE)
            .max_frame_size(MAX_MESSAGE)
            .on_upgrade(move |socket| talk(app, enter, socket)),
        Err(e) => e.into_response(),
    }
}

async fn talk(app: App, enter: Enter, mut socket: WebSocket) {
    let role = match enter.role {
        Role::Editor => Access::Editor,
        Role::Viewer => Access::Viewer,
    };
    let mut browser = match work(&app, move |hub| hub.enter(&enter.home, role)).await {
        Ok(browser) => browser,
        Err(e) => {
            // A page cannot read the status of a refused connection
            let payload = json!({ "reason": e.code(), "error": e.to_string() });
            let gone = json!({ "event": "home-gone", "payload": payload });
            let _ = socket.send(Message::text(gone.to_string())).await;
            return;
        }
    };
    let client = browser.id.clone();
    let heard = Mutex::new(Instant::now());
    let hear = || heard.lock().unwrap_or_else(PoisonError::into_inner);
    let (mut sender, mut receiver) = socket.split();
    let failed = tokio::sync::Notify::new();
    // Commands run beside the reading: a ping does not wait for a slow one. Those for the home run
    // one after another, those for the libraries too, and neither waits for the other
    let run = async |waiting: tokio::sync::mpsc::Receiver<Utf8Bytes>, at_once: usize| {
        let waiting = futures_util::stream::unfold(waiting, async |mut waiting| {
            waiting.recv().await.map(|text| (Ok(text), waiting))
        });
        let answered = waiting.try_for_each_concurrent(at_once, |text| {
            let client = client.clone();
            work(&app, move |hub| {
                hub.answer(&client, &text);
                Ok(())
            })
        });
        if answered.await.is_err() {
            // The page must not wait for the answer: it hears that the connection ended
            failed.notify_one();
        }
    };
    let (for_home, home) = tokio::sync::mpsc::channel(WAITING_COMMANDS);
    let (for_libraries, libraries) = tokio::sync::mpsc::channel(WAITING_COMMANDS);
    let (for_internet, internet) = tokio::sync::mpsc::channel(WAITING_COMMANDS);
    // Owns the queues: when it is over, the others end after the commands that are waiting. What
    // was sent before the page was closed still runs
    let (hub, me, heard_now) = (&app.hub, &client, &hear);
    let read = async move {
        while let Some(Ok(message)) = receiver.next().await {
            *heard_now() = Instant::now();
            match message {
                Message::Text(text) => {
                    if hub.answer_ping(me, &text) {
                        continue;
                    }
                    let queue = match hub.lane(&text) {
                        Lane::Home => &for_home,
                        Lane::Libraries => &for_libraries,
                        Lane::Internet => &for_internet,
                    };
                    if queue.send(text).await.is_err() {
                        return;
                    }
                }
                Message::Close(_) => return,
                _ => {}
            }
        }
    };
    let write = async {
        let mut ping = tokio::time::interval(app.config.ping);
        ping.reset();
        loop {
            let message = tokio::select! {
                _ = ping.tick() => {
                    // Nobody is there any more, though the connection was never closed
                    if hear().elapsed() > app.config.ping * 3 {
                        return;
                    }
                    Message::Ping(Vec::new().into())
                }
                message = browser.messages.recv() => match message {
                    Some(text) => Message::text(&*text),
                    // Deleted, too slow, or the server stops
                    None => return,
                }
            };
            if sender.send(message).await.is_err() {
                return;
            }
        }
    };
    let talk = async {
        tokio::select! {
            () = read => {}
            () = write => {}
            () = failed.notified() => {}
        }
    };
    let changes = async { tokio::join!(talk, run(home, 1), run(libraries, 1)) };
    // Nobody needs the answers of the internet once the page is closed
    let online = async {
        run(internet, AT_ONCE_ONLINE).await;
        std::future::pending::<()>().await;
    };
    tokio::select! {
        _ = changes => {}
        () = online => {}
    }
    let _ = work(&app, move |hub| {
        hub.leave(&client);
        Ok(())
    })
    .await;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{Data, hub, walls};
    use axum::body::to_bytes;
    use axum::http::Method;
    use tokio::task::JoinHandle;
    use tokio_tungstenite::tungstenite::client::IntoClientRequest;
    use tokio_tungstenite::{connect_async, tungstenite};
    use tower::ServiceExt;

    type Socket = tokio_tungstenite::WebSocketStream<
        tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>,
    >;

    const PAGE: &str = "<!doctype html>";
    const SPECIAL: &str = "Müller & Söhne 100% #2";

    fn config(data: &Data) -> Config {
        let web = data.0.join("web");
        std::fs::create_dir_all(web.join("assets")).unwrap();
        std::fs::write(web.join("index.html"), PAGE).unwrap();
        std::fs::write(web.join("sw.js"), "2").unwrap();
        std::fs::write(web.join("assets/a.js"), "1").unwrap();
        Config {
            web,
            origins: vec!["https://homes.test".into()],
            clients: Vec::new(),
            ping: Duration::from_secs(30),
            broken: || panic!("the server is broken"),
        }
    }

    /// A server with the empty home "Haus".
    fn server() -> (Data, Arc<Hub>, Router) {
        let (data, hub) = hub();
        let router = router(hub.clone(), config(&data));
        (data, hub, router)
    }

    fn encoded(name: &str) -> String {
        percent_encoding::utf8_percent_encode(name, percent_encoding::NON_ALPHANUMERIC).to_string()
    }

    fn request(method: Method, uri: &str) -> axum::http::request::Builder {
        let peer: SocketAddr = "127.0.0.1:5000".parse().unwrap();
        Request::builder()
            .method(method)
            .uri(uri)
            .header("host", "homes.test")
            .extension(ConnectInfo(peer))
    }

    async fn call(app: &Router, request: axum::http::request::Builder, body: Vec<u8>) -> Response {
        let request = request.body(Body::from(body)).unwrap();
        app.clone().oneshot(request).await.unwrap()
    }

    async fn get(app: &Router, uri: &str) -> Response {
        call(app, request(Method::GET, uri), Vec::new()).await
    }

    /// A change by the own page.
    async fn change(app: &Router, method: Method, uri: &str, body: Value) -> Response {
        let request = request(method, uri)
            .header("origin", "https://homes.test")
            .header("content-type", "application/json");
        call(app, request, body.to_string().into_bytes()).await
    }

    async fn upload(app: &Router, name: &str, conflict: &str, body: Vec<u8>) -> Response {
        let uri = format!("/api/homes/{}/file?conflict={conflict}", encoded(name));
        let request = request(Method::PUT, &uri).header("origin", "https://homes.test");
        call(app, request, body).await
    }

    fn header<'a>(r: &'a Response, name: &str) -> &'a str {
        r.headers().get(name).map_or("", |v| v.to_str().unwrap())
    }

    async fn bytes(r: Response) -> Vec<u8> {
        to_bytes(r.into_body(), usize::MAX).await.unwrap().to_vec()
    }

    async fn json(r: Response) -> Value {
        serde_json::from_slice(&bytes(r).await).unwrap_or_default()
    }

    /// Serves on a real port; dropping the sender stops the server.
    async fn start(
        hub: Arc<Hub>,
        config: Config,
    ) -> (String, tokio::sync::oneshot::Sender<()>, JoinHandle<()>) {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap().to_string();
        let (stop, stopped) = tokio::sync::oneshot::channel();
        let running = tokio::spawn(async move {
            let stop = async {
                let _ = stopped.await;
            };
            serve(listener, hub, config, stop).await.unwrap();
        });
        (address, stop, running)
    }

    async fn connect(
        address: &str,
        home: &str,
        origin: Option<&str>,
    ) -> Result<Socket, tungstenite::Error> {
        let uri = format!("ws://{address}/ws?home={}&role=editor", encoded(home));
        let mut request = uri.into_client_request().unwrap();
        if let Some(o) = origin {
            request.headers_mut().insert("origin", o.parse().unwrap());
        }
        connect_async(request).await.map(|(s, _)| s)
    }

    async fn open(address: &str, home: &str) -> Socket {
        connect(address, home, Some("https://homes.test"))
            .await
            .unwrap()
    }

    async fn next(s: &mut Socket) -> Option<tungstenite::Message> {
        let next = tokio::time::timeout(Duration::from_secs(20), s.next());
        next.await.expect("no message").and_then(Result::ok)
    }

    async fn receive(s: &mut Socket) -> Value {
        let message = next(s).await.unwrap();
        serde_json::from_str(message.to_text().unwrap()).unwrap()
    }

    async fn execute(s: &mut Socket, id: u32, command: &str, params: Value) {
        let text = json!({ "id": id, "execute": { "command": command, "params": params } });
        s.send(tungstenite::Message::text(text.to_string()))
            .await
            .unwrap();
    }

    fn wall() -> Value {
        json!({ "x_start": 0, "y_start": 0, "x_end": 300, "y_end": 0 })
    }

    fn refused<T>(result: Result<T, tungstenite::Error>) -> u16 {
        match result {
            Err(tungstenite::Error::Http(r)) => r.status().as_u16(),
            Err(e) => panic!("{e}"),
            Ok(_) => 101,
        }
    }

    #[tokio::test]
    async fn a_foreign_host_is_refused() {
        let (_data, _hub, app) = server();
        for (host, status) in [
            ("evil.test", 403),
            ("homes.test.evil.test", 403),
            ("homes.test", 200),
            ("HOMES.test:443", 200),
            ("127.0.0.1:8480", 200),
            ("localhost", 200),
            ("[::1]:8480", 200),
        ] {
            let request = Request::get("/api/homes")
                .header("host", host)
                .extension(ConnectInfo::<SocketAddr>("127.0.0.1:1".parse().unwrap()));
            let r = call(&app, request, Vec::new()).await;
            assert_eq!(r.status(), status, "{host}");
        }
    }

    #[tokio::test]
    async fn a_foreign_origin_cannot_change_or_connect() {
        let (data, hub, app) = server();
        for (method, uri) in [
            (Method::POST, "/api/homes"),
            (Method::POST, "/api/homes/Haus/rename"),
            (Method::PUT, "/api/homes/Haus/file?conflict=replace"),
            (Method::DELETE, "/api/homes/Haus"),
        ] {
            for origin in [Some("https://evil.test"), Some("null"), None] {
                let mut request =
                    request(method.clone(), uri).header("content-type", "application/json");
                if let Some(o) = origin {
                    request = request.header("origin", o);
                }
                let r = call(&app, request, br#"{"name":"x","to":"x"}"#.to_vec()).await;
                assert_eq!(r.status(), 403, "{method} {uri} {origin:?}");
            }
        }
        assert_eq!(json(get(&app, "/api/homes").await).await[0]["name"], "Haus");
        let (address, _stop, _) = start(hub, config(&data)).await;
        for origin in [Some("https://evil.test"), None] {
            assert_eq!(refused(connect(&address, "Haus", origin).await), 403);
        }
        open(&address, "Haus").await;
    }

    #[tokio::test]
    async fn only_the_proxy_and_the_machine_itself_may_connect() {
        let (data, hub, _) = server();
        let mut config = config(&data);
        config.clients = vec!["10.1.2.3".parse().unwrap()];
        let app = router(hub, config);
        for (peer, status) in [
            ("10.1.2.3:1", 200),
            ("[::ffff:10.1.2.3]:1", 200),
            ("127.0.0.1:1", 200),
            ("[::1]:1", 200),
            ("10.1.2.4:1", 403),
        ] {
            let peer: SocketAddr = peer.parse().unwrap();
            let request = Request::get("/api/health")
                .header("host", "homes.test")
                .extension(ConnectInfo(peer));
            assert_eq!(
                call(&app, request, Vec::new()).await.status(),
                status,
                "{peer}"
            );
        }
    }

    #[tokio::test]
    async fn names_with_special_characters_work_everywhere() {
        let (_data, hub, app) = server();
        let body = json!({ "name": SPECIAL, "wallHeight": 260 });
        let r = change(&app, Method::POST, "/api/homes", body).await;
        assert_eq!(r.status(), 201);
        assert_eq!(json(r).await, json!({ "name": SPECIAL }));
        let uri = format!("/api/homes/{}", encoded(SPECIAL));
        let r = get(&app, &uri).await;
        assert_eq!(header(&r, "cache-control"), "no-store");
        assert_eq!(json(r).await["home"]["attrs"]["wall_height"], 260.0);
        let r = get(&app, &format!("{uri}/file")).await;
        assert_eq!(
            header(&r, "content-disposition"),
            "attachment; filename=\"home.sh3d\"; \
             filename*=UTF-8''M%C3%BCller%20%26%20S%C3%B6hne%20100%25%20%232.sh3d"
        );
        let r = change(&app, Method::POST, &format!("{uri}/duplicate"), json!({})).await;
        assert_eq!(json(r).await["name"], format!("{SPECIAL} (2)"));
        let to = "50% / 50%";
        let rename = format!("{uri}/rename");
        let r = change(&app, Method::POST, &rename, json!({ "to": to })).await;
        assert_eq!(r.status(), 400);
        assert_eq!(json(r).await["code"], "name");
        let r = change(&app, Method::POST, &rename, json!({ "to": "50%25" })).await;
        assert_eq!(json(r).await["name"], "50%25");
        assert_eq!(walls(&hub, "50%25"), 0);
        let r = change(&app, Method::DELETE, "/api/homes/50%2525", json!({})).await;
        assert_eq!(r.status(), 204);
        let r = change(&app, Method::DELETE, "/api/homes/50%2525", json!({})).await;
        assert_eq!(
            (r.status().as_u16(), json(r).await["code"].clone()),
            (404, json!("missing"))
        );
    }

    #[tokio::test]
    async fn an_upload_and_download_give_the_same_bytes() {
        let (data, _hub, app) = server();
        let file = std::fs::read(data.0.join("homes/Haus.sh3d")).unwrap();
        let r = upload(&app, "Kopie", "fail", file.clone()).await;
        assert_eq!(r.status(), 200);
        let request =
            request(Method::GET, "/api/homes/Kopie/file").header("accept-encoding", "gzip");
        let r = call(&app, request, Vec::new()).await;
        // Its size lets the browser show the progress
        assert_eq!(header(&r, "content-length"), file.len().to_string());
        assert_eq!(header(&r, "content-encoding"), "");
        assert_eq!(bytes(r).await, file);
        assert_eq!(get(&app, "/api/homes/None/file").await.status(), 404);
    }

    #[tokio::test]
    async fn an_upload_of_an_existing_name_is_a_conflict() {
        let (data, _hub, app) = server();
        let file = std::fs::read(data.0.join("homes/Haus.sh3d")).unwrap();
        for (conflict, status, name) in [
            ("fail", 409, None),
            ("keep", 200, Some("Haus (2)")),
            ("replace", 200, Some("Haus")),
        ] {
            let r = upload(&app, "Haus", conflict, file.clone()).await;
            assert_eq!(r.status(), status);
            let body = json(r).await;
            assert_eq!(body["name"].as_str(), name);
            assert_eq!(body["code"] == "exists", status == 409);
        }
    }

    #[tokio::test]
    async fn an_unreadable_upload_is_422() {
        let (data, _hub, app) = server();
        let r = upload(&app, "Bild", "fail", b"no home".to_vec()).await;
        assert_eq!(r.status(), 422);
        assert_eq!(json(r).await["code"], "unreadable");
        let tmp = std::fs::read_dir(data.0.join("tmp")).unwrap().count();
        assert_eq!(tmp, 0);
    }

    /// The connection breaks in the middle of an upload.
    #[tokio::test]
    async fn an_interrupted_upload_leaves_nothing() {
        let (data, _hub, app) = server();
        let parts = [Ok(vec![1_u8; 1000]), Err(std::io::Error::other("gone"))];
        let request = request(Method::PUT, "/api/homes/Haus/file?conflict=replace")
            .header("origin", "https://homes.test")
            .body(Body::from_stream(futures_util::stream::iter(parts)))
            .unwrap();
        let r = app.oneshot(request).await.unwrap();
        assert!(!r.status().is_success());
        assert_eq!(std::fs::read_dir(data.0.join("tmp")).unwrap().count(), 0);
        assert_eq!(data.walls("homes/Haus.sh3d"), 0);
    }

    async fn upload_part(app: &Router, name: &str, with: &str, body: Vec<u8>) -> Response {
        let uri = format!("/api/uploads/{}{with}", encoded(name));
        let request = request(Method::PUT, &uri).header("origin", "https://homes.test");
        call(app, request, body).await
    }

    #[tokio::test]
    async fn files_of_one_model_lie_side_by_side() {
        let (_data, _hub, app) = server();
        let obj = "mtllib Stuhl ä.mtl\nv 0 0 0\nv 1 0 0\nv 0 1 1\nusemtl a\nf 1 2 3\n";
        let r = upload_part(&app, "Stuhl.obj", "", obj.into()).await;
        assert_eq!(r.status(), StatusCode::CREATED);
        let path = json(r).await["path"].as_str().unwrap().to_owned();
        let with = format!("?with={}", path.split('/').nth(1).unwrap());
        let mtl = b"newmtl a\nKd 1 0 0\n".to_vec();
        let r = upload_part(&app, "Stuhl ä.mtl", &with, mtl).await;
        assert_eq!(r.status(), StatusCode::CREATED);
        let r = change(&app, Method::POST, "/api/stage", json!({ "path": path })).await;
        let staged = json(r).await;
        assert_eq!(staged["files"].as_array().unwrap().len(), 2);
        let r = get(
            &app,
            &format!(
                "/res/stage/{}/{}",
                staged["id"],
                staged["main"].as_str().unwrap()
            ),
        )
        .await;
        // The numbers start again with the server
        assert_eq!(header(&r, "cache-control"), "no-cache");
        assert_eq!(r.status(), StatusCode::OK);
    }

    #[tokio::test]
    async fn uploads_stay_in_their_folder() {
        let (data, _hub, app) = server();
        for name in ["../x.obj", "..", "a/b.obj", "a\\b.obj"] {
            let r = upload_part(&app, name, "", vec![1]).await;
            assert_eq!(r.status(), StatusCode::BAD_REQUEST, "{name}");
        }
        for with in [
            "?with=..",
            "?with=",
            "?with=0123456789abcdef0123456789abcdef",
        ] {
            let r = upload_part(&app, "x.obj", with, vec![1]).await;
            assert_eq!(r.status(), StatusCode::NOT_FOUND, "{with}");
        }
        let r = change(
            &app,
            Method::POST,
            "/api/stage",
            json!({ "path": "homes/Haus.sh3d" }),
        )
        .await;
        assert_eq!(json(r).await["code"], "gone");
        assert_eq!(std::fs::read_dir(data.0.join("tmp")).unwrap().count(), 0);
    }

    #[tokio::test]
    async fn large_answers_are_compressed() {
        let (_data, _hub, app) = server();
        let request = request(Method::GET, "/api/homes/Haus").header("accept-encoding", "gzip");
        let r = call(&app, request, Vec::new()).await;
        assert_eq!(header(&r, "content-encoding"), "gzip");
        let r = get(&app, "/api/homes/Haus").await;
        assert_eq!(header(&r, "content-encoding"), "");
    }

    #[tokio::test]
    async fn resources_by_content_are_kept_others_not() {
        let (data, hub, app) = server();
        let (address, _stop, _) = start(hub.clone(), config(&data)).await;
        let mut s = open(&address, "Haus").await;
        receive(&mut s).await;
        let image = json!({
            "image_base64": "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==",
            "scale_distance": 100, "x_start": 0, "y_start": 0, "x_end": 1, "y_end": 0,
        });
        execute(&mut s, 1, "background_image_set", image).await;
        assert_eq!(receive(&mut s).await["event"], "home-changed");
        let view = crate::testing::view(&hub, "Haus");
        let (entry, address) = view["resources"]
            .as_object()
            .unwrap()
            .iter()
            .next()
            .unwrap();
        let r = get(
            &app,
            &format!("/res/doc/{}/{entry}", address.as_str().unwrap()),
        )
        .await;
        assert_eq!(header(&r, "content-type"), "image/png");
        assert!(header(&r, "cache-control").contains("immutable"));
        // An SVG of a home must not run scripts as the page
        assert!(header(&r, "content-security-policy").contains("sandbox"));
        let r = get(&app, &format!("/res/doc/{}/{entry}", view["id"])).await;
        assert_eq!(
            (r.status().as_u16(), header(&r, "cache-control")),
            (200, "no-cache")
        );
        for missing in [
            "/res/doc/h00/0",
            "/res/stage/1/x",
            "/res/lib/0-0/x",
            "/res/doc/1/%2e%2e/x",
        ] {
            let r = get(&app, missing).await;
            assert_eq!(r.status(), 404, "{missing}");
            assert_eq!(header(&r, "cache-control"), "no-cache");
        }
    }

    #[tokio::test]
    async fn the_viewer_gets_small_pictures() {
        use base64::Engine;
        let (data, hub, app) = server();
        let (address, _stop, _) = start(hub.clone(), config(&data)).await;
        let mut s = open(&address, "Haus").await;
        receive(&mut s).await;
        let photo = crate::pictures::tests::large_jpeg();
        let image = json!({
            "image_base64": base64::engine::general_purpose::STANDARD.encode(&photo),
            "scale_distance": 100, "x_start": 0, "y_start": 0, "x_end": 1, "y_end": 0,
        });
        execute(&mut s, 1, "background_image_set", image).await;
        assert_eq!(receive(&mut s).await["event"], "home-changed");
        let view = crate::testing::view(&hub, "Haus");
        let (entry, address) = view["resources"]
            .as_object()
            .unwrap()
            .iter()
            .next()
            .unwrap();
        let path = format!("doc/{}/{entry}", address.as_str().unwrap());
        let r = get(&app, &format!("/small/{path}")).await;
        assert_eq!(header(&r, "content-type"), "image/jpeg");
        assert!(header(&r, "cache-control").contains("immutable"));
        assert!(header(&r, "content-security-policy").contains("sandbox"));
        assert!(bytes(r).await.len() < photo.len() / 2);
        assert_eq!(bytes(get(&app, &format!("/res/{path}")).await).await, photo);
        assert_eq!(get(&app, "/small/stage/1/x").await.status(), 404);
    }

    #[tokio::test]
    async fn the_page_of_a_home_is_the_app() {
        let (_data, _hub, app) = server();
        for uri in ["/", &format!("/home/{}", encoded(SPECIAL)), "/home/v1.2"] {
            let r = get(&app, uri).await;
            assert_eq!(r.status(), 200);
            assert_eq!(header(&r, "cache-control"), "no-cache");
            assert!(header(&r, "content-type").starts_with("text/html"));
            assert_eq!(bytes(r).await, PAGE.as_bytes(), "{uri}");
        }
        let r = get(&app, "/assets/a.js").await;
        assert!(header(&r, "cache-control").contains("immutable"));
        assert_eq!(
            header(&get(&app, "/sw.js").await, "cache-control"),
            "no-cache"
        );
    }

    #[tokio::test]
    async fn a_missing_file_is_404_not_the_app() {
        let (_data, _hub, app) = server();
        for uri in [
            "/assets/old.js",
            "/x",
            "/api/x",
            "/homes/Haus.sh3d",
            "/../homes/Haus.sh3d",
        ] {
            let r = get(&app, uri).await;
            assert_eq!(r.status(), 404, "{uri}");
            assert!(!header(&r, "cache-control").contains("immutable"));
        }
    }

    #[tokio::test]
    async fn the_health_tells_version_and_build() {
        let (_data, _hub, app) = server();
        let health = json(get(&app, "/api/health").await).await;
        assert_eq!(health["build"], "build-1");
        assert_eq!(health["version"], msh_core::app_info().version);
        let catalog = json(get(&app, "/api/catalog?lang=de").await).await;
        assert!(catalog["items"].is_array());
    }

    #[tokio::test]
    async fn saving_and_discarding_over_http() {
        let (data, hub, app) = server();
        let mut tab = crate::testing::Tab::open(&hub, "Haus");
        tab.add_wall();
        let r = change(&app, Method::POST, "/api/homes/Haus/save", json!({})).await;
        assert_eq!(json(r).await, json!({ "name": "Haus" }));
        assert_eq!(data.walls("homes/Haus.sh3d"), 1);
        tab.add_wall();
        let r = change(&app, Method::POST, "/api/homes/Haus/discard", json!({})).await;
        assert_eq!(r.status(), 200);
        assert_eq!(walls(&hub, "Haus"), 1);
        let body = json!({ "client": tab.browser.id, "to": "Neu", "conflict": "fail" });
        let r = change(&app, Method::POST, "/api/homes/Haus/save-as", body.clone()).await;
        assert_eq!(json(r).await, json!({ "name": "Neu" }));
        let r = change(&app, Method::POST, "/api/homes/Neu/save-as", body).await;
        assert_eq!(r.status(), 409);
    }

    #[tokio::test]
    async fn a_ping_is_answered_while_a_command_runs() {
        let (data, hub, _) = server();
        let (address, _stop, _) = start(hub.clone(), config(&data)).await;
        let mut s = open(&address, "Haus").await;
        receive(&mut s).await;
        let (go, wait) = std::sync::mpsc::channel::<()>();
        let (held, is_held) = std::sync::mpsc::channel::<()>();
        let slow = std::thread::spawn(move || {
            hub.instead_of_commands(|| {
                held.send(()).unwrap();
                let _ = wait.recv_timeout(Duration::from_secs(3));
            });
        });
        is_held.recv().unwrap();
        execute(&mut s, 1, "wall_add", wall()).await;
        s.send(tungstenite::Message::text(r#"{"id":2,"ping":true}"#))
            .await
            .unwrap();
        assert_eq!(receive(&mut s).await["id"], 2);
        let _ = go.send(());
        slow.join().unwrap();
        // The command goes on: the change first, then its answer
        assert_eq!(receive(&mut s).await["event"], "home-changed");
        assert_eq!(receive(&mut s).await["id"], 1);
    }

    fn question(id: u32, method: &str, params: Value) -> Vec<u8> {
        let message = json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params });
        message.to_string().into_bytes()
    }

    fn mcp() -> axum::http::request::Builder {
        request(Method::POST, "/mcp")
            .header("content-type", "application/json")
            .header("accept", "application/json, text/event-stream")
    }

    /// Runs a tool as Claude does: a program without a page.
    async fn tool(app: &Router, name: &str, arguments: Value) -> Value {
        let params = json!({ "name": name, "arguments": arguments });
        let r = call(app, mcp(), question(3, "tools/call", params)).await;
        assert_eq!(header(&r, "content-type"), "text/event-stream");
        // nginx would keep it back until the end
        assert_eq!(header(&r, "x-accel-buffering"), "no");
        let text = String::from_utf8(bytes(r).await).unwrap();
        let event = text.strip_prefix("event: message\ndata: ").unwrap();
        let answer: Value = serde_json::from_str(event.trim_end()).unwrap();
        assert_eq!(answer["id"], 3);
        answer["result"].clone()
    }

    #[tokio::test]
    async fn claude_connects_without_a_page() {
        let (_data, hub, app) = server();
        let start = json!({ "protocolVersion": "2025-11-25" });
        let r = call(&app, mcp(), question(1, "initialize", start)).await;
        assert_eq!(header(&r, "content-type"), "application/json");
        let info = json(r).await["result"].clone();
        assert_eq!(info["protocolVersion"], "2025-11-25");
        let upload = "https://homes.test/api/uploads/";
        assert!(info["instructions"].as_str().unwrap().contains(upload));

        let ready = json!({ "jsonrpc": "2.0", "method": "notifications/initialized" });
        let r = call(&app, mcp(), ready.to_string().into_bytes()).await;
        assert_eq!(r.status(), 202);
        assert!(bytes(r).await.is_empty());

        let r = call(&app, mcp(), question(2, "tools/list", json!({}))).await;
        assert!(json(r).await["result"]["tools"].as_array().unwrap().len() > 100);
        tool(&app, "home_create", json!({ "name": SPECIAL })).await;
        let mut wall = wall();
        wall["home"] = json!(SPECIAL);
        assert_eq!(tool(&app, "wall_add", wall).await["isError"], false);
        assert_eq!(walls(&hub, SPECIAL), 1);
        assert_eq!(tool(&app, "wall_add", json!({})).await["isError"], true);
    }

    #[tokio::test]
    async fn foreign_pages_cannot_use_mcp() {
        let (_data, _, app) = server();
        let list = || question(1, "tools/list", json!({}));
        for origin in ["https://evil.test", "null"] {
            let r = call(&app, mcp().header("origin", origin), list()).await;
            assert_eq!(r.status(), 403, "{origin}");
        }
        let own = mcp().header("origin", "https://homes.test");
        assert_eq!(call(&app, own, list()).await.status(), 200);
        // A name of the attacker that leads here
        let peer: SocketAddr = "127.0.0.1:5000".parse().unwrap();
        let foreign = Request::post("/mcp")
            .header("host", "evil.test")
            .header("content-type", "application/json")
            .extension(ConnectInfo(peer));
        assert_eq!(call(&app, foreign, list()).await.status(), 403);
        // What a page may send without being asked for permission first
        let plain = request(Method::POST, "/mcp").header("content-type", "text/plain");
        assert_eq!(call(&app, plain, list()).await.status(), 415);
    }

    #[tokio::test]
    async fn what_mcp_does_not_know_is_refused() {
        let (_data, _, app) = server();
        let list = || question(1, "tools/list", json!({}));
        let newer = mcp().header("mcp-protocol-version", "2026-07-28");
        assert_eq!(call(&app, newer, list()).await.status(), 400);
        let known = mcp().header("mcp-protocol-version", "2025-06-18");
        assert_eq!(call(&app, known, list()).await.status(), 200);
        assert_eq!(call(&app, mcp(), b"[]".to_vec()).await.status(), 400);
        assert_eq!(get(&app, "/mcp").await.status(), 405);
        let end = request(Method::DELETE, "/mcp");
        assert_eq!(call(&app, end, Vec::new()).await.status(), 405);
    }

    #[tokio::test]
    async fn mcp_answers_begin_before_the_work_is_done() {
        use tokio::io::AsyncReadExt;
        let (data, hub, _) = server();
        let (address, _stop, _) = start(hub.clone(), config(&data)).await;
        let (go, wait) = std::sync::mpsc::channel::<()>();
        let (working, works) = std::sync::mpsc::channel();
        let held = hub.clone();
        let commands = std::thread::spawn(move || {
            held.instead_of_commands(|| {
                working.send(()).unwrap();
                let _ = wait.recv();
            });
        });
        works.recv().unwrap();
        let mut arguments = wall();
        arguments["home"] = json!("Haus");
        let body = question(
            1,
            "tools/call",
            json!({ "name": "wall_add", "arguments": arguments }),
        );
        let mut s = tokio::net::TcpStream::connect(&address).await.unwrap();
        let head = format!(
            "POST /mcp HTTP/1.1\r\nhost: localhost\r\ncontent-type: application/json\r\n\
             content-length: {}\r\n\r\n",
            body.len()
        );
        s.write_all(head.as_bytes()).await.unwrap();
        s.write_all(&body).await.unwrap();
        let mut got = String::new();
        let mut part = [0; 4096];
        let mut read = async |got: &mut String, until: &str| {
            while !got.contains(until) {
                let n = tokio::time::timeout(Duration::from_secs(10), s.read(&mut part));
                let n = n.await.expect("no answer").unwrap();
                got.push_str(&String::from_utf8_lossy(&part[..n]));
            }
        };
        read(&mut got, "\r\n\r\n").await;
        assert!(got.starts_with("HTTP/1.1 200"), "{got}");
        assert!(!got.contains("isError"));
        go.send(()).unwrap();
        read(&mut got, "\"isError\":false").await;
        commands.join().unwrap();
    }

    #[tokio::test]
    async fn commands_sent_before_the_page_closes_still_run() {
        let (data, hub, _) = server();
        let (address, _stop, _) = start(hub.clone(), config(&data)).await;
        let mut s = open(&address, "Haus").await;
        receive(&mut s).await;
        for i in 0..20 {
            execute(&mut s, i, "wall_add", wall()).await;
        }
        s.close(None).await.unwrap();
        for _ in 0..100 {
            if walls(&hub, "Haus") == 20 {
                return;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        assert_eq!(walls(&hub, "Haus"), 20);
    }

    #[tokio::test]
    async fn the_home_does_not_wait_for_the_libraries() {
        let (data, hub, _) = server();
        let (address, _stop, _) = start(hub.clone(), config(&data)).await;
        let mut s = open(&address, "Haus").await;
        receive(&mut s).await;
        let (go, wait) = std::sync::mpsc::channel::<()>();
        let (working, works) = std::sync::mpsc::channel();
        let held = hub.clone();
        let libraries = std::thread::spawn(move || {
            held.instead_of_library_changes(|| {
                working.send(()).unwrap();
                let _ = wait.recv();
            });
        });
        works.recv().unwrap();
        // More than may wait in one queue
        for i in 0..20 {
            execute(
                &mut s,
                i,
                "texture_import",
                json!({ "path": "tmp/x/x.png" }),
            )
            .await;
        }
        let (file, shown) = hub.folders().new_file_upload("x.png", None).unwrap();
        std::fs::write(file, "no picture").unwrap();
        for i in 20..30 {
            execute(&mut s, i, "texture_import", json!({ "path": shown })).await;
        }
        execute(&mut s, 50, "wall_add", wall()).await;
        while receive(&mut s).await["id"] != 50 {}
        go.send(()).unwrap();
        libraries.join().unwrap();
        while receive(&mut s).await["id"] != 29 {}
    }

    #[tokio::test]
    async fn an_error_that_breaks_the_open_homes_ends_the_program() {
        use std::sync::atomic::{AtomicU32, Ordering};
        static BROKEN: AtomicU32 = AtomicU32::new(0);
        let (data, hub, _) = server();
        let mut config = config(&data);
        config.broken = || {
            BROKEN.fetch_add(1, Ordering::SeqCst);
        };
        let (address, _stop, _) = start(hub.clone(), config).await;
        let mut s = open(&address, "Haus").await;
        receive(&mut s).await;
        execute(&mut s, 1, "wall_add", wall()).await;
        receive(&mut s).await;
        receive(&mut s).await;
        assert_eq!(BROKEN.load(Ordering::SeqCst), 0);
        let failing = std::thread::spawn(move || {
            hub.instead_of_commands(|| panic!("a bug in a command"));
        });
        assert!(failing.join().is_err());
        execute(&mut s, 2, "wall_add", wall()).await;
        receive(&mut s).await;
        // The answer may be here before the program ends
        for _ in 0..100 {
            if BROKEN.load(Ordering::SeqCst) != 0 {
                return;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        panic!("the program goes on");
    }

    #[tokio::test]
    async fn two_browsers_changing_at_once_see_the_same_order() {
        let (data, hub, _) = server();
        let (address, _stop, _) = start(hub, config(&data)).await;
        let mut a = open(&address, "Haus").await;
        let mut b = open(&address, "Haus").await;
        let first = receive(&mut a).await["hello"]["seq"].as_u64().unwrap();
        receive(&mut b).await;
        for i in 0..20 {
            execute(&mut a, i, "wall_add", wall()).await;
            execute(&mut b, i, "wall_add", wall()).await;
        }
        for s in [&mut a, &mut b] {
            let mut seqs = Vec::new();
            while seqs.len() < 40 {
                let m = receive(s).await;
                if m["event"] == "home-changed" {
                    seqs.push(m["payload"]["seq"].as_u64().unwrap());
                } else {
                    assert!(m.get("ok").is_some(), "{m}");
                }
            }
            assert_eq!(seqs, (first + 1..=first + 40).collect::<Vec<_>>());
        }
    }

    #[tokio::test]
    async fn an_idle_connection_is_kept_alive() {
        let (data, hub, _) = server();
        let mut c = config(&data);
        c.ping = Duration::from_millis(50);
        let (address, _stop, _) = start(hub.clone(), c).await;
        let mut s = open(&address, "Haus").await;
        receive(&mut s).await;
        for _ in 0..10 {
            assert!(next(&mut s).await.unwrap().is_ping());
        }
        // A laptop that was closed does not answer any more
        tokio::time::sleep(Duration::from_millis(400)).await;
        let homes = serde_json::to_value(hub.list().unwrap()).unwrap();
        assert_eq!(homes[0]["browsers"], 0);
    }

    #[tokio::test]
    async fn a_missing_home_says_so_over_the_websocket() {
        let (data, hub, _) = server();
        let (address, _stop, _) = start(hub, config(&data)).await;
        let mut s = open(&address, "None").await;
        let gone = receive(&mut s).await;
        assert_eq!(gone["event"], "home-gone");
        assert_eq!(gone["payload"]["reason"], "missing");
        assert!(next(&mut s).await.is_none_or(|m| m.is_close()));
    }

    #[tokio::test]
    async fn stopping_writes_recovery_copies() {
        let (data, hub, _) = server();
        let (address, stop, running) = start(hub, config(&data)).await;
        let mut s = open(&address, "Haus").await;
        receive(&mut s).await;
        execute(&mut s, 1, "wall_add", wall()).await;
        receive(&mut s).await;
        drop(stop);
        tokio::time::timeout(Duration::from_secs(10), running)
            .await
            .expect("the server did not stop")
            .unwrap();
        assert_eq!(walls(&data.hub(), "Haus"), 1);
    }

    #[tokio::test]
    async fn work_that_nobody_waits_for_keeps_its_turn() {
        static TURNS: Semaphore = Semaphore::const_new(1);
        let (go, wait) = std::sync::mpsc::channel::<()>();
        let work = in_turn(&TURNS, move || wait.recv());
        // The browser goes away in the middle
        let gone = tokio::time::timeout(Duration::from_millis(100), work).await;
        assert!(gone.is_err());
        assert_eq!(TURNS.available_permits(), 0);
        go.send(()).unwrap();
        in_turn(&TURNS, || ()).await.unwrap();
        assert_eq!(TURNS.available_permits(), 1);
    }
}
