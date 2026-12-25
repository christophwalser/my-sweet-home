//! Homes shared by several browsers: they belong to no window, and every browser is told who
//! changed them.

mod common;

use common::{TestWindows, isolated};
use msh_host::{Host, Windows};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

const HOME: &str = "home:Haus";

fn shared() -> (Arc<Host>, TestWindows) {
    let windows = TestWindows::default();
    (Host::new_shared(windows.clone()), windows)
}

/// Writes a home with one wall and returns its path.
fn write_home(root: &Path, name: &str) -> PathBuf {
    let path = root.join(format!("{name}.sh3d"));
    let (host, _) = common::host();
    common::add_wall(&host, Some("main"), 0.0);
    common::run(&host, Some("main"), "home_save", json!({ "path": path }));
    path
}

fn open(host: &Host, path: &Path) {
    let shown = path.file_name().unwrap().to_str().unwrap();
    host.open_file(HOME, path, shown).unwrap();
}

fn add_wall(host: &Host, by: Option<&str>, y: f64) -> String {
    let wall = json!({ "x_start": 0, "y_start": y, "x_end": 300, "y_end": y });
    host.execute_as(HOME, by, "wall_add", wall).unwrap()["id"]
        .as_str()
        .unwrap()
        .to_owned()
}

fn walls(host: &Host) -> usize {
    host.current(Some(HOME)).unwrap().home.walls.len()
}

#[test]
fn a_command_for_a_home_that_is_not_open_fails() {
    let (host, windows) = shared();
    let e = host
        .execute_as(HOME, None, "home_describe", json!({}))
        .unwrap_err();
    assert_eq!(e, "the home is not open");
    assert!(!host.is_open(HOME));
    assert!(windows.take().is_empty());
}

#[test]
fn libraries_do_not_wait_for_the_homes() {
    let Some(root) = isolated("libraries_do_not_wait_for_the_homes") else {
        return;
    };
    let path = write_home(&root, "Haus");
    let (host, windows) = shared();
    open(&host, &path);
    let (working, works) = std::sync::mpsc::channel();
    let (go, wait) = std::sync::mpsc::channel::<()>();
    let busy = host.clone();
    // No command can use a home meanwhile
    let homes = std::thread::spawn(move || {
        busy.move_doc(HOME, HOME, &path, "Haus", || {
            working.send(()).unwrap();
            wait.recv().map_err(|_| ())
        })
    });
    works.recv().unwrap();
    windows.take();
    let (done, answer) = std::sync::mpsc::channel();
    let other = host.clone();
    std::thread::spawn(move || {
        let new = json!({ "kind": "furniture", "name": "Test" });
        done.send(other.execute_as(HOME, Some("b1"), "library_create", new))
    });
    let created = answer.recv_timeout(Duration::from_secs(20)).unwrap();
    assert!(created.unwrap()["path"].is_string());
    let events = windows.take();
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].name, "catalog-changed");
    go.send(()).unwrap();
    homes.join().unwrap().unwrap();
}

#[test]
fn an_update_names_who_ran_the_command() {
    let Some(root) = isolated("an_update_names_who_ran_the_command") else {
        return;
    };
    let path = write_home(&root, "Haus");
    let (host, windows) = shared();
    open(&host, &path);
    for by in ["b1", "b2"] {
        add_wall(&host, Some(by), 100.0);
        let events = windows.take();
        assert_eq!(events.len(), 1);
        // The browsers load the whole home themselves
        assert!(events[0].payload.get("home").is_none());
        assert_eq!(events[0].payload["by"], by);
    }
    add_wall(&host, None, 200.0);
    assert!(windows.take()[0].payload.get("by").is_none());
}

/// Sends slowly, so that the updates of simultaneous commands could overtake each other.
#[derive(Clone, Default)]
struct SlowWindows(Arc<Mutex<Vec<u64>>>);

impl Windows for SlowWindows {
    fn is_open(&self, _: &str) -> bool {
        false
    }
    fn send(&self, _: &str, _: &str, json: String) -> Result<(), String> {
        let seq = serde_json::from_str::<Value>(&json).unwrap()["seq"]
            .as_u64()
            .unwrap();
        std::thread::sleep(Duration::from_micros(seq * 7919 % 2000));
        self.0.lock().unwrap().push(seq);
        Ok(())
    }
    fn send_all(&self, _: &str, _: String) -> Result<(), String> {
        Ok(())
    }
}

#[test]
fn updates_of_simultaneous_commands_arrive_in_order() {
    let Some(root) = isolated("updates_of_simultaneous_commands_arrive_in_order") else {
        return;
    };
    let path = write_home(&root, "Haus");
    let windows = SlowWindows::default();
    let host = Host::new_shared(windows.clone());
    open(&host, &path);
    let wall = add_wall(&host, None, 50.0);
    std::thread::scope(|s| {
        for _ in 0..8 {
            s.spawn(|| {
                for _ in 0..25 {
                    let step = json!({ "ids": [wall], "dx": 1, "dy": 0 });
                    host.execute_as(HOME, None, "edit_move", step).unwrap();
                }
            });
        }
    });
    let seqs = windows.0.lock().unwrap().clone();
    assert_eq!(seqs, (1..=201).collect::<Vec<u64>>());
}

#[test]
fn a_shared_home_shows_its_name_not_its_path() {
    let Some(root) = isolated("a_shared_home_shows_its_name_not_its_path") else {
        return;
    };
    let path = write_home(&root, "Haus");
    let (host, windows) = shared();
    open(&host, &path);
    add_wall(&host, None, 100.0);
    add_wall(&host, None, 200.0);
    host.execute_as(HOME, None, "home_save", json!({})).unwrap();
    let mut sent: Vec<Value> = windows.take().into_iter().map(|e| e.payload).collect();
    sent.push(serde_json::to_value(host.current(Some(HOME)).unwrap()).unwrap());
    assert_eq!(sent.len(), 4);
    let folder = root.file_name().unwrap().to_str().unwrap();
    for json in sent {
        assert_eq!(json["path"], "Haus.sh3d");
        assert!(!json.to_string().contains(folder));
    }
}

