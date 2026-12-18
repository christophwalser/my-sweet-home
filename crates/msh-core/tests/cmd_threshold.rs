//! Thresholds of doors, windows and wall openings: door_threshold_update.

mod common;

use common::{
    check_undo_redo, isolated_catalog, new_doc, png_bytes, run, run_err, save_and_reopen, snapshot,
};
use msh_core::{Document, Registry};
use msh_model::{Furniture, Piece, PieceAttrs};
use serde_json::{Value, json};

const THRESHOLD_PROPERTY: &str = "mySweetHome.threshold";
const THRESHOLD_TEXTURE_PROPERTY: &str = "mySweetHome.thresholdTexture";

fn piece(doc: &Document, id: &str) -> Piece {
    let mut found = None;
    doc.home().for_each_piece(|p| {
        if p.attrs.id.as_deref() == Some(id) {
            found = Some(p.clone());
        }
    });
    found.unwrap_or_else(|| panic!("no piece {id}"))
}

fn threshold(doc: &Document, id: &str) -> Option<Value> {
    piece(doc, id)
        .properties
        .iter()
        .find(|p| p.name == THRESHOLD_PROPERTY)
        .map(|p| serde_json::from_str(&p.value).unwrap())
}

/// A home with a wall and a wall opening at 0 cm in it (a door/window piece without catalog).
fn with_opening(r: &Registry) -> (Document, String) {
    let mut doc = new_doc(r);
    let v = run(
        r,
        &mut doc,
        "wall_add",
        json!({ "x_start": 0, "y_start": 0, "x_end": 400, "y_end": 0, "thickness": 20 }),
    );
    let wall = v["id"].as_str().unwrap().to_owned();
    let v = run(
        r,
        &mut doc,
        "wall_opening_add",
        json!({ "wall_id": wall, "offset": 200, "width": 90, "elevation": 0, "height": 200 }),
    );
    let id = v["id"].as_str().unwrap().to_owned();
    (doc, id)
}

#[test]
fn sets_and_clears_threshold() {
    let r = Registry::standard();
    let (mut doc, id) = with_opening(&r);
    let before = snapshot(&doc);
    let res = run(
        &r,
        &mut doc,
        "door_threshold_update",
        json!({ "ids": [id], "mode": "stone", "height": 3 }),
    );
    assert_eq!(res, json!({ "updated": [id] }));
    let t = threshold(&doc, &id).expect("no threshold");
    assert_eq!(t["mode"], "stone");
    assert_eq!(t["height"], 3.0);
    assert_eq!(t["color"], "#C8C8C8");
    let after = snapshot(&doc);
    check_undo_redo(&r, &mut doc, &before, &after);

    // Unspecified values are kept
    run(
        &r,
        &mut doc,
        "door_threshold_update",
        json!({ "ids": [id], "mode": "stone", "color": "#806040" }),
    );
    let t = threshold(&doc, &id).unwrap();
    assert_eq!(
        (t["height"].as_f64(), t["color"].as_str()),
        (Some(3.0), Some("#806040"))
    );

    run(
        &r,
        &mut doc,
        "door_threshold_update",
        json!({ "ids": [id], "mode": "none" }),
    );
    assert_eq!(threshold(&doc, &id).unwrap()["mode"], "none");
    run(
        &r,
        &mut doc,
        "door_threshold_update",
        json!({ "ids": [id], "mode": "auto" }),
    );
    assert_eq!(threshold(&doc, &id), None);
}

#[test]
fn rejects_bad_input() {
    let r = Registry::standard();
    let (mut doc, id) = with_opening(&r);
    doc.home_mut()
        .furniture
        .push(Furniture::Piece(Box::new(Piece {
            attrs: PieceAttrs {
                id: Some("box".into()),
                name: "Box".into(),
                width: 50.0,
                depth: 50.0,
                height: 50.0,
                ..Default::default()
            },
            ..Default::default()
        })));
    let err = run_err(
        &r,
        &mut doc,
        "door_threshold_update",
        json!({ "ids": ["box"], "mode": "stone" }),
    );
    assert!(err.contains("not a door, window or wall opening"), "{err}");
    for h in [-1.0, 21.0] {
        let err = run_err(
            &r,
            &mut doc,
            "door_threshold_update",
            json!({ "ids": [id], "mode": "stone", "height": h }),
        );
        assert!(err.contains("height"), "{err}");
    }
    let err = run_err(
        &r,
        &mut doc,
        "door_threshold_update",
        json!({ "ids": [id], "mode": "stone", "color": "grey" }),
    );
    assert!(err.contains("color"), "{err}");
    let err = run_err(
        &r,
        &mut doc,
        "door_threshold_update",
        json!({ "ids": ["nope"], "mode": "stone" }),
    );
    assert!(err.contains("nope"), "{err}");
}

#[test]
fn texture_survives_save() {
    let Some(root) = isolated_catalog("texture_survives_save") else {
        return;
    };
    let r = Registry::standard();
    let (mut doc, id) = with_opening(&r);
    let png = root.join("Granite threshold.png");
    std::fs::write(&png, png_bytes(8, 8)).unwrap();
    let added = run(
        &r,
        &mut doc,
        "texture_import",
        json!({ "path": png, "width": 30 }),
    );
    let texture = added["catalog_id"].as_str().unwrap().to_owned();
    let before = snapshot(&doc);
    run(
        &r,
        &mut doc,
        "door_threshold_update",
        json!({ "ids": [id], "mode": "stone", "texture": texture }),
    );
    let after = snapshot(&doc);
    let image = threshold(&doc, &id).unwrap()["texture"]["image"]
        .as_str()
        .expect("no texture image")
        .to_owned();
    check_undo_redo(&r, &mut doc, &before, &after);
    let reopened = save_and_reopen(&r, &mut doc, "threshold_texture");
    let t = threshold(&reopened, &id).unwrap();
    assert_eq!(t["texture"]["image"], image);
    assert!(
        reopened.file.contents.iter().any(|c| c.name == image),
        "the texture image was not saved"
    );
    // The image is also referenced by a content property, which Sweet Home 3D keeps (and
    // renames) when it saves the file
    let content = piece(&reopened, &id)
        .properties
        .into_iter()
        .find(|p| p.name == THRESHOLD_TEXTURE_PROPERTY)
        .expect("no content property");
    assert_eq!(
        (content.value.as_str(), content.kind.as_deref()),
        (image.as_str(), Some("CONTENT"))
    );

    // Pasted into another home, the image comes along
    run(&r, &mut doc, "edit_copy", json!({ "ids": [id] }));
    run(&r, &mut doc, "home_new", json!({}));
    let pasted = run(&r, &mut doc, "edit_paste", json!({}));
    let new_id = pasted["ids"][0].as_str().unwrap().to_owned();
    let p = piece(&doc, &new_id);
    let pasted_image = msh_geometry::doorstep::threshold_of(&p)
        .and_then(|t| t.texture)
        .expect("no texture after paste")
        .image;
    assert!(
        doc.file.contents.iter().any(|c| c.name == pasted_image),
        "the texture image was not pasted"
    );
    let (mut doc, id) = (reopened, id);
    // An empty texture removes it
    run(
        &r,
        &mut doc,
        "door_threshold_update",
        json!({ "ids": [id], "mode": "stone", "texture": "" }),
    );
    assert!(threshold(&doc, &id).unwrap().get("texture").is_none());
    assert!(
        !piece(&doc, &id)
            .properties
            .iter()
            .any(|p| p.name == THRESHOLD_TEXTURE_PROPERTY)
    );
}
