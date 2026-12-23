//! Models and textures for the windows, and the catalog they choose from.

mod common;

use common::{host, isolated, run};
use msh_core::Document;
use msh_format::ContentEntry;
use msh_host::Host;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

const PNG: [u8; 8] = [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];

/// Opens a home with the given files in `main` and returns its ID.
fn open_with(host: &Host, files: &[(&str, &[u8])]) -> u32 {
    let mut doc = Document::default();
    doc.file.contents = files
        .iter()
        .map(|(name, data)| ContentEntry {
            name: (*name).into(),
            data: data.to_vec(),
        })
        .collect();
    host.install_doc("main", doc, None).id
}

/// Writes a flat square as OBJ model.
fn write_model(dir: &Path) -> PathBuf {
    let path = dir.join("box.obj");
    std::fs::write(
        &path,
        "v 0 0 0\nv 40 0 0\nv 40 40 0\nv 0 40 20\nf 1 2 3\nf 1 3 4\n",
    )
    .unwrap();
    path
}

/// Creates a furniture library of the user with one piece and returns its path.
fn library(host: &Host, root: &Path, name: &str, piece: &str) -> PathBuf {
    let created = run(
        host,
        None,
        "library_create",
        json!({ "kind": "furniture", "name": name }),
    );
    let path = PathBuf::from(created["path"].as_str().unwrap());
    run(
        host,
        None,
        "furniture_import",
        json!({ "model_path": write_model(root), "name": piece, "library": path }),
    );
    path
}

/// The catalog, reduced to the library at `path`: libraries installed on the computer are
/// listed as well.
fn catalog(host: &Host, path: &Path) -> Value {
    let mut all = serde_json::to_value(host.catalog("en")).unwrap();
    let mut keep = |list: &str, field: &str, wanted: &Value| {
        all[list]
            .as_array_mut()
            .unwrap()
            .retain(|e| &e[field] == wanted);
        all[list][0].clone()
    };
    let index = keep("libraries", "path", &json!(path))["index"].clone();
    keep("items", "library", &index);
    all
}

#[test]
fn names_with_spaces_and_umlauts_are_found() {
    let (host, _) = host();
    let id = open_with(&host, &[("2/grüner Stuhl.obj", b"v 0 0 0")]);
    let r = host
        .resource(&format!("/doc/{id}/2/gr%C3%BCner%20Stuhl.obj"))
        .unwrap();
    assert_eq!(r.data, b"v 0 0 0");
    assert_eq!(r.content_type, "text/plain");
}

#[test]
fn files_without_a_known_ending_are_told_by_their_content() {
    let (host, _) = host();
    let id = open_with(&host, &[("0", &PNG), ("1", b"something")]);
    let kind = |entry: &str| {
        host.resource(&format!("/doc/{id}/{entry}"))
            .unwrap()
            .content_type
    };
    assert_eq!(kind("0"), "image/png");
    assert_eq!(kind("1"), "application/octet-stream");
}

#[test]
fn missing_entries_come_from_the_libraries() {
    let Some(root) = isolated("missing_entries_come_from_the_libraries") else {
        return;
    };
    let (host, _) = host();
    let path = library(&host, &root, "Shop", "Shelf");
    let id = open_with(&host, &[]);
    let catalog = catalog(&host, &path);
    let model = catalog["items"][0]["model"].as_str().unwrap();
    let from_doc = host.resource(&format!("/doc/{id}/{model}")).unwrap();
    let from_lib = host
        .resource(&format!(
            "/lib/{}/{model}",
            catalog["libraries"][0]["index"]
        ))
        .unwrap();
    assert!(!from_lib.data.is_empty());
    assert_eq!(from_doc.data, from_lib.data);
}

/// Resources of a home can change while it is edited, library files do not.
#[test]
fn resources_of_a_home_are_not_cached() {
    let Some(root) = isolated("resources_of_a_home_are_not_cached") else {
        return;
    };
    let (host, _) = host();
    let staged = host.stage(&write_model(&root)).unwrap();
    let id = open_with(&host, &[("0", &PNG)]);
    let cache = |path: String| host.resource(&path).unwrap().cache_control;
    assert_eq!(cache(format!("/doc/{id}/0")), "no-cache");
    assert_eq!(
        cache(format!("/stage/{}/{}", staged.id, staged.main)),
        "max-age=3600"
    );
}

#[test]
fn unknown_addresses_give_nothing() {
    let Some(_root) = isolated("unknown_addresses_give_nothing") else {
        return;
    };
    let (host, _) = host();
    let id = open_with(&host, &[("0", &PNG)]);
    for path in [
        String::new(),
        "/".into(),
        "/doc".into(),
        format!("/doc/{id}"),
        format!("/doc/{id}/1"),
        format!("/doc/{}/0", id + 1),
        // The same number in 32 bits
        format!("/doc/{}/0", u64::from(id) + (1 << 32)),
        "/doc/x/0".into(),
        "/doc/-1/0".into(),
        format!("/other/{id}/0"),
        "/lib/99/icon.png".into(),
        "/lib/0/no-such-model.obj".into(),
        "/stage/1/model.obj".into(),
        format!("/doc/{id}/%"),
        format!("/doc/{id}/%zz"),
        format!("/doc/{id}/%€"),
        format!("/doc/{id}/../0"),
    ] {
        assert!(host.resource(&path).is_none(), "{path}");
    }
}

