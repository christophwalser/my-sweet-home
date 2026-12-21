//! Open homes: which window gets which event, and which home a command works on.

mod common;

use common::{add_wall, host, isolated, run, walls};
use msh_host::{CATALOG_CHANGED_EVENT, HOME_CHANGED_EVENT};
use serde_json::{Value, json};

fn keys(v: &Value) -> Vec<&str> {
    let mut keys: Vec<&str> = v.as_object().unwrap().keys().map(String::as_str).collect();
    keys.sort_unstable();
    keys
}

#[test]
fn the_first_change_sends_the_whole_home_and_later_ones_only_the_changes() {
    let (host, windows) = host();
    run(&host, Some("main"), "home_new", json!({ "name": "A" }));
    add_wall(&host, Some("main"), 0.0);
    add_wall(&host, Some("main"), 200.0);
    let events = windows.take();
    assert_eq!(events.len(), 3);
    for e in &events {
        assert_eq!(e.window.as_deref(), Some("main"));
        assert_eq!(e.name, HOME_CHANGED_EVENT);
    }
    let [full, first, second] = [&events[0].payload, &events[1].payload, &events[2].payload];
    assert_eq!(full["home"]["attrs"]["name"], "A");
    assert!(full.get("changes").is_none());
    for (before, patch) in [(full, first), (first, second)] {
        assert!(patch.get("home").is_none());
        assert_eq!(patch["base"], before["seq"]);
        assert_eq!(patch["id"], full["id"]);
        assert_eq!(
            patch["changes"]["lists"]["walls"]["changed"]
                .as_array()
                .unwrap()
                .len(),
            1
        );
    }
}

/// The frontend reads these fields (`app/src/api.ts`).
#[test]
fn the_events_keep_their_fields() {
    let (host, windows) = host();
    run(&host, Some("main"), "home_new", json!({}));
    add_wall(&host, Some("main"), 0.0);
    let events = windows.take();
    assert_eq!(
        keys(&events[0].payload),
        [
            "cameraMoves",
            "canRedo",
            "canUndo",
            "doorsteps",
            "home",
            "id",
            "modified",
            "path",
            "redoHistory",
            "roomFloors",
            "seq",
            "undoHistory",
            "wallShapes",
        ]
    );
    assert_eq!(
        keys(&events[1].payload),
        [
            "base",
            "cameraMoves",
            "canRedo",
            "canUndo",
            "changes",
            "id",
            "modified",
            "path",
            "redoHistory",
            "seq",
            "undoHistory",
        ]
    );
}

#[test]
fn a_3d_window_gets_the_changes_only_while_it_is_open() {
    let (host, windows) = host();
    let to = |events: Vec<common::Event>| -> Vec<String> {
        events.into_iter().filter_map(|e| e.window).collect()
    };
    add_wall(&host, Some("main"), 0.0);
    assert_eq!(to(windows.take()), ["main"]);
    windows.open("view3d-main");
    // Also when the 3D window itself runs the command
    add_wall(&host, Some("view3d-main"), 100.0);
    let events = windows.take();
    assert_eq!(events[0].payload, events[1].payload);
    assert_eq!(to(events), ["main", "view3d-main"]);
    windows.close("view3d-main");
    add_wall(&host, Some("main"), 200.0);
    assert_eq!(to(windows.take()), ["main"]);
    assert_eq!(walls(&host, "main"), 3);
}

#[test]
fn a_failing_window_does_not_fail_the_command() {
    let (host, windows) = host();
    windows.break_down();
    add_wall(&host, Some("main"), 0.0);
    assert_eq!(walls(&host, "main"), 1);
}

#[test]
fn commands_without_a_window_go_to_the_home_focused_last() {
    let (host, windows) = host();
    windows.open("home-2");
    add_wall(&host, None, 0.0);
    assert_eq!(walls(&host, "main"), 1);
    // A 3D window stands for its home
    host.set_focused("view3d-home-2");
    add_wall(&host, None, 0.0);
    add_wall(&host, None, 100.0);
    assert_eq!((walls(&host, "main"), walls(&host, "home-2")), (1, 2));
    assert_eq!(host.focused(), "home-2");
}

#[test]
fn the_clipboard_is_shared_by_all_homes() {
    let (host, _) = host();
    let wall = add_wall(&host, Some("main"), 0.0);
    run(&host, Some("main"), "edit_copy", json!({ "ids": [wall] }));
    run(&host, Some("home-2"), "edit_paste", json!({}));
    assert_eq!((walls(&host, "main"), walls(&host, "home-2")), (1, 1));
}

#[test]
fn opening_another_home_gives_it_a_new_id() {
    let (host, windows) = host();
    add_wall(&host, Some("main"), 0.0);
    let before = host.current(Some("main")).unwrap().id;
    run(&host, Some("main"), "home_new", json!({}));
    let after = host.current(Some("main")).unwrap().id;
    assert_ne!(before, after);
    // The window has nothing of the new home yet
    let last = windows.take().pop().unwrap();
    assert_eq!(last.payload["id"], after);
    assert!(last.payload.get("home").is_some());
}

#[test]
fn undo_is_sent_and_reading_is_not() {
    let (host, windows) = host();
    add_wall(&host, Some("main"), 0.0);
    windows.take();
    run(&host, Some("main"), "home_describe", json!({}));
    assert_eq!(windows.take().len(), 0);
    run(&host, Some("main"), "edit_undo", json!({}));
    assert_eq!(windows.take().len(), 1);
    assert_eq!(walls(&host, "main"), 0);
}

#[test]
fn failed_and_unknown_commands_send_nothing() {
    let (host, windows) = host();
    assert!(
        host.execute(Some("main"), "edit_delete", json!({ "ids": ["x"] }))
            .is_err()
    );
    assert_eq!(
        host.execute(Some("main"), "nope", json!({})).unwrap_err(),
        "unknown command 'nope'"
    );
    assert_eq!(windows.take().len(), 0);
}

#[test]
fn a_closed_home_is_gone() {
    let (host, _) = host();
    add_wall(&host, Some("main"), 0.0);
    host.close_doc("main");
    assert!(host.current(Some("main")).is_none());
}

#[test]
fn library_commands_tell_all_windows() {
    let Some(_root) = isolated("library_commands_tell_all_windows") else {
        return;
    };
    let (host, windows) = host();
    run(
        &host,
        None,
        "library_create",
        json!({ "kind": "furniture", "name": "Shop" }),
    );
    let events = windows.take();
    assert_eq!(events.len(), 1);
    assert_eq!(
        (events[0].window.as_deref(), events[0].name.as_str()),
        (None, CATALOG_CHANGED_EVENT)
    );
    assert!(
        host.libraries()
            .paths
            .iter()
            .any(|p| p.ends_with("Shop.sh3f"))
    );
}
