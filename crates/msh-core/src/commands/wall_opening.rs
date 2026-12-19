//! Wall openings: a rectangular hole in a wall, e.g. a niche or a pass-through at a height, or
//! a wall part that starts above the floor. The file format has no such thing, but doors and
//! windows cut walls: an opening is a door/window piece without frame whose model is the
//! reveal of the hole, so Sweet Home 3D shows the same hole. Moving, resizing and raising it
//! work like for any window (`furniture_update`).

use super::furniture::{fit_in_wall, set_property};
use super::generated::{ModelPart, ModelTriangle, store_model};
use super::{deg, new_id, round2};
use crate::Document;
use crate::registry::{CommandError, Registry};
use msh_geometry::doorstep::WALL_OPENING_PROPERTY;
use msh_model::{Furniture, Piece, PieceAttrs, PieceKind};
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::json;

/// Smallest width and height of an opening in cm.
const MIN_SIDE: f32 = 5.0;
/// Color of the reveal in Sweet Home 3D (our 3D view shows the cut wall itself).
const REVEAL_COLOR: [f32; 3] = [0.9, 0.9, 0.88];

#[derive(Deserialize, JsonSchema)]
struct AddParams {
    /// ID of the wall the opening is cut into
    wall_id: String,
    /// Distance in cm from the wall start to the middle of the opening
    offset: f32,
    /// Width of the opening in cm
    width: f32,
    /// Height of the bottom of the opening above the floor in cm (0: a wall part that starts
    /// at the top of the opening)
    elevation: f32,
    /// Height of the opening in cm
    height: f32,
    /// Name of the piece (default "Wall opening")
    name: Option<String>,
}

/// The reveal of a unit box (x and z from -0.5 to 0.5, y from 0 to 1): its four inner faces,
/// looking into the hole. Sweet Home 3D scales the model to the size of the piece.
fn store_reveal(doc: &mut Document) -> (String, i64) {
    // (corners, normal into the hole)
    let faces: [([[f64; 3]; 4], [f64; 3]); 4] = [
        // Left side, looking right
        (
            [
                [-0.5, 0.0, -0.5],
                [-0.5, 0.0, 0.5],
                [-0.5, 1.0, 0.5],
                [-0.5, 1.0, -0.5],
            ],
            [1.0, 0.0, 0.0],
        ),
        // Right side, looking left
        (
            [
                [0.5, 0.0, 0.5],
                [0.5, 0.0, -0.5],
                [0.5, 1.0, -0.5],
                [0.5, 1.0, 0.5],
            ],
            [-1.0, 0.0, 0.0],
        ),
        // Bottom, looking up
        (
            [
                [-0.5, 0.0, -0.5],
                [0.5, 0.0, -0.5],
                [0.5, 0.0, 0.5],
                [-0.5, 0.0, 0.5],
            ],
            [0.0, 1.0, 0.0],
        ),
        // Top, looking down
        (
            [
                [-0.5, 1.0, 0.5],
                [0.5, 1.0, 0.5],
                [0.5, 1.0, -0.5],
                [-0.5, 1.0, -0.5],
            ],
            [0.0, -1.0, 0.0],
        ),
    ];
    let mut positions = Vec::new();
    let mut uvs = Vec::new();
    let mut triangles = Vec::new();
    for (corners, normal) in faces {
        let first = positions.len() as u32;
        positions.extend(corners);
        uvs.extend([[0.0, 0.0], [100.0, 0.0], [100.0, 100.0], [0.0, 100.0]]);
        let [a, b, c, _] = corners;
        let e1 = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
        let e2 = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
        let cross = [
            e1[1] * e2[2] - e1[2] * e2[1],
            e1[2] * e2[0] - e1[0] * e2[2],
            e1[0] * e2[1] - e1[1] * e2[0],
        ];
        let facing = cross[0] * normal[0] + cross[1] * normal[1] + cross[2] * normal[2] > 0.0;
        let quads: [[u32; 3]; 2] = if facing {
            [[0, 1, 2], [0, 2, 3]]
        } else {
            [[0, 2, 1], [0, 3, 2]]
        };
        for q in quads {
            triangles.push(ModelTriangle {
                corners: q.map(|c| first + c),
                normal,
                part: 0,
            });
        }
    }
    let parts = vec![ModelPart {
        name: "wall_opening_reveal",
        color: REVEAL_COLOR,
        texture: None,
    }];
    store_model(doc, "wall_opening", &positions, &uvs, &triangles, parts)
}