#[test]
fn hidden_libraries_are_marked_and_chosen_categories_used() {
    let Some(root) = isolated("hidden_libraries_are_marked_and_chosen_categories_used") else {
        return;
    };
    let (host, _) = host();
    let path = library(&host, &root, "Shop", "Shelf");
    let before = catalog(&host, &path);
    assert_eq!(before["errors"], json!([]));
    assert_eq!(before["libraries"][0]["hidden"], false);
    assert_eq!(before["libraries"][0]["editable"], true);
    let item = &before["items"][0];
    assert_eq!(item["name"], "Shelf");
    run(
        &host,
        None,
        "catalog_set_category",
        json!({ "catalog_id": item["id"], "category": "Storage" }),
    );
    run(
        &host,
        None,
        "library_set_visible",
        json!({ "path": path, "visible": false }),
    );
    let after = catalog(&host, &path);
    assert_eq!(after["libraries"][0]["hidden"], true);
    assert_eq!(after["items"][0]["category"], "Storage");
}

/// The frontend reads these fields (`app/src/api.ts`).
#[test]
fn the_catalog_keeps_its_fields() {
    let Some(root) = isolated("the_catalog_keeps_its_fields") else {
        return;
    };
    let (host, _) = host();
    let path = library(&host, &root, "Shop", "Shelf");
    let keys = |v: &Value| -> Vec<String> {
        let mut keys: Vec<String> = v.as_object().unwrap().keys().cloned().collect();
        keys.sort_unstable();
        keys
    };
    let catalog = catalog(&host, &path);
    assert_eq!(keys(&catalog), ["errors", "items", "libraries"]);
    assert_eq!(
        keys(&catalog["libraries"][0]),
        [
            "editable", "hidden", "index", "kind", "license", "name", "path"
        ]
    );
    assert_eq!(
        keys(&catalog["items"][0]),
        [
            "category",
            "creator",
            "depth",
            "doorOrWindow",
            "height",
            "icon",
            "id",
            "index",
            "kind",
            "library",
            "license",
            "model",
            "name",
            "tags",
            "width",
        ]
    );
    let staged = serde_json::to_value(host.stage(&write_model(&root)).unwrap()).unwrap();
    assert_eq!(
        keys(&staged),
        ["centerCm", "files", "id", "main", "sizeCm", "unitCm"]
    );
}

/// Writes a home that uses the given files and opens it; returns the addresses of its content.
fn open_shared(host: &Host, root: &Path, files: &[(&str, &[u8])]) -> Value {
    let path = root.join("Haus.sh3d");
    let mut doc = Document::default();
    doc.file.contents = files
        .iter()
        .map(|(name, data)| ContentEntry {
            name: (*name).into(),
            data: data.to_vec(),
        })
        .collect();
    doc.file.save(&path).unwrap();
    host.close_doc("home:Haus");
    host.open_file("home:Haus", &path, "Haus.sh3d").unwrap();
    serde_json::to_value(host.current(Some("home:Haus")).unwrap()).unwrap()["resources"].clone()
}

fn shared() -> std::sync::Arc<Host> {
    Host::new_shared(common::TestWindows::default())
}

const MODEL: [(&str, &[u8]); 3] = [
    ("0", &PNG),
    ("1/Stuhl.obj", b"mtllib Stuhl.mtl"),
    ("1/Stuhl.mtl", b"newmtl a"),
];

#[test]
fn addresses_follow_the_content() {
    let Some(root) = isolated("addresses_follow_the_content") else {
        return;
    };
    let host = shared();
    let first = open_shared(&host, &root, &MODEL);
    // One address for a folder, so the model finds the files next to it
    assert_eq!(first.as_object().unwrap().len(), 2);
    for (entry, group) in [("0", "0"), ("1/Stuhl.obj", "1"), ("1/Stuhl.mtl", "1")] {
        let address = format!("/doc/{}/{entry}", first[group].as_str().unwrap());
        let r = host.resource(&address).unwrap();
        assert_eq!(r.cache_control, "public, max-age=31536000, immutable");
        assert!(MODEL.iter().any(|(n, d)| *n == entry && *d == r.data));
    }
    // The same after opening the home again, also after a restart
    assert_eq!(open_shared(&host, &root, &MODEL), first);
    assert_eq!(open_shared(&shared(), &root, &MODEL), first);
    // Changed files get another address, the others keep theirs
    let mut changed = MODEL;
    changed[2].1 = b"newmtl b";
    let second = open_shared(&host, &root, &changed);
    assert_eq!(second["0"], first["0"]);
    assert_ne!(second["1"], first["1"]);
    // The old content is not found under its address any more, and nothing else instead
    let old = first["1"].as_str().unwrap();
    assert!(host.resource(&format!("/doc/{old}/1/Stuhl.mtl")).is_none());
    let new = second["1"].as_str().unwrap();
    assert!(host.resource(&format!("/doc/{new}/0")).is_none());
}

