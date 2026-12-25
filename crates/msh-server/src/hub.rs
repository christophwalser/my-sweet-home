//! Browsers and the homes they have open.
//!
//! The document of a home is kept by `msh-host` under the key `home:<name>`. All browsers that
//! have the home open get every change, in the order of the changes. What a browser gets waits
//! in its own queue; one that does not keep up is disconnected and loads the home again.
//!
//! Changes of files and of which home is open (rename, replace, delete, "Save as", unload) run
//! one after another under the lock `open`. Order of the locks: `open`, then those of the host,
//! then `Browsers`; nothing calls the host while it holds the last one.

use crate::folders::{Conflict, Error, Folders, HomeFile};
use msh_core::Registry;
use msh_core::access::{self, Access};
use msh_host::{CATALOG_CHANGED_EVENT, HOME_CHANGED_EVENT, Host, Lane, NOT_OPEN, Windows};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant, SystemTime};
use tokio::sync::mpsc;

/// Names Claude in the updates the browsers get, as the ID of a browser names that one.
const BY_CLAUDE: &str = "mcp";

const NO_EDITOR: &str = "open the home in a browser with the full editor to see it in 3D";
const EDITOR_LEFT: &str = "the browser that shows the home was closed; try again";

/// Messages that may wait for a browser before it is disconnected.
const WAITING: usize = 256;

pub struct Times {
    /// A home without a browser leaves the memory after this time
    pub unload: Duration,
}

/// The connection of a browser. When `messages` ends, it was disconnected.
pub struct Browser {
    pub id: String,
    pub messages: mpsc::Receiver<Arc<str>>,
}

struct Entry {
    home: String,
    role: Access,
    queue: mpsc::Sender<Arc<str>>,
    /// When it connected or ran a command last
    active: Instant,
    /// Numbers of the questions it was asked (see `Windows::ask`)
    asked: Vec<u64>,
}

#[derive(Default)]
struct Browsers {
    entries: Mutex<HashMap<String, Entry>>,
    /// Counts the changes of the libraries
    catalog: AtomicU64,
}

impl Browsers {
    fn lock(&self) -> MutexGuard<'_, HashMap<String, Entry>> {
        self.entries.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Queues a message for the browsers `to` chooses.
    fn send(&self, message: &str, to: impl Fn(&str, &Entry) -> bool) {
        let message: Arc<str> = message.into();
        self.lock()
            .retain(|id, e| !to(id, e) || e.queue.try_send(message.clone()).is_ok());
    }

    fn send_event(&self, name: &str, payload: &Value, to: impl Fn(&str, &Entry) -> bool) {
        let message = json!({ "event": name, "payload": payload });
        self.send(&message.to_string(), to);
    }

    fn find(&self, client: &str) -> Option<(String, Access)> {
        self.lock().get(client).map(|e| (e.home.clone(), e.role))
    }

    fn used(&self, client: &str) {
        if let Some(e) = self.lock().get_mut(client) {
            e.active = Instant::now();
        }
    }

    /// Asks the editor of a home that was used last; false if there is none.
    fn ask(&self, home: &str, question: u64, message: &str) -> bool {
        let mut entries = self.lock();
        let editors = entries
            .values_mut()
            .filter(|e| e.home == home && e.role == Access::Editor);
        let Some(editor) = editors.max_by_key(|e| e.active) else {
            return false;
        };
        editor.asked.push(question);
        editor.queue.try_send(message.into()).is_ok()
    }

    /// Whether a browser was asked this. It can answer once.
    fn was_asked(&self, client: &str, question: u64) -> bool {
        let mut entries = self.lock();
        let Some(e) = entries.get_mut(client) else {
            return false;
        };
        let before = e.asked.len();
        e.asked.retain(|q| *q != question);
        e.asked.len() < before
    }

    /// Number of browsers of each home that has any.
    fn homes(&self) -> HashMap<String, usize> {
        let mut homes = HashMap::new();
        for e in self.lock().values() {
            *homes.entry(e.home.clone()).or_default() += 1;
        }
        homes
    }

    fn count(&self, home: &str) -> usize {
        self.lock().values().filter(|e| e.home == home).count()
    }

    /// The chosen browsers have the home `to` open from now on, and are told so.
    fn move_to(&self, to: &str, moved: impl Fn(&str, &Entry) -> bool) {
        let event = json!({ "event": "home-moved", "payload": { "name": to } });
        let event: Arc<str> = event.to_string().into();
        self.lock().retain(|id, e| {
            if !moved(id, e) {
                return true;
            }
            to.clone_into(&mut e.home);
            e.queue.try_send(event.clone()).is_ok()
        });
    }
}

/// The browsers as the windows of the host: a "window" is a home.
struct Fan(Arc<Browsers>);

impl Windows for Fan {
    fn is_open(&self, window: &str) -> bool {
        name_of(window).is_some_and(|home| self.0.count(home) > 0)
    }

    fn send(&self, window: &str, event: &str, json: String) -> Result<(), String> {
        if let Some(home) = name_of(window) {
            self.0
                .send(&event_text(event, &json), |_, e| e.home == home);
        }
        Ok(())
    }

    fn ask(&self, window: &str, event: &str, json: String) -> Result<(), String> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Question {
            request_id: u64,
        }
        let Question { request_id } = serde_json::from_str(&json).map_err(|e| e.to_string())?;
        let message = event_text(event, &json);
        match name_of(window) {
            Some(home) if self.0.ask(home, request_id, &message) => Ok(()),
            _ => Err(NO_EDITOR.into()),
        }
    }

    fn send_all(&self, event: &str, json: String) -> Result<(), String> {
        if event == CATALOG_CHANGED_EVENT {
            self.0.catalog.fetch_add(1, Ordering::SeqCst);
        }
        self.0.send(&event_text(event, &json), |_, _| true);
        Ok(())
    }
}

