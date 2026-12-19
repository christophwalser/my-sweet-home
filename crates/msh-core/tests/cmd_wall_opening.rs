//! Wall openings: wall_opening_add and what wall changes do with them.

mod common;

use common::{check_undo_redo, close, new_doc, run, run_err, save_and_reopen, snapshot};
use msh_core::{Document, Registry};
use msh_model::{Piece, PieceKind};
use serde_json::{Value, json};

const WALL_OPENING_PROPERTY: &str = "mySweetHome.wallOpening";

fn piece(doc: &Document, id: &str) -> Piece {
    let mut found = None;
    doc.home().for_each_piece(|p| {
        if p.attrs.id.as_deref() == Some(id) {
            found = Some(p.clone());
        }
    });
    found.unwrap_or_else(|| panic!("no piece {id}"))
}

/// A home with a wall from (0,0) to (400,0), 20 cm thick and 250 cm high.
fn with_wall(r: &Registry) -> (Document, String) {
    let mut doc = new_doc(r);
    let v = run(
        r,
        &mut doc,
        "wall_add",
        json!({ "x_start": 0, "y_start": 0, "x_end": 400, "y_end": 0, "thickness": 20, "height": 250 }),
    );
    let id = v["id"].as_str().unwrap().to_owned();
    (doc, id)
}

fn add(r: &Registry, doc: &mut Document, wall: &str, params: Value) -> String {
    let mut p = json!({ "wall_id": wall });
    for (k, v) in params.as_object().unwrap() {
        p[k] = v.clone();
    }
    let v = run(r, doc, "wall_opening_add", p);
    v["id"].as_str().unwrap().to_owned()
}

#[test]
fn adds_opening_in_wall() {
    let r = Registry::standard();
    let (mut doc, wall) = with_wall(&r);
    let before = snapshot(&doc);
    let id = add(
        &r,
        &mut doc,
        &wall,
        json!({ "offset": 200, "width": 90, "elevation": 120, "height": 60 }),
    );
    let after = snapshot(&doc);
    let p = piece(&doc, &id);
    assert_eq!(p.kind, PieceKind::DoorOrWindow);
    let a = &p.attrs;
    assert!(close(a.x, 200.0) && close(a.y, 0.0), "{} {}", a.x, a.y);
    assert!(close(a.width, 90.0) && close(a.height, 60.0) && close(a.depth, 20.0));
    assert_eq!(a.elevation, Some(120.0));
    assert_eq!(a.name, "Wall opening");
    assert_eq!(a.bound_to_wall, Some(true));
    assert!(
        p.properties
            .iter()
            .any(|pr| pr.name == WALL_OPENING_PROPERTY),
        "no wall opening property"
    );
    let model = a.model.clone().expect("no model");
    let obj = doc
        .file
        .contents
        .iter()
        .find(|c| c.name == model)
        .expect("model is not stored");
    let text = String::from_utf8(obj.data.clone()).unwrap();
    // Four faces of the reveal, two triangles each
    assert_eq!(
        text.lines().filter(|l| l.starts_with("f ")).count(),
        8,
        "{text}"
    );
    check_undo_redo(&r, &mut doc, &before, &after);
}

#[test]
fn rejects_bad_input() {
    let r = Registry::standard();
    let (mut doc, wall) = with_wall(&r);
    let call = |doc: &mut Document, p: Value| {
        let mut params =
            json!({ "wall_id": wall, "offset": 200, "width": 90, "elevation": 120, "height": 60 });
        for (k, v) in p.as_object().unwrap() {
            params[k] = v.clone();
        }
        run_err(&r, doc, "wall_opening_add", params)
    };
    assert!(call(&mut doc, json!({ "offset": 500 })).contains("outside the wall"));
    assert!(call(&mut doc, json!({ "width": 4 })).contains("at least 5 cm"));
    assert!(call(&mut doc, json!({ "height": 4 })).contains("at least 5 cm"));
    assert!(call(&mut doc, json!({ "elevation": 200 })).contains("above the wall"));
    assert!(call(&mut doc, json!({ "elevation": -1 })).contains("elevation"));
    assert!(call(&mut doc, json!({ "wall_id": "nope" })).contains("unknown wall"));
}

#[test]
fn sloped_wall_uses_height_at_point() {
    let r = Registry::standard();
    let mut doc = new_doc(&r);
    let v = run(
        &r,
        &mut doc,
        "wall_add",
        json!({ "x_start": 0, "y_start": 0, "x_end": 400, "y_end": 0, "height": 250, "height_at_end": 150 }),
    );
    let wall = v["id"].as_str().unwrap();
    // At 360 cm the wall is 160 cm high
    let err = run_err(
        &r,
        &mut doc,
        "wall_opening_add",
        json!({ "wall_id": wall, "offset": 360, "width": 50, "elevation": 120, "height": 60 }),
    );
    assert!(err.contains("above the wall"), "{err}");
    add(
        &r,
        &mut doc,
        wall,
        json!({ "offset": 40, "width": 50, "elevation": 120, "height": 60 }),
    );
}

#[test]
fn thicker_wall_refits_opening() {
    let r = Registry::standard();
    let (mut doc, wall) = with_wall(&r);
    let id = add(
        &r,
        &mut doc,
        &wall,
        json!({ "offset": 200, "width": 90, "elevation": 0, "height": 180 }),
    );
    run(
        &r,
        &mut doc,
        "wall_update",
        json!({ "id": wall, "thickness": 30 }),
    );
    let a = piece(&doc, &id).attrs;
    assert!(close(a.depth, 30.0), "depth {}", a.depth);
    assert!(close(a.y, 0.0), "y {}", a.y);
}

#[test]
fn survives_save_and_reopen() {
    let r = Registry::standard();
    let (mut doc, wall) = with_wall(&r);
    let id = add(
        &r,
        &mut doc,
        &wall,
        json!({ "offset": 200, "width": 90, "elevation": 120, "height": 60 }),
    );
    let reopened = save_and_reopen(&r, &mut doc, "wall_opening_save");
    let p = piece(&reopened, &id);
    assert_eq!(p.kind, PieceKind::DoorOrWindow);
    assert!(
        p.properties
            .iter()
            .any(|pr| pr.name == WALL_OPENING_PROPERTY)
    );
    let model = p.attrs.model.expect("no model");
    assert!(reopened.file.contents.iter().any(|c| c.name == model));
}