#[test]
fn addresses_of_new_content_come_with_the_change() {
    let Some(root) = isolated("addresses_of_new_content_come_with_the_change") else {
        return;
    };
    let windows = common::TestWindows::default();
    let host = Host::new_shared(windows.clone());
    let path = root.join("Haus.sh3d");
    Document::default().file.save(&path).unwrap();
    host.open_file("home:Haus", &path, "Haus.sh3d").unwrap();
    let execute = |command: &str, params: Value| {
        host.execute_as("home:Haus", None, command, params).unwrap();
        windows.take().pop().unwrap().payload
    };
    let wall = json!({ "x_start": 0, "y_start": 0, "x_end": 300, "y_end": 0 });
    assert!(execute("wall_add", wall.clone()).get("resources").is_none());
    let image = json!({
        "image_base64": one_pixel(), "scale_distance": 100,
        "x_start": 0, "y_start": 0, "x_end": 1, "y_end": 0,
    });
    let patch = execute("background_image_set", image);
    let resources = patch["resources"].as_object().unwrap();
    assert_eq!(resources.len(), 1);
    assert_eq!(patch["copies"], json!({}));
    let (entry, address) = resources.iter().next().unwrap();
    let address = format!("/doc/{}/{entry}", address.as_str().unwrap());
    assert_eq!(host.resource(&address).unwrap().content_type, "image/png");
    let patch = execute("wall_add", wall);
    assert!(patch.get("resources").is_none());
    assert!(patch.get("copies").is_none());
}

/// A PNG of one pixel as base64.
fn one_pixel() -> &'static str {
    "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg=="
}

/// Models bring their own copies of the same textures: browsers load only the first one.
#[test]
fn equal_pictures_are_named() {
    let Some(root) = isolated("equal_pictures_are_named") else {
        return;
    };
    let wood = [&PNG[..], b"wood"].concat();
    let stone = [&PNG[..], b"stone"].concat();
    let photo = [&[0xFF, 0xD8, 0xFF, 0xE0][..], b"photo"].concat();
    let mut files: Vec<(&str, &[u8])> = vec![
        ("3/b.png", &wood),
        ("1/a.png", &wood),
        ("2/a.png", &stone),
        ("2/wood.png", &wood),
        ("4/photo.jpg", &photo),
        ("5/photo", &photo),
        // Models look for files next to them: these keep their own address
        ("1/x.mtl", b"newmtl a"),
        ("2/x.mtl", b"newmtl a"),
    ];
    let host = shared();
    let copies = |host: &Host| {
        serde_json::to_value(host.current(Some("home:Haus")).unwrap()).unwrap()["copies"].clone()
    };
    open_shared(&host, &root, &files);
    assert_eq!(
        copies(&host),
        json!({ "2/wood.png": "1/a.png", "3/b.png": "1/a.png", "5/photo": "4/photo.jpg" })
    );
    // Without the first one the next takes its place
    files.remove(1);
    open_shared(&host, &root, &files);
    assert_eq!(
        copies(&host),
        json!({ "3/b.png": "2/wood.png", "5/photo": "4/photo.jpg" })
    );
}

#[test]
fn a_replaced_library_gets_another_version() {
    let Some(root) = isolated("a_replaced_library_gets_another_version") else {
        return;
    };
    let host = shared();
    let path = library(&host, &root, "Shop", "Shelf");
    let address = |c: &Value| {
        let l = &c["libraries"][0];
        let icon = c["items"][0]["icon"]
            .as_str()
            .unwrap()
            .trim_start_matches('/')
            .to_owned();
        format!(
            "/lib/{}-{}/{icon}",
            l["index"],
            l["version"].as_str().unwrap()
        )
    };
    let before = address(&catalog(&host, &path));
    let r = host.resource(&before).unwrap();
    assert_eq!(r.cache_control, "public, max-age=31536000, immutable");
    assert_eq!(address(&catalog(&host, &path)), before);
    // Copied to the server by hand while it runs
    let other = root.join("other.sh3f");
    std::fs::copy(&path, &other).unwrap();
    std::fs::OpenOptions::new()
        .write(true)
        .open(&other)
        .unwrap()
        .set_modified(std::time::SystemTime::now() + std::time::Duration::from_secs(5))
        .unwrap();
    let added = path.with_file_name("Added.sh3f");
    std::fs::rename(&other, &added).unwrap();
    let after = catalog(&host, &added);
    assert_eq!(after["items"][0]["name"], "Shelf");
    assert_ne!(address(&after), before);
    assert!(host.resource("/lib/0-0000000000000000/x").is_none());
}