fn event_text(event: &str, json: &str) -> String {
    format!(r#"{{"event":"{event}","payload":{json}}}"#)
}

/// Key of the document of a home.
fn key(name: &str) -> String {
    format!("home:{name}")
}

fn name_of(key: &str) -> Option<&str> {
    key.strip_prefix("home:")
}

/// The name of the file, which browsers see instead of its path.
fn shown(name: &str) -> String {
    format!("{name}.sh3d")
}

/// Tells whether a file was changed by hand.
fn stamp(path: &Path) -> Option<(u64, SystemTime)> {
    let data = path.metadata().ok()?;
    Some((data.len(), data.modified().ok()?))
}

/// Since when a home has no browser, and its file at that time.
type Idle = (Instant, Option<(u64, SystemTime)>);

/// The homes in memory.
type OpenHomes = HashMap<String, Option<Idle>>;

#[derive(Debug, Clone, Serialize)]
pub struct ListedHome {
    name: String,
    size: u64,
    /// Milliseconds since 1970
    modified: u64,
    /// Has changes that were not saved
    unsaved: bool,
    /// Number of browsers that have it open
    browsers: usize,
}

/// A message of a browser.
#[derive(Deserialize)]
struct Message {
    id: Value,
    execute: Option<Execute>,
    answer: Option<Answer>,
    #[serde(default)]
    ping: bool,
}

/// The answer of a page to a question (see `Windows::ask`).
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Answer {
    request_id: u64,
    data: Option<String>,
    error: Option<String>,
}

#[derive(Deserialize)]
struct Execute {
    command: String,
    #[serde(default)]
    params: Value,
}

pub struct Hub {
    host: Arc<Host>,
    registry: Registry,
    folders: Folders,
    browsers: Arc<Browsers>,
    open: Mutex<OpenHomes>,
    times: Times,
    /// Another one after each start: numbers of homes and states begin again
    server: String,
    build: String,
}

impl Hub {
    /// `build` tells the pages which version of the user interface the server has.
    pub fn new(folders: Folders, times: Times, build: String) -> Arc<Self> {
        let browsers = Arc::new(Browsers::default());
        Arc::new(Self {
            host: Host::new_shared(Fan(browsers.clone())),
            registry: Registry::standard(),
            folders,
            browsers,
            open: Mutex::default(),
            times,
            server: uuid::Uuid::new_v4().simple().to_string(),
            build,
        })
    }

    pub fn folders(&self) -> &Folders {
        &self.folders
    }

    pub fn registry(&self) -> &Registry {
        &self.registry
    }

    pub fn build(&self) -> &str {
        &self.build
    }

    fn lock(&self) -> MutexGuard<'_, OpenHomes> {
        self.open.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Browsers are not told where the data of the server is.
    fn without_folder(&self, text: &str) -> String {
        let homes = self.folders.path("");
        [homes.parent().unwrap_or(&homes), self.folders.root()]
            .iter()
            .fold(text.to_owned(), |text, dir| {
                let dir = format!("{}{}", dir.display(), std::path::MAIN_SEPARATOR);
                // As it is and as part of a JSON text
                text.replace(&dir.replace('\\', "\\\\"), "")
                    .replace(&dir, "")
            })
    }

    fn failed(&self, e: impl std::fmt::Display) -> Error {
        Error::Io(self.without_folder(&e.to_string()))
    }

    /// Notes which homes have no browser any more.
    fn settle(&self, open: &mut OpenHomes) {
        let browsers = self.browsers.homes();
        for (name, idle) in open {
            if browsers.contains_key(name) {
                *idle = None;
            } else if idle.is_none() {
                *idle = Some((Instant::now(), stamp(&self.folders.path(name))));
            }
        }
    }

    fn ensure_open(&self, open: &mut OpenHomes, name: &str) -> Result<(), Error> {
        let path = self.folders.file(name)?;
        let key = key(name);
        if let Some(Some((_, seen))) = open.get(name)
            && !self.host.is_modified(&key)
            && *seen != stamp(&path)
        {
            self.host.close_doc(&key);
        }
        self.host
            .open_file(&key, &path, &shown(name))
            .map_err(|e| Error::Unreadable(self.without_folder(&e)))?;
        // The time without a browser starts now
        open.insert(name.to_owned(), None);
        self.settle(open);
        Ok(())
    }

    /// Connects a browser to a home. Its first message is `hello` with the state of the home it
    /// gets the changes from.
    pub fn enter(&self, name: &str, role: Access) -> Result<Browser, Error> {
        let mut open = self.lock();
        self.ensure_open(&mut open, name)?;
        let id = uuid::Uuid::new_v4().simple().to_string();
        let state = || {
            let (id, seq) = self
                .host
                .state(&key(name))
                .ok_or_else(|| Error::Io(NOT_OPEN.into()))?;
            Ok::<_, Error>((id, seq, self.browsers.catalog.load(Ordering::SeqCst)))
        };
        loop {
            let before = state()?;
            let (queue, messages) = mpsc::channel(WAITING);
            let hello = json!({ "hello": {
                "client": id, "server": self.server, "build": self.build,
                "version": msh_core::app_info().version,
                "home": name, "id": before.0, "seq": before.1,
                "catalog": before.2,
            }});
            let _ = queue.try_send(hello.to_string().into());
            let entry = Entry {
                home: name.to_owned(),
                role,
                queue,
                active: Instant::now(),
                asked: Vec::new(),
            };
            self.browsers.lock().insert(id.clone(), entry);
            // A change just now may have missed the browser
            if state()? == before {
                self.settle(&mut open);
                return Ok(Browser { id, messages });
            }
        }
    }

    pub fn leave(&self, client: &str) {
        let gone = {
            let mut open = self.lock();
            let gone = self.browsers.lock().remove(client);
            self.settle(&mut open);
            gone
        };
        self.not_answered(gone);
        self.host.save_recovery_copies();
    }

    /// Nobody waits any more for the answers of browsers that are gone.
    fn not_answered(&self, gone: impl IntoIterator<Item = Entry>) {
        for question in gone.into_iter().flat_map(|e| e.asked) {
            self.host.finish_capture(question, Err(EDITOR_LEFT.into()));
        }
    }

    /// Answers a browser that asks whether the connection works; false if the message is another.
    pub fn answer_ping(&self, client: &str, text: &str) -> bool {
        // Pings are short; commands can be large and are read only once
        if text.len() > 100 {
            return false;
        }
        let Ok(Message { id, ping: true, .. }) = serde_json::from_str(text) else {
            return false;
        };
        let answer = format!(r#"{{"id":{id},"ok":null}}"#);
        self.browsers.send(&answer, |c, _| c == client);
        true
    }

    /// Which of the commands of a browser the one in this message must wait for.
    pub fn lane(&self, text: &str) -> Lane {
        #[derive(Deserialize)]
        struct Name {
            command: String,
        }
        #[derive(Deserialize)]
        struct Named {
            execute: Name,
        }
        match serde_json::from_str::<Named>(text) {
            Ok(Named { execute }) => msh_host::lane(&execute.command),
            Err(_) => Lane::Home,
        }
    }

    /// Runs a message of a browser. The answer waits in its queue behind the changes the
    /// message led to.
    pub fn answer(&self, client: &str, text: &str) {
        let (id, result) = match serde_json::from_str::<Message>(text) {
            Ok(Message {
                id,
                execute: Some(call),
                ..
            }) => (id, self.execute(client, &call.command, call.params)),
            Ok(Message {
                id,
                answer: Some(answer),
                ..
            }) => (id, self.take_answer(client, answer)),
            _ => (Value::Null, Err("not a message".to_owned())),
        };
        let answer = match result {
            Ok(json) => format!(r#"{{"id":{id},"ok":{json}}}"#),
            Err(error) => json!({ "id": id, "error": error }).to_string(),
        };
        self.browsers.send(&answer, |c, _| c == client);
    }

    fn take_answer(&self, client: &str, answer: Answer) -> Result<String, String> {
        if !self.browsers.was_asked(client, answer.request_id) {
            return Err("this browser was not asked".into());
        }
        let result = match answer.data {
            Some(data) => Ok(data),
            None => Err(answer.error.unwrap_or_else(|| "no answer".into())),
        };
        // Nobody may wait for it any more
        self.host.finish_capture(answer.request_id, result);
        Ok("null".into())
    }

    /// Runs a command of a browser and returns the result as JSON.
    fn execute(&self, client: &str, command: &str, params: Value) -> Result<String, String> {
        let (home, role) = self.browsers.find(client).ok_or(NOT_OPEN)?;
        self.browsers.used(client);
        let params = self.checked(role, command, params)?;
        let result = self.run(&home, client, command, params.clone());
        if !result.as_ref().is_err_and(|e| e == NOT_OPEN) {
            return result;
        }
        // The home is being renamed: it has its new name when that is finished
        drop(self.lock());
        let home = self.browsers.find(client).ok_or(NOT_OPEN)?.0;
        self.run(&home, client, command, params)
    }

    /// Runs a command of Claude on a home, opened if needed. The browsers that have it open see
    /// the change at once.
    pub fn execute_for_claude(
        &self,
        home: Option<&str>,
        command: &str,
        params: Value,
    ) -> Result<Value, String> {
        let params = self.checked(Access::Editor, command, params)?;
        let needs_home = msh_host::lane(command) == Lane::Home;
        let home = if needs_home {
            self.open_for_claude(home)?
        } else {
            ""
        };
        let result = self.run(home, BY_CLAUDE, command, params);
        if command == "home_save" && result.is_ok() {
            // A home without a browser: a file saved just now is no change by hand
            let mut open = self.lock();
            if let Some(idle) = open.get_mut(home) {
                *idle = None;
            }
            self.settle(&mut open);
        }
        let result = result.map_err(|e| match e.as_str() {
            NOT_OPEN => "the home was renamed or deleted meanwhile (see home_list)".into(),
            _ => e,
        })?;
        serde_json::from_str(&result).map_err(|e| e.to_string())
    }

    fn open_for_claude<'a>(&self, home: Option<&'a str>) -> Result<&'a str, String> {
        let home = home.ok_or("'home' is missing (see home_list)")?;
        let opened = self.ensure_open(&mut self.lock(), home);
        opened.map_err(|e| match e {
            Error::Missing => format!("{e} (see home_list)"),
            e => e.to_string(),
        })?;
        Ok(home)
    }

    /// An image of the 3D view for Claude, drawn by the editor of the home that was used last.
    /// Waits for it, so it must run beside the network (`spawn_blocking`).
    pub fn view_3d(&self, home: Option<&str>, mode: Option<String>) -> Result<Value, String> {
        let home = key(self.open_for_claude(home)?);
        let image = self.host.capture_3d(Some(&home), mode);
        tokio::runtime::Handle::current().block_on(image)
    }

    /// Checks whether somebody may run a command with these parameters, and turns the files and
    /// libraries they name into paths.
    fn checked(&self, role: Access, command: &str, mut params: Value) -> Result<Value, String> {
        let may = match access::of(command) {
            Some(Access::Viewer) => true,
            Some(Access::Editor) => role == Access::Editor,
            _ => false,
        };
        // A list would be read as the parameters in their order, past all checks by name
        if !(params.is_object() || params.is_null()) {
            return Err("the parameters need names".into());
        }
        let may = may && !access::refused(command, &params);
        let spec = self.registry.get(command).filter(|_| may);
        let spec = spec.ok_or_else(|| format!("'{command}' is not available here"))?;
        for (name, kind) in spec.path_params() {
            let Some(param) = params.get_mut(name).filter(|p| !p.is_null()) else {
                continue;
            };
            let shown = param.as_str().unwrap_or_default();
            *param = match kind {
                "library" => json!(self.library(shown)?),
                "input" => json!(
                    self.folders
                        .file_to_import(shown)
                        .map_err(|e| e.to_string())?
                ),
                // Files of the server are not for browsers
                _ => return Err(format!("'{name}' cannot be used here")),
            };
        }
        Ok(params)
    }

    fn run(&self, home: &str, by: &str, command: &str, params: Value) -> Result<String, String> {
        match self.host.execute_as(&key(home), Some(by), command, params) {
            Ok(value) => Ok(self.without_folder(&value.to_string())),
            Err(e) => Err(self.without_folder(&e)),
        }
    }

    /// How browsers call a library: by its path in the data folder, or by its file name.
    fn library_name(&self, path: &Path) -> String {
        if path.starts_with(self.folders.root()) {
            self.without_folder(&path.to_string_lossy())
        } else {
            let name = path.file_name().unwrap_or_default();
            name.to_string_lossy().into_owned()
        }
    }

    /// The library a browser names.
    fn library(&self, shown: &str) -> Result<PathBuf, String> {
        msh_catalog::find_all_libraries(&[])
            .into_iter()
            .find(|p| self.library_name(p) == shown)
            .ok_or_else(|| "unknown library (see library_list)".into())
    }

    /// Collects a model to import for its preview; the result as JSON.
    pub fn stage(&self, shown: &str) -> Result<String, Error> {
        let path = self.folders.file_to_import(shown)?;
        let model = self.host.stage(&path);
        let model = model.map_err(|e| Error::Model(self.without_folder(&e)))?;
        serde_json::to_string(&model).map_err(|e| self.failed(e))
    }

    /// A whole home as JSON, opened if needed.
    pub fn view(&self, name: &str) -> Result<String, Error> {
        let mut open = self.lock();
        self.ensure_open(&mut open, name)?;
        let view = self.host.current(Some(&key(name)));
        serde_json::to_string(&view).map_err(|e| self.failed(e))
    }

    pub fn list(&self) -> Result<Vec<ListedHome>, Error> {
        let unsaved = self.host.unsaved_paths();
        let browsers = self.browsers.homes();
        let homes = self.folders.homes()?.into_iter();
        Ok(homes
            .map(
                |HomeFile {
                     name,
                     size,
                     modified_ms,
                 }| ListedHome {
                    unsaved: unsaved.contains(&self.folders.path(&name)),
                    browsers: browsers.get(&name).copied().unwrap_or_default(),
                    size,
                    modified: modified_ms,
                    name,
                },
            )
            .collect())
    }

    pub fn create(&self, name: &str, wall_height: f32) -> Result<(), Error> {
        let _open = self.lock();
        self.folders.create(name, wall_height)?;
        self.host.recovery_removed(&self.folders.path(name));
        Ok(())
    }

    pub fn duplicate(&self, name: &str) -> Result<String, Error> {
        let _open = self.lock();
        let copy = self.folders.duplicate(name)?;
        self.host.recovery_removed(&self.folders.path(&copy));
        Ok(copy)
    }

    pub fn rename(&self, from: &str, to: &str) -> Result<(), Error> {
        let mut open = self.lock();
        let old = self.folders.file(from)?;
        let new = self.folders.new_file(to)?;
        self.host.recovery_removed(&new);
        self.host
            .move_doc(&key(from), &key(to), &new, &shown(to), || {
                self.folders.rename(from, to)?;
                self.browsers.move_to(to, |_, e| e.home == from);
                Ok::<_, Error>(())
            })?;
        self.host.recovery_moved(&old, &new);
        if let Some(idle) = open.remove(from) {
            open.insert(to.to_owned(), idle);
        }
        Ok(())
    }

    /// Writes the unsaved state of a home to its recovery copy and returns that file.
    fn unsaved(&self, name: &str) -> Result<Option<PathBuf>, Error> {
        let path = self.folders.file(name)?;
        self.host.save_recovery_copies();
        let copy = self.host.recovery_file(&path);
        if copy.is_none() && self.host.is_modified(&key(name)) {
            return Err(Error::Io("the unsaved changes could not be kept".into()));
        }
        Ok(copy)
    }

    /// Deletes a home; the last state stays in the backup. Its browsers are told and
    /// disconnected.
    pub fn delete(&self, name: &str) -> Result<(), Error> {
        let mut open = self.lock();
        let path = self.folders.file(name)?;
        let unsaved = self.unsaved(name).ok().flatten();
        self.folders.remove(name, unsaved.as_deref())?;
        self.host.close_doc(&key(name));
        self.host.recovery_removed(&path);
        open.remove(name);
        let gone = json!({ "reason": "deleted" });
        self.browsers
            .send_event("home-gone", &gone, |_, e| e.home == name);
        self.browsers.lock().retain(|_, e| e.home != name);
        Ok(())
    }

    /// Makes an uploaded file a home and returns the name it got.
    pub fn upload(&self, file: &Path, name: &str, conflict: Conflict) -> Result<String, Error> {
        let mut open = self.lock();
        let unsaved = match self.unsaved(name) {
            Ok(unsaved) if conflict == Conflict::Replace => unsaved,
            Ok(_) | Err(Error::Missing) => None,
            Err(e) => {
                self.folders.drop_upload(file);
                return Err(e);
            }
        };
        let taken = self
            .folders
            .take_upload(file, name, conflict, unsaved.as_deref())
            .map_err(|e| match e {
                Error::Unreadable(e) => Error::Unreadable(self.without_folder(&e)),
                e => e,
            })?;
        self.file_replaced(&mut open, &taken, None)?;
        Ok(taken)
    }

    /// The file of a home has another content. Its browsers get it; `by` knows it already.
    fn file_replaced(
        &self,
        open: &mut OpenHomes,
        name: &str,
        by: Option<&str>,
    ) -> Result<(), Error> {
        let path = self.folders.path(name);
        if self.browsers.count(name) > 0 {
            self.browsers
                .send_event("home-replaced", &json!({}), |id, e| {
                    e.home == name && by != Some(id)
                });
            return self
                .host
                .reopen_file(&key(name), &path, &shown(name))
                .map_err(|e| self.failed(e));
        }
        self.host.close_doc(&key(name));
        self.host.recovery_removed(&path);
        open.remove(name);
        Ok(())
    }

    /// Saves a home, open or not.
    pub fn save(&self, name: &str) -> Result<(), Error> {
        let mut open = self.lock();
        self.ensure_open(&mut open, name)?;
        self.save_open(name)
    }

    fn save_open(&self, name: &str) -> Result<(), Error> {
        self.host
            .execute_as(&key(name), None, "home_save", json!({}))
            .map(|_| ())
            .map_err(|e| self.failed(e))
    }

    /// Saves the home of a browser under another name, which it has open from then on. If no
    /// other browser has the home open, its undo history goes along and the file it came from
    /// stays as it was saved last.
    pub fn save_as(&self, client: &str, name: &str, conflict: Conflict) -> Result<String, Error> {
        let mut open = self.lock();
        let (old, _) = self.browsers.find(client).ok_or(Error::Missing)?;
        if name == old && conflict == Conflict::Replace {
            self.save_open(name)?;
            return Ok(old);
        }
        let name = match (self.folders.new_file(name), conflict) {
            (Err(Error::Exists), Conflict::Replace) => {
                let unsaved = self.unsaved(name)?;
                self.folders.backup(name, unsaved.as_deref())?;
                name.to_owned()
            }
            (_, Conflict::Keep) => self.folders.free_name(name)?,
            (free, _) => free.map(|_| name.to_owned())?,
        };
        let name = name.as_str();
        let path = self.folders.path(name);
        let alone = self.browsers.count(&old) == 1;
        if self.browsers.count(name) > 0 {
            // The others there get the new state like after an upload
            self.host
                .save_copy(&key(&old), &path)
                .map_err(|e| self.failed(e))?;
            self.browsers.move_to(name, |id, _| id == client);
            self.file_replaced(&mut open, name, Some(client))?;
        } else {
            // In memory without a browser
            self.file_replaced(&mut open, name, None)?;
            if alone {
                self.host
                    .execute_as(&key(&old), None, "home_save", json!({ "path": path }))
                    .map_err(|e| self.failed(e))?;
                self.browsers.move_to(name, |id, _| id == client);
                self.host
                    .move_doc(&key(&old), &key(name), &path, &shown(name), || {
                        Ok::<_, Error>(())
                    })?;
            } else {
                self.host
                    .save_copy(&key(&old), &path)
                    .map_err(|e| self.failed(e))?;
                self.browsers.move_to(name, |id, _| id == client);
                self.ensure_open(&mut open, name)?;
                let view = self.host.current(Some(&key(name)));
                let view = serde_json::to_string(&view).map_err(|e| self.failed(e))?;
                self.browsers
                    .send(&event_text(HOME_CHANGED_EVENT, &view), |id, _| id == client);
            }
            open.insert(name.to_owned(), None);
        }
        if alone {
            self.host.close_doc(&key(&old));
            self.host.recovery_removed(&self.folders.path(&old));
            open.remove(&old);
        }
        Ok(name.to_owned())
    }

    /// Returns a home to its saved state.
    pub fn discard(&self, name: &str) -> Result<(), Error> {
        let mut open = self.lock();
        let path = self.folders.file(name)?;
        if self.host.is_open(&key(name)) && self.browsers.count(name) > 0 {
            return self
                .host
                .reopen_file(&key(name), &path, &shown(name))
                .map_err(|e| self.failed(e));
        }
        self.host.close_doc(&key(name));
        self.host.recovery_removed(&path);
        open.remove(name);
        Ok(())
    }

    /// Libraries and their furniture as JSON.
    pub fn catalog(&self, lang: &str) -> Result<String, Error> {
        let mut catalog = self.host.catalog(lang);
        for library in &mut catalog.libraries {
            library.path = self.library_name(&library.path).into();
        }
        serde_json::to_string(&catalog)
            .map(|json| self.without_folder(&json))
            .map_err(|e| self.failed(e))
    }

    pub fn resource(&self, path: &str) -> Option<msh_host::Resource> {
        self.host.resource(path)
    }

    /// Removes homes from memory that had no browser for a while.
    pub fn unload_idle(&self) {
        let mut open = self.lock();
        self.settle(&mut open);
        open.retain(|name, idle| {
            idle.is_none_or(|(since, _)| since.elapsed() < self.times.unload)
                || !self.host.unload(&key(name))
        });
    }

    /// What is done every minute.
    pub fn tick(&self) {
        self.host.save_recovery_copies();
        self.unload_idle();
        self.folders.clean(Duration::from_secs(24 * 3600));
    }

    /// Whether an error in a command left the open homes in a state nobody can use.
    pub fn is_broken(&self) -> bool {
        self.host.is_broken()
    }

    /// Runs something while no command can run.
    #[cfg(test)]
    pub fn instead_of_commands(&self, f: impl FnOnce()) {
        let nothing = || {
            f();
            Err(())
        };
        let _ = self
            .host
            .move_doc("", "", std::path::Path::new(""), "", nothing);
    }

    /// Runs something while no command can change a library.
    #[cfg(test)]
    pub fn instead_of_library_changes(&self, f: impl FnOnce()) {
        let _held = self.host.changing_libraries();
        f();
    }

    /// Disconnects the browsers and keeps what is not saved.
    pub fn shut_down(&self) {
        let _open = self.lock();
        let gone = std::mem::take(&mut *self.browsers.lock());
        self.not_answered(gone.into_values());
        self.host.save_recovery_copies();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{Data, Tab, hub, view, walls};
    use serde_json::json;

    fn events(messages: &[Value], name: &str) -> Vec<Value> {
        messages
            .iter()
            .filter(|m| m["event"] == name)
            .map(|m| m["payload"].clone())
            .collect()
    }

    fn listed(hub: &Hub, name: &str) -> Value {
        let list = serde_json::to_value(hub.list().unwrap()).unwrap();
        let mut found = list
            .as_array()
            .unwrap()
            .iter()
            .filter(|h| h["name"] == name);
        found.next().cloned().unwrap_or_default()
    }

    fn upload(hub: &Hub, wall_height: f32) -> PathBuf {
        let path = hub.folders().new_upload().unwrap();
        msh_core::Document::new_home(None, wall_height)
            .file
            .save(&path)
            .unwrap();
        path
    }

    #[test]
    fn two_browsers_share_one_home() {
        let (_data, hub) = hub();
        let mut a = Tab::open(&hub, "Haus");
        let mut b = Tab::open(&hub, "Haus");
        assert_ne!(a.hello["client"], b.hello["client"]);
        for field in ["server", "id", "seq"] {
            assert_eq!(a.hello[field], b.hello[field]);
        }
        assert_eq!(a.hello["home"], "Haus");
        assert_eq!(a.hello["build"], "build-1");
        a.add_wall();
        let got = b.receive();
        assert_eq!(got.len(), 1);
        let change = &events(&got, "home-changed")[0];
        assert_eq!(change["by"], a.hello["client"]);
        assert_eq!(change["base"], b.hello["seq"]);
        assert_eq!(walls(&hub, "Haus"), 1);
        let home = listed(&hub, "Haus");
        assert_eq!(
            (&home["browsers"], &home["unsaved"]),
            (&json!(2), &json!(true))
        );
        b.leave();
        assert_eq!(listed(&hub, "Haus")["browsers"], 1);
    }

    #[test]
    fn homes_do_not_hear_of_each_other() {
        let (_data, hub) = hub();
        hub.create("Haus 2", 250.0).unwrap();
        let mut a = Tab::open(&hub, "Haus");
        let mut b = Tab::open(&hub, "Haus 2");
        a.add_wall();
        assert!(b.receive().is_empty());
        assert_eq!(walls(&hub, "Haus 2"), 0);
    }

    #[test]
    fn the_update_comes_before_the_answer() {
        let (_data, hub) = hub();
        let mut a = Tab::open(&hub, "Haus");
        let wall = json!({ "x_start": 0, "y_start": 0, "x_end": 300, "y_end": 0 });
        let got = a.run("wall_add", wall);
        assert_eq!(got.len(), 2);
        assert_eq!(got[0]["event"], "home-changed");
        assert_eq!(got[1]["id"], 5);
        assert!(
            a.hub
                .answer_ping(&a.browser.id, r#"{"id":"x","ping":true}"#)
        );
        assert_eq!(a.receive(), [json!({ "id": "x", "ok": null })]);
        for broken in ["", "5", "{}", r#"{"id":1,"execute":7}"#] {
            a.hub.answer(&a.browser.id, broken);
            assert!(a.receive()[0]["error"].is_string(), "{broken}");
        }
    }

    #[test]
    fn a_viewer_cannot_change_anything() {
        let (_data, hub) = hub();
        let mut v = Tab::with_role(&hub, "Haus", Access::Viewer);
        for c in msh_core::Registry::standard().list() {
            if c.access == Access::Viewer {
                continue;
            }
            let got = v.run(c.name, json!({}));
            assert_eq!(got.len(), 1, "{}", c.name);
            assert_eq!(
                got[0]["error"],
                format!("'{}' is not available here", c.name)
            );
        }
        v.ok("home_describe", json!({}));
        let mut a = Tab::open(&hub, "Haus");
        a.add_wall();
        assert_eq!(v.receive().len(), 1);
    }

    #[test]
    fn commands_of_the_desktop_are_refused() {
        let (_data, hub) = hub();
        let mut a = Tab::open(&hub, "Haus");
        for c in [
            "home_open",
            "home_new",
            "export_document",
            "export_plan",
            "x",
        ] {
            let got = a.run(c, json!({}));
            assert_eq!(got[0]["error"], format!("'{c}' is not available here"));
        }
    }

    #[test]
    fn a_path_is_refused() {
        let (data, hub) = hub();
        let mut a = Tab::open(&hub, "Haus");
        let target = data.0.join("homes/other.sh3d");
        let got = a.run("home_save", json!({ "path": target }));
        assert_eq!(got[0]["error"], "'path' cannot be used here");
        assert!(!target.exists());
        a.ok("home_save", json!({ "path": null }));
    }

    const PNG: &str = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==";

    /// Uploads the files into one folder; returns how browsers call the first one.
    fn files(hub: &Hub, files: &[(&str, &[u8])]) -> String {
        let mut first: Option<String> = None;
        for (name, data) in files {
            let with = first.as_deref().and_then(|f| f.split('/').nth(1));
            let (path, shown) = hub.folders().new_file_upload(name, with).unwrap();
            std::fs::write(path, data).unwrap();
            first.get_or_insert(shown);
        }
        first.unwrap()
    }

    #[test]
    fn an_import_reads_only_uploaded_files() {
        let (data, hub) = hub();
        let mut a = Tab::open(&hub, "Haus");
        let up = files(&hub, &[("wood.png", b"no picture")]);
        std::fs::write(data.0.join("tmp/loose.png"), "x").unwrap();
        let folder = up.rsplit_once('/').unwrap().0;
        let outside = data.0.join("homes/Haus.sh3d");
        for path in [
            outside.to_str().unwrap(),
            "homes/Haus.sh3d",
            "tmp/../homes/Haus.sh3d",
            &format!("{folder}/../../homes/Haus.sh3d"),
            "tmp/loose.png",
            "tmp",
            folder,
            "",
        ] {
            for (command, param) in [
                ("texture_import", "path"),
                ("furniture_import", "model_path"),
                ("library_import", "path"),
                ("background_image_set", "path"),
            ] {
                let got = a.run(command, json!({ param: path }));
                assert_eq!(got[0]["error"], "the uploaded file is gone", "{path}");
            }
            assert!(hub.stage(path).is_err(), "{path}");
        }
        // What the server downloaded itself is known by the path in its answer
        let own = data.0.canonicalize().unwrap().join("tmp/msh-online/oak");
        std::fs::create_dir_all(&own).unwrap();
        std::fs::write(own.join("oak.zip"), "x").unwrap();
        let shown = hub.without_folder(&own.join("oak.zip").to_string_lossy());
        assert!(shown.starts_with("tmp"), "{shown}");
        hub.folders().file_to_import(&shown).unwrap();
        // The file itself is found; it is no picture
        let got = a.run("texture_import", json!({ "path": up }));
        let error = got[0]["error"].as_str().unwrap();
        assert!(!error.contains("gone"), "{error}");
        let got = a.run("texture_import", json!({ "path": 7 }));
        assert!(got[0]["error"].is_string());
    }

    #[test]
    fn catalog_servers_of_the_user_are_not_asked() {
        let (_data, hub) = hub();
        let mut a = Tab::open(&hub, "Haus");
        // The second one means the same to the reader of the parameters
        for source in [json!("feed"), json!({ "feed": null }), json!(null)] {
            let feed = json!({ "source": source, "kind": "furniture", "url": "x.json" });
            let got = a.run("online_search", feed);
            assert_eq!(got[0]["error"], "'online_search' is not available here");
        }
    }

    /// A list is read as the parameters in their order, without their names.
    #[test]
    fn parameters_without_names_are_refused() {
        let (data, hub) = hub();
        let mut a = Tab::open(&hub, "Haus");
        let target = data.0.join("other.sh3d");
        for (command, params) in [
            ("home_save", json!([target])),
            ("background_image_set", json!([null, target, null, 100])),
            ("online_search", json!(["feed", "furniture", "", target])),
            ("home_describe", json!("x")),
        ] {
            let got = a.run(command, params);
            assert_eq!(got[0]["error"], "the parameters need names", "{command}");
        }
        assert!(!target.exists());
        a.ok("home_describe", json!(null));
    }

    #[test]
    fn a_model_is_shown_with_its_files_before_the_import() {
        let (_data, hub) = hub();
        let obj = b"mtllib box.mtl\nv 0 0 0\nv 1 0 0\nv 0 1 1\nusemtl a\nf 1 2 3\n";
        let mtl = b"newmtl a\nKd 1 0 0\n";
        let up = files(&hub, &[("box.obj", obj), ("box.mtl", mtl)]);
        let staged: Value = serde_json::from_str(&hub.stage(&up).unwrap()).unwrap();
        assert_eq!(staged["files"].as_array().unwrap().len(), 2);
        let address = format!("/stage/{}/box.mtl", staged["id"]);
        assert_eq!(hub.resource(&address).unwrap().data, mtl);
        let e = hub.stage(&files(&hub, &[("box.txt", b"x")])).unwrap_err();
        assert!(matches!(e, Error::Model(_)), "{e}");
    }

    /// Libraries belong to the process: this is the only test that changes them.
    #[test]
    fn libraries_are_known_by_their_place_in_the_data_folder() {
        use base64::Engine;
        let data = Data::of_the_process();
        let hub = data.hub();
        hub.create("Haus", 250.0).unwrap();
        let mut a = Tab::open(&hub, "Haus");
        let mut b = Tab::open(&hub, "Haus");
        let new = json!({ "kind": "textures", "name": "Böden" });
        let library = a.ok("library_create", new)["path"].clone();
        let path = library.as_str().unwrap().replace('\\', "/");
        assert!(path.starts_with("libraries/textures/"), "{path}");
        assert_eq!(events(&b.receive(), "catalog-changed").len(), 1);
        // A page that was away sees that it missed something
        let later = Tab::open(&hub, "Haus").hello["catalog"].as_u64();
        assert_eq!(later, a.hello["catalog"].as_u64().map(|n| n + 1));

        let png = base64::engine::general_purpose::STANDARD.decode(PNG);
        let up = files(&hub, &[("oak.png", &png.unwrap())]);
        let oak = a.ok("texture_import", json!({ "path": up, "library": library }));
        assert_eq!(oak["library"], library);
        let catalog: Value = serde_json::from_str(&hub.catalog("en").unwrap()).unwrap();
        let known = catalog["libraries"].as_array().unwrap();
        let ours = known.iter().find(|l| l["path"] == library).unwrap();
        assert_eq!(ours["editable"], true);
        let items = catalog["items"].as_array().unwrap();
        assert!(items.iter().any(|i| i["id"] == oak["catalog_id"]));

        // The other browser may undo it: the libraries belong to all
        assert_eq!(b.ok("library_undo", json!({}))["undone"], "import");
        for wrong in ["libraries/textures/../x.sh3t", "x", "homes/Haus.sh3d"] {
            let got = a.run("library_remove", json!({ "path": wrong }));
            let error = &got.last().unwrap()["error"];
            assert_eq!(error, "unknown library (see library_list)");
        }
        // Homes keep what they use, and the folders of the server stay unknown
        let listed = a.ok("library_list", json!({})).to_string();
        assert!(listed.contains("libraries"));
        assert!(!listed.contains("msh-tests"), "{listed}");
        a.ok("library_remove", json!({ "path": library }));
    }

    #[test]
    fn no_message_contains_the_data_folder() {
        let (data, hub) = hub();
        let mut a = Tab::open(&hub, "Haus");
        a.add_wall();
        let mut got = a.run("home_save", json!({}));
        assert_eq!(got.last().unwrap()["ok"]["saved"], "Haus.sh3d");
        got.push(view(&hub, "Haus"));
        // Errors name the file as well
        std::fs::remove_dir_all(data.0.join("homes")).unwrap();
        std::fs::write(data.0.join("homes"), "").unwrap();
        got.extend(a.run("home_save", json!({})));
        assert!(got.last().unwrap()["error"].is_string());
        got.push(a.hello.clone());
        got.push(serde_json::from_str(&hub.catalog("en").unwrap()).unwrap());
        let folder = data.0.file_name().unwrap().to_str().unwrap();
        for message in got {
            assert!(!message.to_string().contains(folder), "{message}");
        }
    }

    #[test]
    fn a_browser_that_leaves_makes_a_recovery_copy() {
        let (data, hub) = hub();
        let mut a = Tab::open(&hub, "Haus");
        a.add_wall();
        // Another server stands for the state after a power failure
        assert_eq!(listed(&data.hub(), "Haus")["unsaved"], false);
        a.leave();
        assert_eq!(listed(&data.hub(), "Haus")["unsaved"], true);
    }

    #[test]
    fn an_idle_home_is_unloaded_and_continues() {
        let data = Data::new();
        let hub = data.hub_unloading(Duration::ZERO);
        hub.create("Haus", 250.0).unwrap();
        let mut a = Tab::open(&hub, "Haus");
        a.add_wall();
        // Not while a browser has it open
        hub.unload_idle();
        assert_eq!(view(&hub, "Haus")["canUndo"], true);
        a.leave();
        hub.unload_idle();
        let after = view(&hub, "Haus");
        assert_eq!(
            (&after["canUndo"], &after["modified"]),
            (&json!(false), &json!(true))
        );
        assert_eq!(walls(&hub, "Haus"), 1);
        // A page loads the home before it connects
        hub.unload_idle();
        assert!(hub.host.state("home:Haus").is_none());
    }

    #[test]
    fn a_home_nobody_left_long_ago_stays() {
        let (_data, hub) = hub();
        let mut a = Tab::open(&hub, "Haus");
        a.add_wall();
        a.leave();
        hub.unload_idle();
        // The page was loaded again: undo still works
        let mut a = Tab::open(&hub, "Haus");
        a.ok("edit_undo", json!({}));
        assert_eq!(walls(&hub, "Haus"), 0);
    }

    #[test]
    fn after_a_restart_the_unsaved_state_is_there() {
        let (data, hub) = hub();
        let mut a = Tab::open(&hub, "Haus");
        a.add_wall();
        hub.shut_down();
        assert!(a.hub.browsers.homes().is_empty());
        let next = data.hub();
        assert_eq!(listed(&next, "Haus")["unsaved"], true);
        let mut b = Tab::open(&next, "Haus");
        assert_ne!(a.hello["server"], b.hello["server"]);
        assert_eq!(walls(&next, "Haus"), 1);
        b.ok("home_save", json!({}));
        assert_eq!(listed(&next, "Haus")["unsaved"], false);
        assert_eq!(data.walls("homes/Haus.sh3d"), 1);
    }

    #[test]
    fn a_file_changed_by_hand_is_read_again() {
        let (data, hub) = hub();
        let a = Tab::open(&hub, "Haus");
        a.leave();
        let mut other = Tab::open(&data.hub(), "Haus");
        other.add_wall();
        other.ok("home_save", json!({}));
        assert_eq!(walls(&hub, "Haus"), 1);
        // Unsaved changes are kept
        let mut a = Tab::open(&hub, "Haus");
        a.add_wall();
        a.leave();
        other.ok("home_save", json!({}));
        assert_eq!(walls(&hub, "Haus"), 2);
    }

    #[test]
    fn renaming_moves_open_browsers() {
        let (data, hub) = hub();
        let mut a = Tab::open(&hub, "Haus");
        a.add_wall();
        hub.rename("Haus", "Neu").unwrap();
        let got = a.receive();
        assert_eq!(events(&got, "home-moved"), [json!({ "name": "Neu" })]);
        assert_eq!(events(&got, "home-changed")[0]["path"], "Neu.sh3d");
        a.ok("home_save", json!({}));
        assert_eq!(data.walls("homes/Neu.sh3d"), 1);
        assert!(!data.0.join("homes/Haus.sh3d").exists());
        a.ok("edit_undo", json!({}));
        assert_eq!(listed(&hub, "Neu")["browsers"], 1);
        hub.create("Haus", 250.0).unwrap();
        assert_eq!(hub.rename("Haus", "Neu"), Err(Error::Exists));
    }

    #[test]
    fn renaming_a_closed_home_keeps_its_unsaved_state() {
        let (data, hub) = hub();
        let mut a = Tab::open(&hub, "Haus");
        a.add_wall();
        hub.shut_down();
        let next = data.hub();
        next.rename("Haus", "Neu").unwrap();
        assert_eq!(listed(&next, "Neu")["unsaved"], true);
        assert_eq!(walls(&next, "Neu"), 1);
        next.create("Haus", 250.0).unwrap();
        assert_eq!(listed(&next, "Haus")["unsaved"], false);
    }

    #[test]
    fn replacing_an_open_home_keeps_both_states_in_the_backup() {
        let (data, hub) = hub();
        let mut a = Tab::open(&hub, "Haus");
        a.add_wall();
        a.ok("home_save", json!({}));
        a.add_wall();
        let path = upload(&hub, 300.0);
        hub.upload(&path, "Haus", Conflict::Replace).unwrap();
        assert_eq!(data.walls("backup/Haus.sh3d"), 1);
        assert_eq!(data.walls("backup/Haus (unsaved).sh3d"), 2);
        let got = a.receive();
        assert_eq!(events(&got, "home-replaced").len(), 1);
        let home = &events(&got, "home-changed")[0]["home"];
        assert_eq!(home["walls"], json!([]));
        assert_eq!(home["attrs"]["wall_height"], 300.0);
        assert_eq!(listed(&hub, "Haus")["unsaved"], false);
        a.add_wall();
        assert_eq!(walls(&hub, "Haus"), 1);
    }

    #[test]
    fn an_upload_with_a_taken_name_asks_first() {
        let (_data, hub) = hub();
        let up = |c| hub.upload(&upload(&hub, 300.0), "Haus", c);
        assert_eq!(up(Conflict::Fail), Err(Error::Exists));
        assert_eq!(up(Conflict::Keep), Ok("Haus (2)".into()));
    }

    #[test]
    fn deleting_an_open_home_tells_its_browsers() {
        let (data, hub) = hub();
        let mut a = Tab::open(&hub, "Haus");
        a.add_wall();
        hub.delete("Haus").unwrap();
        let gone = events(&a.receive(), "home-gone");
        assert_eq!(gone, [json!({ "reason": "deleted" })]);
        assert!(a.browser.messages.is_closed());
        assert_eq!(data.walls("backup/Haus.sh3d"), 0);
        assert_eq!(data.walls("backup/Haus (unsaved).sh3d"), 1);
        assert_eq!(hub.view("Haus"), Err(Error::Missing));
        assert!(hub.enter("Haus", Access::Editor).is_err());
        // A new home of this name starts empty
        hub.create("Haus", 250.0).unwrap();
        assert_eq!(walls(&hub, "Haus"), 0);
        assert_eq!(listed(&hub, "Haus")["unsaved"], false);
    }

    #[test]
    fn save_as_of_the_only_browser_keeps_the_history() {
        let (data, hub) = hub();
        let mut a = Tab::open(&hub, "Haus");
        a.add_wall();
        let name = hub.save_as(&a.browser.id, "Variante", Conflict::Fail);
        assert_eq!(name, Ok("Variante".into()));
        let got = a.receive();
        assert_eq!(events(&got, "home-moved"), [json!({ "name": "Variante" })]);
        assert_eq!(view(&hub, "Variante")["modified"], false);
        assert_eq!(data.walls("homes/Variante.sh3d"), 1);
        a.ok("edit_undo", json!({}));
        // The first home is as it was saved
        assert_eq!(listed(&hub, "Haus")["unsaved"], false);
        assert_eq!(walls(&hub, "Haus"), 0);
        assert_eq!(
            hub.save_as(&a.browser.id, "Haus", Conflict::Fail),
            Err(Error::Exists)
        );
        assert_eq!(
            hub.save_as(&a.browser.id, "Variante", Conflict::Replace),
            Ok("Variante".into())
        );
    }

    #[test]
    fn save_as_next_to_another_browser_leaves_it_alone() {
        let (data, hub) = hub();
        let mut a = Tab::open(&hub, "Haus");
        let mut b = Tab::open(&hub, "Haus");
        a.add_wall();
        b.receive();
        hub.save_as(&a.browser.id, "Variante", Conflict::Fail)
            .unwrap();
        assert!(b.receive().is_empty());
        assert_eq!(listed(&hub, "Haus")["unsaved"], true);
        let got = a.receive();
        assert_eq!(events(&got, "home-moved").len(), 1);
        assert_eq!(events(&got, "home-changed")[0]["path"], "Variante.sh3d");
        a.add_wall();
        assert!(b.receive().is_empty());
        assert_eq!((walls(&hub, "Haus"), walls(&hub, "Variante")), (1, 2));
        assert_eq!(data.walls("homes/Variante.sh3d"), 1);
    }

    #[test]
    fn save_as_over_another_home_keeps_a_backup() {
        let (data, hub) = hub();
        hub.create("Ziel", 250.0).unwrap();
        let mut b = Tab::open(&hub, "Ziel");
        b.add_wall();
        let mut a = Tab::open(&hub, "Haus");
        a.add_wall();
        a.add_wall();
        hub.save_as(&a.browser.id, "Ziel", Conflict::Replace)
            .unwrap();
        assert_eq!(data.walls("backup/Ziel (unsaved).sh3d"), 1);
        assert_eq!(events(&b.receive(), "home-replaced").len(), 1);
        assert_eq!(walls(&hub, "Ziel"), 2);
        a.add_wall();
        assert_eq!(b.receive().len(), 1);
        b.leave();
        a.leave();
        // Without a browser, only its unsaved state is in memory
        let mut c = Tab::open(&hub, "Haus");
        c.add_wall();
        hub.save_as(&c.browser.id, "Ziel", Conflict::Replace)
            .unwrap();
        assert_eq!(data.walls("backup/Ziel (unsaved).sh3d"), 3);
        c.ok("edit_undo", json!({}));
        assert_eq!((walls(&hub, "Ziel"), walls(&hub, "Haus")), (0, 0));
    }

    #[test]
    fn discarding_returns_to_the_saved_state() {
        let (data, hub) = hub();
        let mut a = Tab::open(&hub, "Haus");
        a.add_wall();
        hub.discard("Haus").unwrap();
        assert_eq!(events(&a.receive(), "home-changed").len(), 1);
        assert_eq!(walls(&hub, "Haus"), 0);
        assert_eq!(listed(&hub, "Haus")["unsaved"], false);
        // Also of a home that is not open
        a.add_wall();
        hub.shut_down();
        let next = data.hub();
        next.discard("Haus").unwrap();
        assert_eq!(walls(&next, "Haus"), 0);
    }

    #[test]
    fn a_closed_home_can_be_saved() {
        let (data, hub) = hub();
        let mut a = Tab::open(&hub, "Haus");
        a.add_wall();
        hub.shut_down();
        let next = data.hub();
        next.save("Haus").unwrap();
        assert_eq!(data.walls("homes/Haus.sh3d"), 1);
        assert_eq!(listed(&next, "Haus")["unsaved"], false);
    }

    #[test]
    fn a_slow_browser_is_disconnected() {
        let (_data, hub) = hub();
        let mut slow = Tab::open(&hub, "Haus");
        let mut a = Tab::open(&hub, "Haus");
        let wall = a.add_wall();
        for _ in 0..300 {
            a.ok("edit_move", json!({ "ids": [wall], "dx": 1, "dy": 0 }));
        }
        assert_eq!(slow.receive().len(), 256);
        assert!(slow.browser.messages.is_closed());
        assert_eq!(listed(&hub, "Haus")["browsers"], 1);
    }
}