pub(super) fn register(r: &mut Registry) {
    r.add(
        "wall_opening_add",
        "Cuts a rectangular opening into a wall: a niche, a pass-through, or a wall part that \
         starts at a height (an opening from the floor up). It is kept as a door/window piece \
         without frame, so Sweet Home 3D cuts the same hole. Move, resize and raise it with \
         furniture_update.",
        true,
        |doc, p: AddParams| {
            let wall = doc
                .home()
                .walls
                .iter()
                .find(|w| w.attrs.id == p.wall_id)
                .ok_or_else(|| CommandError::failed(format!("unknown wall '{}'", p.wall_id)))?
                .clone();
            let w = &wall.attrs;
            let length = wall.chord_length();
            if p.offset < 0.0 || p.offset > length {
                return Err(CommandError::failed(format!(
                    "offset {} is outside the wall (length {:.1} cm)",
                    p.offset, length
                )));
            }
            if p.width < MIN_SIDE || p.height < MIN_SIDE {
                return Err(CommandError::failed(format!(
                    "an opening must be at least {MIN_SIDE} cm wide and high"
                )));
            }
            if p.elevation < 0.0 {
                return Err(CommandError::failed(
                    "the elevation of an opening cannot be below the floor",
                ));
            }
            let start = w.height.or(doc.home().attrs.wall_height).unwrap_or(250.0);
            let end = w.height_at_end.unwrap_or(start);
            let t = if length > 0.0 { p.offset / length } else { 0.0 };
            let wall_height = start + (end - start) * t;
            if p.elevation + p.height > wall_height + 0.01 {
                return Err(CommandError::failed(format!(
                    "the opening reaches above the wall ({wall_height:.1} cm high at this point)"
                )));
            }
            let (model, model_size) = store_reveal(doc);
            let icon = doc.add_or_reuse_content(crate::model_package::placeholder_icon());
            let angle = (w.y_end - w.y_start).atan2(w.x_end - w.x_start);
            let mut piece = Piece {
                kind: PieceKind::DoorOrWindow,
                attrs: PieceAttrs {
                    id: Some(new_id("doorOrWindow")),
                    level: w.level.clone(),
                    name: p.name.clone().unwrap_or_else(|| "Wall opening".into()),
                    icon: Some(icon),
                    model: Some(model),
                    model_size: Some(model_size),
                    x: w.x_start + angle.cos() * p.offset,
                    y: w.y_start + angle.sin() * p.offset,
                    angle: Some(angle.rem_euclid(std::f32::consts::TAU)).filter(|v| *v != 0.0),
                    width: p.width,
                    depth: w.thickness,
                    height: p.height,
                    elevation: Some(p.elevation),
                    wall_thickness: Some(1.0),
                    wall_distance: Some(0.0),
                    wall_cut_out_on_both_sides: Some(true),
                    bound_to_wall: Some(true),
                    ..Default::default()
                },
                ..Default::default()
            };
            fit_in_wall(&mut piece.attrs, w, Some(w.thickness));
            set_property(
                &mut piece,
                WALL_OPENING_PROPERTY,
                Some(json!({ "version": 1 }).to_string()),
            );
            let a = &piece.attrs;
            let out = json!({
                "id": a.id,
                "x": round2(a.x),
                "y": round2(a.y),
                "angle_deg": deg(a.angle_or_default()),
            });
            doc.home_mut()
                .furniture
                .push(Furniture::Piece(Box::new(piece)));
            Ok(out)
        },
    );
}
