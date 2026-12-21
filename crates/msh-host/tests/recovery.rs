//! Copies of unsaved homes: when they are written, removed and offered again.

mod common;

use common::{add_wall, host, isolated, run, walls};
use msh_host::Host;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

/// Names of the files in the recovery folder, sorted.
fn files(root: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(root.join("recovery"))
        .map(|dir| {
            dir.map(|e| e.unwrap().file_name().into_string().unwrap())
                .collect()
        })
        .unwrap_or_default();
    names.sort_unstable();
    names
}

fn save(host: &Host, window: &str, path: &Path) {
    run(host, Some(window), "home_save", json!({ "path": path }));
}

#[test]
fn only_changed_homes_get_a_copy() {
    let Some(root) = isolated("only_changed_homes_get_a_copy") else {
        return;
    };
    let (host, _) = host();
    run(&host, Some("main"), "home_describe", json!({}));
    add_wall(&host, Some("home-2"), 0.0);
    save(&host, "home-2", &root.join("saved.sh3d"));
    host.save_recovery_copies();
    assert_eq!(files(&root).len(), 0);
    add_wall(&host, Some("main"), 0.0);
    host.save_recovery_copies();
    let files = files(&root);
    assert_eq!(files.len(), 2, "{files:?}");
    let key = files[0].strip_suffix(".json").unwrap();
    assert_eq!(files[1], format!("{key}.sh3d"));
}

#[test]
fn a_copy_is_written_once_per_change() {
    let Some(root) = isolated("a_copy_is_written_once_per_change") else {
        return;
    };
    let (host, _) = host();
    add_wall(&host, Some("main"), 0.0);
    host.save_recovery_copies();
    let copy = root.join("recovery").join(&files(&root)[1]);
    std::fs::remove_file(&copy).unwrap();
    host.save_recovery_copies();
    assert!(!copy.exists(), "written again without a change");
    add_wall(&host, Some("main"), 100.0);
    host.save_recovery_copies();
    assert!(copy.exists());
}

#[test]
fn a_copy_is_never_half_written() {
    let Some(root) = isolated("a_copy_is_never_half_written") else {
        return;
    };
    let (host, _) = host();
    add_wall(&host, Some("main"), 0.0);
    host.save_recovery_copies();
    // A second name of each file shows whether it is written over or replaced
    let dir = root.join("recovery");
    let before: Vec<_> = files(&root)
        .iter()
        .map(|name| {
            let old = root.join(format!("old-{name}"));
            std::fs::hard_link(dir.join(name), &old).unwrap();
            std::fs::write(&old, "x").unwrap();
            (name.clone(), old)
        })
        .collect();
    assert_eq!(before.len(), 2);
    add_wall(&host, Some("main"), 100.0);
    host.save_recovery_copies();
    for (name, old) in before {
        assert_eq!(std::fs::read(old).unwrap(), b"x", "{name} is written over");
        assert_ne!(std::fs::read(dir.join(name)).unwrap(), b"x");
    }
    assert_eq!(files(&root).len(), 2);
}

#[test]
fn saving_and_closing_remove_the_copy() {
    let Some(root) = isolated("saving_and_closing_remove_the_copy") else {
        return;
    };
    let (host, _) = host();
    for window in ["main", "home-2", "home-3"] {
        add_wall(&host, Some(window), 0.0);
    }
    host.save_recovery_copies();
    assert_eq!(files(&root).len(), 6);
    save(&host, "main", &root.join("saved.sh3d"));
    assert_eq!(files(&root).len(), 4);
    host.close_doc("home-2");
    assert_eq!(files(&root).len(), 2);
    // Another home in the same window
    run(&host, Some("home-3"), "home_new", json!({}));
    assert_eq!(files(&root).len(), 0);
}

#[test]
fn a_recovered_home_keeps_its_path_and_is_unsaved() {
    let Some(root) = isolated("a_recovered_home_keeps_its_path_and_is_unsaved") else {
        return;
    };
    let original = root.join("my house.sh3d");
    let (before, _) = host();
    add_wall(&before, Some("main"), 0.0);
    save(&before, "main", &original);
    add_wall(&before, Some("main"), 100.0);
    before.save_recovery_copies();
    drop(before);

    // The next start of the program
    let (host, windows) = host();
    let found = host.recovery_list();
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].path.as_ref(), Some(&original));
    let view = host.recovery_open("main", &found[0].key).unwrap();
    assert_eq!((view.path.as_ref(), view.modified), (Some(&original), true));
    assert_eq!(walls(&host, "main"), 2);
    let events = windows.take();
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].payload["id"], view.id);
    // Saved to its original file, the copy is not needed any more
    run(&host, Some("main"), "home_save", json!({}));
    assert_eq!(files(&root).len(), 0);
}

#[test]
fn copies_of_open_homes_are_not_offered() {
    let Some(_root) = isolated("copies_of_open_homes_are_not_offered") else {
        return;
    };
    let (first, _) = host();
    add_wall(&first, Some("main"), 0.0);
    first.save_recovery_copies();
    assert_eq!(first.recovery_list().len(), 0);
    let (second, _) = host();
    assert_eq!(second.recovery_list().len(), 1);
}