#[test]
fn a_moved_home_keeps_its_undo_history() {
    let Some(root) = isolated("a_moved_home_keeps_its_undo_history") else {
        return;
    };
    let path = write_home(&root, "Haus");
    let (host, windows) = shared();
    open(&host, &path);
    add_wall(&host, None, 100.0);
    let state = host.state(HOME).unwrap();
    windows.take();
    let to = root.join("Neu.sh3d");
    let busy = host.move_doc(HOME, "home:Neu", &to, "Neu.sh3d", || Err("busy"));
    assert_eq!(busy, Err("busy"));
    assert_eq!(host.state(HOME), Some(state));
    host.move_doc(HOME, "home:Neu", &to, "Neu.sh3d", || {
        std::fs::rename(&path, &to)
    })
    .unwrap();
    assert!(!host.is_open(HOME));
    let events = windows.take();
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].window.as_deref(), Some("home:Neu"));
    assert_eq!(events[0].payload["path"], "Neu.sh3d");
    assert_eq!(host.state("home:Neu"), Some((state.0, state.1 + 1)));
    host.execute_as("home:Neu", None, "edit_undo", json!({}))
        .unwrap();
    host.execute_as("home:Neu", None, "home_save", json!({}))
        .unwrap();
    assert!(to.exists() && !path.exists());
}

#[test]
fn a_copy_leaves_the_home_as_it_is() {
    let Some(root) = isolated("a_copy_leaves_the_home_as_it_is") else {
        return;
    };
    let path = write_home(&root, "Haus");
    let (host, windows) = shared();
    open(&host, &path);
    add_wall(&host, None, 100.0);
    windows.take();
    let copy = root.join("Kopie.sh3d");
    host.save_copy(HOME, &copy).unwrap();
    assert!(host.is_modified(HOME) && windows.take().is_empty());
    let saved = |p: &Path| msh_core::Document::open(p).unwrap().home().walls.len();
    assert_eq!((saved(&copy), saved(&path)), (2, 1));
}

#[test]
fn an_unloaded_home_continues_with_its_unsaved_changes() {
    let Some(root) = isolated("an_unloaded_home_continues_with_its_unsaved_changes") else {
        return;
    };
    let path = write_home(&root, "Haus");
    let (host, _) = shared();
    open(&host, &path);
    add_wall(&host, None, 100.0);
    assert!(host.is_modified(HOME));
    assert!(host.unload(HOME));
    assert!(!host.is_open(HOME));
    assert!(host.unsaved_paths().contains(&path));

    // Also after a restart
    for host in [host, shared().0] {
        open(&host, &path);
        assert!(host.is_modified(HOME));
        assert_eq!(walls(&host), 2);
        assert!(host.unload(HOME));
    }
    let (host, _) = shared();
    open(&host, &path);
    host.execute_as(HOME, None, "home_save", json!({})).unwrap();
    assert!(host.unsaved_paths().is_empty());
    assert!(host.unload(HOME));
    open(&host, &path);
    assert!(!host.is_modified(HOME));
    assert_eq!(walls(&host), 2);
}

#[test]
fn a_home_that_cannot_be_kept_stays_in_memory() {
    let Some(root) = isolated("a_home_that_cannot_be_kept_stays_in_memory") else {
        return;
    };
    let path = write_home(&root, "Haus");
    std::fs::write(root.join("recovery"), "in the way").unwrap();
    let (host, _) = shared();
    open(&host, &path);
    add_wall(&host, None, 100.0);
    assert!(!host.unload(HOME));
    assert_eq!(walls(&host), 2);
}

#[test]
fn reopening_returns_to_the_saved_state() {
    let Some(root) = isolated("reopening_returns_to_the_saved_state") else {
        return;
    };
    let path = write_home(&root, "Haus");
    let (host, windows) = shared();
    open(&host, &path);
    add_wall(&host, None, 100.0);
    host.save_recovery_copies();
    let before = host.state(HOME).unwrap();
    windows.take();
    host.reopen_file(HOME, &path, "Haus.sh3d").unwrap();
    assert_eq!(walls(&host), 1);
    assert!(!host.is_modified(HOME));
    assert!(host.unsaved_paths().is_empty());
    assert_ne!(host.state(HOME).unwrap().0, before.0);
    let events = windows.take();
    assert_eq!(events.len(), 1);
    assert_eq!(
        events[0].payload["home"]["walls"].as_array().unwrap().len(),
        1
    );
}

#[test]
fn copies_follow_a_renamed_home() {
    let Some(root) = isolated("copies_follow_a_renamed_home") else {
        return;
    };
    let path = write_home(&root, "Haus");
    let (host, _) = shared();
    open(&host, &path);
    add_wall(&host, None, 100.0);
    assert!(host.recovery_file(&path).is_none());
    assert!(host.unload(HOME));
    let copy = host.recovery_file(&path).unwrap();
    assert!(copy.is_file());
    let to = root.join("Neu.sh3d");
    std::fs::rename(&path, &to).unwrap();
    host.recovery_moved(&path, &to);
    assert_eq!(host.recovery_file(&to), Some(copy));
    assert!(host.recovery_file(&path).is_none());
    open(&host, &to);
    assert_eq!(walls(&host), 2);
    host.recovery_removed(&to);
    assert!(host.recovery_file(&to).is_none());
}
