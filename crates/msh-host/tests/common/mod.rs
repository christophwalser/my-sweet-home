//! Windows for the tests of `msh-host` (`mod common;` in a test file).
#![allow(dead_code)]

use msh_host::{Host, Windows};
use serde_json::{Value, json};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

/// An event a window got (`window`: `None` for events to all windows).
#[derive(Debug, Clone)]
pub struct Event {
    pub window: Option<String>,
    pub name: String,
    pub payload: Value,
}

#[derive(Default)]
struct State {
    open: Vec<String>,
    events: Vec<Event>,
    broken: bool,
}

/// Records what is sent to the windows. Windows can be opened and closed.
#[derive(Clone, Default)]
pub struct TestWindows(Arc<Mutex<State>>);

impl TestWindows {
    pub fn open(&self, window: &str) {
        self.0.lock().unwrap().open.push(window.into());
    }

    pub fn close(&self, window: &str) {
        self.0.lock().unwrap().open.retain(|w| w != window);
    }

    /// Sending to any window fails from now on.
    pub fn break_down(&self) {
        self.0.lock().unwrap().broken = true;
    }

    /// The events since the last call.
    pub fn take(&self) -> Vec<Event> {
        std::mem::take(&mut self.0.lock().unwrap().events)
    }
}

impl Windows for TestWindows {
    fn is_open(&self, window: &str) -> bool {
        self.0.lock().unwrap().open.iter().any(|w| w == window)
    }

    fn send(&self, window: &str, event: &str, json: String) -> Result<(), String> {
        let mut s = self.0.lock().unwrap();
        if s.broken {
            return Err("the window is gone".into());
        }
        s.events.push(Event {
            window: Some(window.into()),
            name: event.into(),
            payload: serde_json::from_str(&json).unwrap(),
        });
        Ok(())
    }

    fn send_all(&self, event: &str, json: String) -> Result<(), String> {
        self.0.lock().unwrap().events.push(Event {
            window: None,
            name: event.into(),
            payload: serde_json::from_str(&json).unwrap(),
        });
        Ok(())
    }
}

/// A host with an open window `main`.
pub fn host() -> (Arc<Host>, TestWindows) {
    let windows = TestWindows::default();
    windows.open("main");
    (Host::new(windows.clone()), windows)
}

/// Runs a command that must succeed.
pub fn run(host: &Host, window: Option<&str>, command: &str, params: Value) -> Value {
    host.execute(window, command, params)
        .unwrap_or_else(|e| panic!("{command} failed: {e}"))
}

/// Adds a wall and returns its ID.
pub fn add_wall(host: &Host, window: Option<&str>, y: f64) -> String {
    let wall = json!({ "x_start": 0, "y_start": y, "x_end": 300, "y_end": y });
    run(host, window, "wall_add", wall)["id"]
        .as_str()
        .unwrap()
        .to_owned()
}

/// Number of walls of the home in a window.
pub fn walls(host: &Host, window: &str) -> usize {
    host.current(Some(window)).unwrap().home.walls.len()
}

/// Runs the calling test again in a child process whose data folder (`MSH_DATA_DIR`) is a
/// fresh temporary folder, so the test does not touch the data of the user. Returns `None` in
/// the parent (after the child passed) and the folder in the child:
///
/// `let Some(root) = common::isolated("test_fn_name") else { return };`
pub fn isolated(test: &str) -> Option<PathBuf> {
    const CHILD: &str = "MSH_TEST_ISOLATED_CHILD";
    if std::env::var_os(CHILD).is_some_and(|t| t == test) {
        let root = PathBuf::from(std::env::var_os("MSH_DATA_DIR").unwrap());
        // Tells the parent that the test really ran
        std::fs::write(root.join("child-ran"), "").unwrap();
        return Some(root);
    }
    let root = std::env::temp_dir()
        .join("msh-tests")
        .join(format!("host-{test}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    let output = std::process::Command::new(std::env::current_exe().unwrap())
        .args([test, "--exact", "--nocapture"])
        .env(CHILD, test)
        .env("MSH_DATA_DIR", &root)
        .env("MSH_CATALOG_DIR", root.join("no-bundled-catalog"))
        .env("ProgramFiles", &root)
        .env("ProgramFiles(x86)", &root)
        .env_remove("MSH_CATALOG_SETTINGS")
        .output()
        .unwrap();
    let ran = root.join("child-ran").exists();
    let _ = std::fs::remove_dir_all(&root);
    assert!(
        output.status.success(),
        "{test} failed in its child process:\n{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(ran, "{test} did not run in its child process");
    None
}