/// Written by the app before there was a `msh-host`.
#[test]
fn a_copy_of_an_earlier_version_is_found() {
    let Some(root) = isolated("a_copy_of_an_earlier_version_is_found") else {
        return;
    };
    let dir = root.join("recovery");
    std::fs::create_dir_all(&dir).unwrap();
    let (writer, _) = host();
    add_wall(&writer, Some("main"), 0.0);
    let key = "3b1f8a52-7c1e-4d55-9a0f-0a4c6f1d2e3b";
    save(&writer, "main", &dir.join(format!("{key}.sh3d")));
    let info = format!(
        r#"{{ "key": "{key}", "name": "Haus", "path": "C:\\Homes\\Haus.sh3d", "savedAt": 1765000000 }}"#
    );
    std::fs::write(dir.join(format!("{key}.json")), info).unwrap();
    // Without its home, a description is nothing to offer
    std::fs::write(
        dir.join("lost.json"),
        r#"{ "key": "lost", "name": null, "path": null, "savedAt": 1 }"#,
    )
    .unwrap();

    let (host, _) = host();
    let found: Value = serde_json::to_value(host.recovery_list()).unwrap();
    assert_eq!(
        found,
        json!([{
            "key": key,
            "name": "Haus",
            "path": r"C:\Homes\Haus.sh3d",
            "savedAt": 1_765_000_000,
        }])
    );
    let view = host.recovery_open("main", key).unwrap();
    assert_eq!(view.path, Some(PathBuf::from(r"C:\Homes\Haus.sh3d")));
    assert_eq!(walls(&host, "main"), 1);
}

#[test]
fn discarded_copies_are_gone() {
    let Some(root) = isolated("discarded_copies_are_gone") else {
        return;
    };
    let (before, _) = host();
    add_wall(&before, Some("main"), 0.0);
    before.save_recovery_copies();
    let (host, _) = host();
    let key = host.recovery_list()[0].key.clone();
    host.recovery_discard(&key).unwrap();
    assert_eq!(files(&root).len(), 0);
    assert_eq!(host.recovery_list().len(), 0);
}

/// On a server the key comes from a browser.
#[test]
fn keys_with_a_path_are_refused() {
    let Some(root) = isolated("keys_with_a_path_are_refused") else {
        return;
    };
    let (host, _) = host();
    std::fs::create_dir_all(root.join("recovery").join("a")).unwrap();
    let victims = [
        root.join("x.sh3d"),
        root.join("x.json"),
        root.join("recovery").join("a").join("b.sh3d"),
        root.join("recovery").join(".sh3d"),
    ];
    for v in &victims {
        std::fs::write(v, "keep").unwrap();
    }
    for key in [r"..\x", "../x", "a/b", r"a\b", "", "..", "C:x"] {
        assert_eq!(
            host.recovery_discard(key).unwrap_err(),
            "invalid recovery key",
            "{key}"
        );
        assert_eq!(
            host.recovery_open("main", key).err().unwrap(),
            "invalid recovery key",
            "{key}"
        );
    }
    // A manipulated description does not lead out of the folder either
    std::fs::write(
        root.join("recovery").join("evil.json"),
        r#"{ "key": "../x", "name": null, "path": null, "savedAt": 1 }"#,
    )
    .unwrap();
    assert_eq!(host.recovery_list().len(), 0);
    assert!(victims.iter().all(|v| v.exists()));
}

#[test]
fn a_failed_copy_is_tried_again() {
    let Some(root) = isolated("a_failed_copy_is_tried_again") else {
        return;
    };
    let in_the_way = root.join("recovery");
    std::fs::write(&in_the_way, "").unwrap();
    let (host, _) = host();
    add_wall(&host, Some("main"), 0.0);
    host.save_recovery_copies();
    std::fs::remove_file(&in_the_way).unwrap();
    host.save_recovery_copies();
    assert_eq!(files(&root).len(), 2);
}

/// Else the next start would offer a state older than the saved home.
#[test]
fn saving_removes_a_copy_that_is_being_written() {
    let Some(root) = isolated("saving_removes_a_copy_that_is_being_written") else {
        return;
    };
    let (host, _) = host();
    let path = root.join("saved.sh3d");
    // Copies of the saved home; those of the other homes stay
    let copies = || {
        files(&root)
            .into_iter()
            .filter(|f| f.ends_with(".json"))
            .filter_map(|f| std::fs::read_to_string(root.join("recovery").join(f)).ok())
            .filter(|text| text.contains("saved.sh3d"))
            .count()
    };
    add_wall(&host, Some("main"), 0.0);
    save(&host, "main", &path);
    let mut left_behind = 0;
    for i in 1..=30 {
        // Writing the copies of the other homes takes a while
        for other in ["home-2", "home-3", "home-4", "home-5"] {
            add_wall(&host, Some(other), f64::from(i));
        }
        add_wall(&host, Some("main"), f64::from(i));
        std::thread::scope(|s| {
            s.spawn(|| host.save_recovery_copies());
            std::thread::sleep(std::time::Duration::from_millis(1));
            save(&host, "main", &path);
        });
        left_behind += copies();
    }
    assert_eq!(left_behind, 0);
}
