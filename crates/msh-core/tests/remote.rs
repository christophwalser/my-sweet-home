//! What a browser may run: every command has a mark for the network, and paths of the file
//! system can be told from other texts by the schema.

use msh_core::access::{self, Access};
use msh_core::{Document, Registry};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

#[test]
fn every_command_has_an_access_mark() {
    let missing: Vec<_> = Registry::standard()
        .list()
        .iter()
        .filter(|c| access::of(c.name).is_none())
        .map(|c| c.name)
        .collect();
    assert!(
        missing.is_empty(),
        "add these commands to crates/msh-core/src/access.rs: {missing:?}"
    );
}

#[test]
fn viewers_only_read() {
    let registry = Registry::standard();
    let viewer: Vec<_> = registry
        .list()
        .iter()
        .filter(|c| c.access == Access::Viewer)
        .collect();
    assert!(viewer.iter().any(|c| c.name == "sun_get"));
    for c in viewer {
        // `modifies` alone does not say it: undo, saving and libraries are registered with false
        assert!(!c.modifies, "{}", c.name);
        let read_only =
            c.name.ends_with("_get") || c.name.ends_with("_list") || c.name == "home_describe";
        assert!(read_only && !c.name.starts_with("library"), "{}", c.name);
    }
}

#[test]
fn commands_that_write_files_or_replace_the_home_stay_on_the_desktop() {
    for c in Registry::standard().list() {
        let desktop = matches!(c.name, "home_new" | "home_open") || c.name.starts_with("export_");
        assert_eq!(c.access == Access::Desktop, desktop, "{}", c.name);
    }
}

#[test]
fn the_network_reaches_no_catalog_servers_of_the_user() {
    for c in ["online_search", "online_download"] {
        assert!(access::refused(
            c,
            &json!({ "source": "feed", "url": "C:/x.json" })
        ));
        assert!(!access::refused(c, &json!({ "source": "sh3d" })));
    }
    assert!(!access::refused("texture_import", &json!({})));
}

/// All `.rs` files below a folder.
fn sources(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            sources(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

#[test]
fn no_command_takes_a_plain_path() {
    let mut files = Vec::new();
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/commands");
    sources(&dir, &mut files);
    let mut plain = Vec::new();
    let mut structs = 0;
    for file in files {
        let text = std::fs::read_to_string(&file).unwrap();
        for part in text.split("#[derive(").skip(1) {
            let head = part.split(")]").next().unwrap_or("");
            if !head.contains("JsonSchema") {
                continue;
            }
            structs += 1;
            // Up to the end of the struct
            let body = part.split("\n}").next().unwrap_or(part);
            for line in body.lines().filter(|l| l.contains("PathBuf")) {
                plain.push(format!("{}: {}", file.display(), line.trim()));
            }
        }
    }
    assert!(structs > 50, "the parameters were not found");
    assert!(
        plain.is_empty(),
        "use the types of msh_core::paths: {plain:#?}"
    );

    for c in Registry::standard().list() {
        let marked = c.path_params();
        let names = c.params_schema["properties"].as_object();
        for name in names.into_iter().flat_map(|p| p.keys()) {
            let is_path = name == "path"
                || name == "library"
                || name.ends_with("_path")
                || (c.name == "library_copy_items" && matches!(name.as_str(), "from" | "to"));
            assert_eq!(
                marked.iter().any(|(m, _)| m == name),
                is_path,
                "{} {name}",
                c.name
            );
        }
    }
}

#[test]
fn the_kind_of_a_path_is_in_the_schema() {
    let registry = Registry::standard();
    let kind = |command: &str, param: &str| -> Value {
        registry.get(command).unwrap().params_schema["properties"][param]["x-msh-path"].clone()
    };
    assert_eq!(kind("furniture_import", "model_path"), "input");
    assert_eq!(kind("furniture_import", "library"), "library");
    assert_eq!(kind("background_image_set", "path"), "input");
    assert_eq!(kind("export_plan", "path"), "output");
    assert_eq!(kind("export_furniture_csv", "path"), "output");
    assert_eq!(kind("home_open", "path"), "input");
    assert_eq!(kind("home_save", "path"), "output");
    // The descriptions stay, for the CLI and MCP clients
    let path = &registry.get("home_open").unwrap().params_schema["properties"]["path"];
    assert_eq!(path["type"], "string");
    assert!(path["description"].as_str().unwrap().contains(".sh3d"));
}

#[test]
fn a_path_is_used_as_given() {
    let registry = Registry::standard();
    let mut doc = Document::default();
    let path = "no such folder/Möbel 1.sh3f";
    let e = registry
        .execute(
            &mut doc,
            "library_rename",
            json!({ "path": path, "name": "x" }),
        )
        .unwrap_err();
    assert!(e.to_string().contains(path), "{e}");
}
