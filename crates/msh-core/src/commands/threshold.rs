//! Thresholds: what lies under the leaf of a door, window or wall opening that stands on the
//! floor. Without a setting it is chosen automatically (a stone threshold for a door with a
//! room on one side only, else the floors of the rooms meet under the leaf); see
//! `msh_geometry::doorstep`. The setting is a property of our own that Sweet Home 3D keeps.

use super::furniture::{find_piece_mut, set_property};
use super::{non_empty, parse_color};
use crate::registry::{CommandError, Registry};
use msh_geometry::doorstep::{
    DEFAULT_THRESHOLD_COLOR, DEFAULT_THRESHOLD_HEIGHT, THRESHOLD_PROPERTY,
    THRESHOLD_TEXTURE_PROPERTY, ThresholdData, ThresholdMode, is_wall_opening, threshold_of,
};
use msh_model::PieceKind;
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::json;

/// Highest threshold in cm.
const MAX_HEIGHT: f32 = 20.0;

#[derive(Deserialize, JsonSchema, Clone, Copy, PartialEq)]
#[serde(rename_all = "lowercase")]
enum Mode {
    /// Chosen from the rooms beside the piece
    Auto,
    /// No threshold: the floors of the rooms meet under the leaf
    None,
    /// A stone threshold over the whole doorstep
    Stone,
}

#[derive(Deserialize, JsonSchema)]
struct UpdateParams {
    /// Doors, windows or wall openings
    ids: Vec<String>,
    mode: Mode,
    /// Height of a stone threshold above the floor in cm (default 2)
    height: Option<f32>,
    /// Color of a stone threshold as #RRGGBB (default #C8C8C8)
    color: Option<String>,
    /// Catalog ID of a texture for a stone threshold; "" removes it
    texture: Option<String>,
}

pub(super) fn register(r: &mut Registry) {
    r.add(
        "door_threshold_update",
        "Sets the threshold of doors, windows or wall openings that stand on the floor: auto \
         (a stone threshold for a door with a room on one side only, else none), none (the \
         floors of the rooms meet under the closed leaf) or stone (with height, color or \
         texture).",
        true,
        |doc, p: UpdateParams| {
            if p.ids.is_empty() {
                return Err(CommandError::failed("no ids given"));
            }
            if let Some(h) = p.height
                && !(0.0..=MAX_HEIGHT).contains(&h)
            {
                return Err(CommandError::failed(format!(
                    "the height of a threshold must be between 0 and {MAX_HEIGHT} cm"
                )));
            }
            if let Some(c) = non_empty(&p.color) {
                parse_color(c)?;
            }
            for id in &p.ids {
                let piece = find_piece_mut(doc, id)?;
                if piece.kind != PieceKind::DoorOrWindow && !is_wall_opening(piece) {
                    return Err(CommandError::failed(format!(
                        "'{}' is not a door, window or wall opening",
                        piece.attrs.name
                    )));
                }
            }
            let texture = match p.texture.as_deref() {
                Some("") => Some(None),
                Some(id) => Some(super::wall::texture_for(doc, Some(id), "thresholdTexture")?),
                None => None,
            };
            for id in &p.ids {
                let piece = find_piece_mut(doc, id)?;
                let mut image = None;
                let value = if p.mode == Mode::Auto {
                    None
                } else {
                    let old = threshold_of(piece);
                    let data = ThresholdData {
                        mode: if p.mode == Mode::Stone {
                            ThresholdMode::Stone
                        } else {
                            ThresholdMode::None
                        },
                        height: p
                            .height
                            .or(old.as_ref().map(|t| t.height))
                            .unwrap_or(DEFAULT_THRESHOLD_HEIGHT),
                        color: non_empty(&p.color)
                            .map(|c| c.to_uppercase())
                            .or(old.as_ref().and_then(|t| t.color.clone()))
                            .or(Some(DEFAULT_THRESHOLD_COLOR.to_owned())),
                        texture: match &texture {
                            Some(t) => t.clone(),
                            None => old.and_then(|t| t.texture),
                        },
                    };
                    image = data.texture.as_ref().map(|t| t.image.clone());
                    Some(serde_json::to_string(&data).unwrap_or_default())
                };
                set_property(piece, THRESHOLD_PROPERTY, value);
                // The image also as a content property, which Sweet Home 3D keeps with the file
                piece
                    .properties
                    .retain(|pr| pr.name != THRESHOLD_TEXTURE_PROPERTY);
                if let Some(image) = image {
                    piece.properties.push(msh_model::Property {
                        name: THRESHOLD_TEXTURE_PROPERTY.into(),
                        value: image,
                        kind: Some("CONTENT".into()),
                        ..Default::default()
                    });
                }
            }
            Ok(json!({ "updated": p.ids }))
        },
    );
}
