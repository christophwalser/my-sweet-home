//! Doorsteps: the floor under doors, windows and wall openings that stand on the floor.
//!
//! The 3D view cuts an opening through the whole wall from its elevation up, so under a piece
//! at 0 cm nothing is left of the wall, and rooms end at the wall faces. The doorstep is the
//! part of the wall under the opening; it is covered by the floors of the rooms on both sides
//! or by a stone threshold. The floors meet under the closed leaf of a door, which lies on the
//! side the door opens to (its front, local +y), so the whole doorstep belongs to the room
//! behind the door; a wall opening has no leaf and is split along the wall axis. Rooms that
//! already reach into a doorstep are clipped by it (`clipped_room_floors`); their stored
//! outlines and areas stay as they are.
//!
//! A door goes through all walls it touches. Its doorstep therefore spans a double wall, and the
//! rooms are looked up beyond it; a wall opening goes only through its own wall.

use crate::{Pt, WallShape, point_in_polygon, round_cm};
use geo::{Area, BooleanOps, LineString, MultiPolygon, Polygon};
use msh_model::{Home, Piece, PieceKind, Texture};
use serde::{Deserialize, Serialize};

/// Piece property with the threshold of a door, window or wall opening (our own, JSON).
pub const THRESHOLD_PROPERTY: &str = "mySweetHome.threshold";
/// Piece property of type `CONTENT` with the image of the threshold texture. Sweet Home 3D
/// saves and renames content properties with the file, so this name wins over the one in
/// `THRESHOLD_PROPERTY`.
pub const THRESHOLD_TEXTURE_PROPERTY: &str = "mySweetHome.thresholdTexture";
/// Piece property that marks a wall opening made by `wall_opening_add` (our own, JSON).
pub const WALL_OPENING_PROPERTY: &str = "mySweetHome.wallOpening";
/// Height of a stone threshold above the floor in cm, unless set.
pub const DEFAULT_THRESHOLD_HEIGHT: f32 = 2.0;
/// Color of a stone threshold, unless set.
pub const DEFAULT_THRESHOLD_COLOR: &str = "#C8C8C8";
/// A piece this close to 0 cm stands on the floor.
const ON_FLOOR: f32 = 0.01;
/// Smallest area that counts (cm²).
const MIN_AREA: f64 = 0.01;
/// Parallel walls at most this far apart (cm) are one double wall, e.g. masonry and the
/// insulation or facing in front of it.
const WALL_GAP: f64 = 10.0;
/// Walls whose axes are at most this far apart (cm) are one wall in line.
const IN_LINE: f64 = 1.0;

/// What lies under the leaf of a door.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum ThresholdMode {
    /// The floors of the rooms meet under the leaf
    None,
    /// A stone threshold covers the doorstep
    Stone,
}

/// The threshold set for a piece (`THRESHOLD_PROPERTY`); without it the threshold is chosen
/// automatically.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct ThresholdData {
    pub mode: ThresholdMode,
    #[serde(default = "default_height")]
    pub height: f32,
    /// `#RRGGBB`
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub texture: Option<Texture>,
}

fn default_height() -> f32 {
    DEFAULT_THRESHOLD_HEIGHT
}

fn property<'a>(piece: &'a Piece, name: &str) -> Option<&'a str> {
    piece
        .properties
        .iter()
        .find(|p| p.name == name)
        .map(|p| p.value.as_str())
}

/// The threshold set for `piece`, `None` if it is chosen automatically.
pub fn threshold_of(piece: &Piece) -> Option<ThresholdData> {
    let mut data: ThresholdData =
        serde_json::from_str(property(piece, THRESHOLD_PROPERTY)?).ok()?;
    if let (Some(t), Some(image)) = (
        &mut data.texture,
        property(piece, THRESHOLD_TEXTURE_PROPERTY),
    ) {
        t.image = image.to_owned();
    }
    Some(data)
}

/// Whether `piece` is a wall opening made by `wall_opening_add`.
pub fn is_wall_opening(piece: &Piece) -> bool {
    property(piece, WALL_OPENING_PROPERTY).is_some()
}

/// One surface of a doorstep.
#[derive(Serialize, Debug, Clone, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct DoorstepPart {
    pub polygon: Vec<Pt>,
    /// Height of the top above the level elevation: 0 for floors, the height of a threshold
    pub top: f32,
    /// Room whose floor covers the part; `None` for the threshold of the piece
    pub room: Option<String>,
}

/// The doorstep under one piece.
#[derive(Serialize, Debug, Clone, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Doorstep {
    /// ID of the door, window or wall opening
    pub id: String,
    pub level: Option<String>,
    pub parts: Vec<DoorstepPart>,
}

/// The floor of a room that reaches into doorsteps, without them.
#[derive(Serialize, Debug, Clone, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct RoomFloor {
    /// ID of the room
    pub id: String,
    /// Outlines of the remaining floor (a doorstep can cut a room in pieces)
    pub polygons: Vec<Vec<Pt>>,
    /// Holes where a doorstep lies inside the room; each lies in one of `polygons`
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub holes: Vec<Vec<Pt>>,
}

type V = (f64, f64);

/// Axis-aligned bounds of an outline.
struct Bounds {
    min: Pt,
    max: Pt,
}

impl Bounds {
    fn of(points: &[Pt]) -> Self {
        let mut b = Bounds {
            min: [f32::INFINITY; 2],
            max: [f32::NEG_INFINITY; 2],
        };
        for p in points {
            b.min = [b.min[0].min(p[0]), b.min[1].min(p[1])];
            b.max = [b.max[0].max(p[0]), b.max[1].max(p[1])];
        }
        b
    }

    /// Whether the bounds share more than an edge.
    fn overlaps(&self, other: &Bounds) -> bool {
        (0..2).all(|k| self.min[k] < other.max[k] && other.min[k] < self.max[k])
    }
}

fn to_geo(points: &[V]) -> Polygon<f64> {
    Polygon::new(LineString::from(points.to_vec()), vec![])
}

fn ring(line: &LineString<f64>) -> Vec<Pt> {
    let mut pts: Vec<Pt> = line
        .coords()
        .map(|c| [round_cm(c.x), round_cm(c.y)])
        .collect();
    if pts.len() > 1 && pts.first() == pts.last() {
        pts.pop();
    }
    pts
}

fn outlines(area: &MultiPolygon<f64>) -> Vec<Vec<Pt>> {
    area.iter()
        .filter(|p| p.unsigned_area() > MIN_AREA)
        .map(|p| ring(p.exterior()))
        .filter(|r| r.len() >= 3)
        .collect()
}

fn same_level(a: &Option<String>, b: &Option<String>) -> bool {
    a.as_deref() == b.as_deref()
}

/// The room on `level` with a visible floor at `p` (the last one if several).
fn room_at<'a>(home: &'a Home, level: &Option<String>, p: V) -> Option<&'a str> {
    home.rooms
        .iter()
        .rev()
        .filter(|r| same_level(&r.attrs.level, level))
        .filter(|r| r.attrs.floor_visible != Some(false) && r.points.len() >= 3)
        .find(|r| {
            let poly: Vec<Pt> = r.points.iter().map(|q| [q.x, q.y]).collect();
            point_in_polygon([p.0 as f32, p.1 as f32], &poly)
        })
        .and_then(|r| r.attrs.id.as_deref())
}

/// Doorsteps of all doors, windows and wall openings at 0 cm that stand in a straight wall
/// parallel to them. `shapes` are the outlines of the walls of `home` (`wall_shapes`).
pub fn doorsteps(home: &Home, shapes: &[WallShape]) -> Vec<Doorstep> {
    let thickest = home
        .walls
        .iter()
        .map(|w| f64::from(w.attrs.thickness))
        .fold(1.0, f64::max);
    let mut out = Vec::new();
    home.for_each_piece(|p| {
        if let Some(d) = doorstep(home, shapes, thickest, p) {
            out.push(d);
        }
    });
    out
}

/// A straight wall parallel to a piece and under its width.
struct NearWall<'a> {
    shape: &'a WallShape,
    /// Its axis, measured from the middle of the piece towards its front
    axis: f64,
    half: f64,
    /// Whether it lies under the middle of the cut (not only under an end of it)
    middle: bool,
}

fn doorstep(home: &Home, shapes: &[WallShape], thickest: f64, piece: &Piece) -> Option<Doorstep> {
    let a = &piece.attrs;
    if piece.kind != PieceKind::DoorOrWindow || a.elevation_or_default().abs() > ON_FLOOR {
        return None;
    }
    let id = a.id.clone()?;
    let angle = f64::from(a.angle_or_default());
    let (sin, cos) = angle.sin_cos();
    let along: V = (cos, sin);
    let front: V = (-sin, cos);
    let center: V = (f64::from(a.x), f64::from(a.y));
    // The middle of the piece's wall part: a door whose depth includes an open leaf has its
    // center outside the wall, but its wall part stands in it
    let depth = f64::from(a.depth);
    let part = -depth / 2.0
        + (f64::from(a.wall_distance.unwrap_or(0.0))
            + f64::from(a.wall_thickness.unwrap_or(1.0)) / 2.0)
            * depth;
    let in_wall = [
        (center.0 + front.0 * part) as f32,
        (center.1 + front.1 * part) as f32,
    ];
    // Middle of the cut along the piece (as the 3D view cuts it)
    let width = f64::from(a.width);
    let cut_width = width * f64::from(a.wall_width.unwrap_or(1.0));
    let mut local_x =
        -width / 2.0 + width * f64::from(a.wall_left.unwrap_or(0.0)) + cut_width / 2.0;
    if a.model_mirrored == Some(true) {
        local_x = -local_x;
    }
    let cut = (center.0 + local_x * along.0, center.1 + local_x * along.1);
    let half = cut_width / 2.0;
    let near: Vec<NearWall> = home
        .walls
        .iter()
        .zip(shapes)
        .filter_map(|(w, shape)| {
            let w = &w.attrs;
            if !same_level(&w.level, &a.level) || w.arc_extent.is_some_and(|e| e != 0.0) {
                return None;
            }
            let start = (f64::from(w.x_start) - cut.0, f64::from(w.y_start) - cut.1);
            let (dx, dy) = (
                f64::from(w.x_end - w.x_start),
                f64::from(w.y_end - w.y_start),
            );
            let len = dx.hypot(dy);
            if len <= 1e-3 || ((dx * along.1 - dy * along.0) / len).abs() >= 0.01 {
                return None;
            }
            let t0 = start.0 * along.0 + start.1 * along.1;
            let t1 = t0 + dx * along.0 + dy * along.1;
            let (from, to) = (t0.min(t1), t0.max(t1));
            // The axis of the wall abreast of the middle of the cut
            let t = (-t0 / (t1 - t0)).clamp(0.0, 1.0);
            let (x, y) = (start.0 + dx * t, start.1 + dy * t);
            (from < half && to > -half).then(|| NearWall {
                shape,
                axis: x * front.0 + y * front.1,
                half: f64::from(w.thickness) / 2.0,
                middle: from <= 0.0 && to >= 0.0,
            })
        })
        .collect();
    // The wall the piece stands in
    let host = near
        .iter()
        .filter(|w| point_in_polygon(in_wall, &w.shape.polygon()))
        .min_by(|v, w| (v.axis - part).abs().total_cmp(&(w.axis - part).abs()))?;
    let opening = is_wall_opening(piece);
    // The walls the piece goes through, with the faces of the double wall they form
    let reach = depth / 2.0 + thickest + 5.0; // as deep as the 3D view cuts
    let (mut lo, mut hi) = (host.axis - host.half, host.axis + host.half);
    let mut through = vec![host];
    let mut rest: Vec<&NearWall> = near
        .iter()
        .filter(|w| !std::ptr::eq(*w, host))
        .filter(|w| {
            if opening {
                (w.axis - host.axis).abs() <= IN_LINE
            } else {
                w.axis - w.half < reach && w.axis + w.half > -reach
            }
        })
        .collect();
    while let Some(i) = rest
        .iter()
        .position(|w| w.axis - w.half <= hi + WALL_GAP && w.axis + w.half >= lo - WALL_GAP)
    {
        let w = rest.swap_remove(i);
        if w.middle {
            lo = lo.min(w.axis - w.half);
            hi = hi.max(w.axis + w.half);
        }
        through.push(w);
    }
    // Part of the cut between two distances from the middle of the piece towards its front
    let beside = |t: f64, d: f64| {
        (
            cut.0 + along.0 * t + front.0 * d,
            cut.1 + along.1 * t + front.1 * d,
        )
    };
    let band = |from: f64, to: f64| {
        to_geo(&[
            beside(-half, from),
            beside(half, from),
            beside(half, to),
            beside(-half, to),
        ])
    };
    let far = reach + 2.0 * thickest + WALL_GAP;
    let across = band(-far, far);
    let mut whole = MultiPolygon::new(vec![]);
    for w in &through {
        let outline: Vec<V> = w
            .shape
            .polygon()
            .iter()
            .map(|q| (f64::from(q[0]), f64::from(q[1])))
            .collect();
        whole = whole.union(&to_geo(&outline).intersection(&across));
    }
    // Close the seams and small gaps between the walls of a double wall
    let mut faces: Vec<(f64, f64)> = through
        .iter()
        .filter(|w| w.middle)
        .map(|w| (w.axis - w.half, w.axis + w.half))
        .collect();
    faces.sort_by(|v, w| v.0.total_cmp(&w.0));
    let mut end = lo;
    for (i, (from, to)) in faces.into_iter().enumerate() {
        if i > 0 && from > end - 0.01 {
            whole = whole.union(&band(end - 0.01, from + 0.01));
        }
        end = end.max(to);
    }
    if whole.unsigned_area() < MIN_AREA {
        return None;
    }
    let front_room = room_at(home, &a.level, beside(0.0, hi + 1.0));
    let back_room = room_at(home, &a.level, beside(0.0, lo - 1.0));
    let set = threshold_of(piece);
    let mode = match &set {
        Some(t) => t.mode,
        None if !opening && front_room.is_some() != back_room.is_some() => ThresholdMode::Stone,
        None => ThresholdMode::None,
    };
    let part = |polygon: Vec<Pt>, top: f32, room: Option<&str>| DoorstepPart {
        polygon,
        top,
        room: room.map(str::to_owned),
    };
    let mut parts = Vec::new();
    match mode {
        ThresholdMode::Stone => {
            let height = set.map_or(DEFAULT_THRESHOLD_HEIGHT, |t| t.height);
            parts.extend(outlines(&whole).into_iter().map(|p| part(p, height, None)));
        }
        ThresholdMode::None => {
            // The floors meet under the leaf of a door, which lies at the front face of its
            // wall (the room behind it reaches up to there), and in the middle of a wall opening
            let meet = if opening {
                host.axis
            } else {
                host.axis + host.half
            };
            match (front_room, back_room) {
                (Some(front_room), Some(back_room)) if opening || hi > meet + 0.01 => {
                    for (area, room) in
                        [(band(meet, far), front_room), (band(-far, meet), back_room)]
                    {
                        let covered = whole.intersection(&area);
                        parts.extend(
                            outlines(&covered)
                                .into_iter()
                                .map(|p| part(p, 0.0, Some(room))),
                        );
                    }
                }
                _ => {
                    let room = back_room.or(front_room)?;
                    parts.extend(
                        outlines(&whole)
                            .into_iter()
                            .map(|p| part(p, 0.0, Some(room))),
                    );
                }
            }
        }
    }
    (!parts.is_empty()).then(|| Doorstep {
        id,
        level: a.level.clone(),
        parts,
    })
}

/// The floors of the rooms that reach into `doorsteps`, without them. Rooms that touch no
/// doorstep are not listed.
pub fn clipped_room_floors(home: &Home, doorsteps: &[Doorstep]) -> Vec<RoomFloor> {
    // Parts with their bounds: only those that overlap the bounds of a room are cut from it,
    // so a room far from every door costs no polygon operation
    let cuts: Vec<(&Option<String>, Bounds, &[Pt])> = doorsteps
        .iter()
        .flat_map(|d| {
            d.parts
                .iter()
                .map(move |p| (&d.level, Bounds::of(&p.polygon), p.polygon.as_slice()))
        })
        .collect();
    let mut out = Vec::new();
    for room in &home.rooms {
        let Some(id) = room.attrs.id.as_deref() else {
            continue;
        };
        if room.points.len() < 3 {
            continue;
        }
        let pts: Vec<Pt> = room.points.iter().map(|p| [p.x, p.y]).collect();
        let bounds = Bounds::of(&pts);
        let mut near = cuts
            .iter()
            .filter(|(level, b, _)| same_level(level, &room.attrs.level) && b.overlaps(&bounds))
            .peekable();
        if near.peek().is_none() {
            continue;
        }
        let pts: Vec<V> = pts
            .iter()
            .map(|p| (f64::from(p[0]), f64::from(p[1])))
            .collect();
        let mut floor = MultiPolygon::new(vec![to_geo(&pts)]);
        let before = floor.unsigned_area();
        for (_, _, polygon) in near {
            let cut: Vec<V> = polygon
                .iter()
                .map(|q| (f64::from(q[0]), f64::from(q[1])))
                .collect();
            floor = floor.difference(&MultiPolygon::new(vec![to_geo(&cut)]));
        }
        if before - floor.unsigned_area() <= MIN_AREA {
            continue;
        }
        let holes = floor
            .iter()
            .flat_map(|p| p.interiors().iter().map(ring))
            .filter(|r| r.len() >= 3)
            .collect();
        out.push(RoomFloor {
            id: id.to_owned(),
            polygons: outlines(&floor),
            holes,
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::wall_shapes;
    use msh_model::{
        Furniture, FurnitureGroup, GroupAttrs, PieceAttrs, Point, Property, Room, RoomAttrs, Wall,
        WallAttrs,
    };

    fn rect(id: &str, x0: f32, y0: f32, x1: f32, y1: f32) -> Room {
        Room {
            attrs: RoomAttrs {
                id: Some(id.into()),
                ..Default::default()
            },
            points: [[x0, y0], [x1, y0], [x1, y1], [x0, y1]]
                .iter()
                .map(|p| Point {
                    x: p[0],
                    y: p[1],
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        }
    }

    fn door(id: &str) -> Piece {
        Piece {
            kind: PieceKind::DoorOrWindow,
            attrs: PieceAttrs {
                id: Some(id.into()),
                name: "Door".into(),
                x: 300.0,
                y: 150.0,
                // Front (local +y) towards -x: the door opens into the left room
                angle: Some(std::f32::consts::FRAC_PI_2),
                width: 90.0,
                depth: 20.0,
                height: 210.0,
                wall_thickness: Some(1.0),
                wall_distance: Some(0.0),
                ..Default::default()
            },
            ..Default::default()
        }
    }

    /// A wall from (300,0) to (300,300), 20 cm thick, between a room on the left (x 0..290)
    /// and one on the right (x 310..600), with a door of 90 cm in the middle.
    fn home() -> Home {
        let mut home = Home::default();
        home.walls.push(Wall {
            attrs: WallAttrs {
                id: "w".into(),
                x_start: 300.0,
                y_start: 0.0,
                x_end: 300.0,
                y_end: 300.0,
                thickness: 20.0,
                ..Default::default()
            },
            ..Default::default()
        });
        home.rooms.push(rect("left", 0.0, 0.0, 290.0, 300.0));
        home.rooms.push(rect("right", 310.0, 0.0, 600.0, 300.0));
        home.furniture
            .push(Furniture::Piece(Box::new(door("door"))));
        home
    }

    fn steps(home: &Home) -> Vec<Doorstep> {
        doorsteps(home, &wall_shapes(home))
    }

    fn area(poly: &[Pt]) -> f32 {
        let n = poly.len();
        (0..n)
            .map(|i| {
                let (a, b) = (poly[i], poly[(i + 1) % n]);
                a[0] * b[1] - b[0] * a[1]
            })
            .sum::<f32>()
            .abs()
            / 2.0
    }

    fn set_property(home: &mut Home, name: &str, value: &str) {
        if let Furniture::Piece(p) = &mut home.furniture[0] {
            p.properties.push(Property {
                name: name.into(),
                value: value.into(),
                ..Default::default()
            });
        }
    }

    #[test]
    fn interior_door_gives_doorstep_to_back_room() {
        let s = steps(&home());
        assert_eq!(s.len(), 1);
        assert_eq!(s[0].id, "door");
        assert_eq!(s[0].parts.len(), 1);
        let part = &s[0].parts[0];
        assert_eq!(part.room.as_deref(), Some("right"));
        assert!((area(&part.polygon) - 1800.0).abs() < 0.5, "{part:?}");
        assert_eq!(part.top, 0.0);
    }

    #[test]
    fn door_with_center_outside_wall_gets_doorstep() {
        // Like Sweet Home 3D's eTeks#openDoor: depth 68 with the open leaf, the wall part
        // (7.5 cm, 1 cm from the back) centered on the wall axis, so the piece center lies
        // about 29 cm off the axis, outside the 20 cm wall.
        let mut home = home();
        if let Furniture::Piece(p) = &mut home.furniture[0] {
            let a = &mut p.attrs;
            a.depth = 68.0;
            a.wall_thickness = Some(7.5 / 68.0);
            a.wall_distance = Some(1.0 / 68.0);
            // Wall part center = center + front * (-34 + 1 + 3.75); front is -x
            a.x = 300.0 - 29.25;
        }
        let s = steps(&home);
        assert_eq!(s.len(), 1);
        assert_eq!(s[0].parts.len(), 1);
        assert_eq!(s[0].parts[0].room.as_deref(), Some("right"));
        assert!((area(&s[0].parts[0].polygon) - 1800.0).abs() < 0.5);
    }

    /// A second wall of 20 cm parallel to the wall of `home()`, with its axis at `x`.
    fn add_wall(home: &mut Home, x: f32) {
        let mut w = home.walls[0].clone();
        w.attrs.id = format!("w{x}");
        w.attrs.x_start = x;
        w.attrs.x_end = x;
        home.walls.push(w);
    }

    /// Area of the doorstep by what covers it, sorted by room.
    fn covers(home: &Home) -> Vec<(String, f32)> {
        let mut sum = std::collections::BTreeMap::new();
        for p in steps(home).iter().flat_map(|s| &s.parts) {
            *sum.entry(p.room.clone().unwrap_or("stone".into()))
                .or_insert(0.0) += area(&p.polygon);
        }
        sum.into_iter()
            .map(|(k, v): (_, f32)| (k, v.round()))
            .collect()
    }

    #[test]
    fn door_through_double_wall_covers_both_walls() {
        // Second wall behind the door: the back room reaches through both walls to the leaf
        let mut behind = home();
        add_wall(&mut behind, 320.0);
        behind.rooms[1] = rect("right", 330.0, 0.0, 600.0, 300.0);
        assert_eq!(covers(&behind), [("right".into(), 3600.0)]);
        // Second wall in front of the leaf: the floors still meet under the leaf
        let mut before = home();
        add_wall(&mut before, 280.0);
        before.rooms[0] = rect("left", 0.0, 0.0, 270.0, 300.0);
        let want = [("left".into(), 1800.0), ("right".into(), 1800.0)];
        assert_eq!(covers(&before), want);
    }

    #[test]
    fn sloping_double_wall_leaves_no_seam() {
        for deg in [17.0_f32, 45.0, 133.0] {
            let mut home = home();
            add_wall(&mut home, 320.0);
            home.rooms[1] = rect("right", 330.0, 0.0, 600.0, 300.0);
            let (sin, cos) = deg.to_radians().sin_cos();
            let turn =
                |x: &mut f32, y: &mut f32| (*x, *y) = (*x * cos - *y * sin, *x * sin + *y * cos);
            for w in &mut home.walls {
                turn(&mut w.attrs.x_start, &mut w.attrs.y_start);
                turn(&mut w.attrs.x_end, &mut w.attrs.y_end);
            }
            for p in home.rooms.iter_mut().flat_map(|r| &mut r.points) {
                turn(&mut p.x, &mut p.y);
            }
            if let Furniture::Piece(p) = &mut home.furniture[0] {
                turn(&mut p.attrs.x, &mut p.attrs.y);
                p.attrs.angle = p.attrs.angle.map(|a| a + deg.to_radians());
            }
            let s = steps(&home);
            assert_eq!(s[0].parts.len(), 1, "{deg}: {:?}", s[0].parts);
            assert!((area(&s[0].parts[0].polygon) - 3600.0).abs() < 2.0, "{deg}");
        }
    }

    #[test]
    fn door_to_outside_through_double_wall_gets_stone_under_both() {
        let mut home = home();
        add_wall(&mut home, 320.0);
        home.rooms.remove(1);
        assert_eq!(covers(&home), [("stone".into(), 3600.0)]);
    }

    #[test]
    fn small_gap_between_double_walls_is_covered() {
        let mut home = home();
        add_wall(&mut home, 324.0);
        home.rooms[1] = rect("right", 334.0, 0.0, 600.0, 300.0);
        assert_eq!(covers(&home), [("right".into(), 3960.0)]);
    }

    #[test]
    fn separate_wall_near_a_door_is_not_part_of_the_doorstep() {
        let mut home = home();
        add_wall(&mut home, 350.0);
        assert_eq!(covers(&home), [("right".into(), 1800.0)]);
    }

    #[test]
    fn wall_opening_in_double_wall_covers_only_its_own_wall() {
        let mut home = home();
        add_wall(&mut home, 320.0);
        home.walls.reverse();
        home.rooms[1] = rect("right", 330.0, 0.0, 600.0, 300.0);
        set_property(&mut home, WALL_OPENING_PROPERTY, r#"{"version":1}"#);
        assert_eq!(covers(&home), [("left".into(), 1800.0)]);
    }

    #[test]
    fn doorstep_covers_both_walls_at_a_joint() {
        let mut home = home();
        home.walls[0].attrs.y_end = 150.0;
        let mut w = home.walls[0].clone();
        w.attrs.id = "w2".into();
        (w.attrs.y_start, w.attrs.y_end) = (150.0, 300.0);
        home.walls.push(w);
        assert_eq!(covers(&home), [("right".into(), 1800.0)]);
    }

    #[test]
    fn exterior_door_gets_stone_by_default() {
        let mut home = home();
        home.rooms.remove(1);
        let s = steps(&home);
        assert_eq!(s.len(), 1);
        assert_eq!(s[0].parts.len(), 1);
        assert_eq!(s[0].parts[0].room, None);
        assert_eq!(s[0].parts[0].top, 2.0);
        assert!((area(&s[0].parts[0].polygon) - 1800.0).abs() < 0.5);
    }

    #[test]
    fn threshold_none_runs_inside_floor_through() {
        let mut home = home();
        home.rooms.remove(1);
        set_property(
            &mut home,
            THRESHOLD_PROPERTY,
            r#"{"mode":"none","height":2}"#,
        );
        let s = steps(&home);
        assert_eq!(s[0].parts.len(), 1);
        assert_eq!(s[0].parts[0].room.as_deref(), Some("left"));
        assert_eq!(s[0].parts[0].top, 0.0);
    }

    #[test]
    fn stone_threshold_between_two_rooms() {
        let mut home = home();
        set_property(
            &mut home,
            THRESHOLD_PROPERTY,
            r#"{"mode":"stone","height":3}"#,
        );
        let s = steps(&home);
        assert_eq!(s[0].parts.len(), 1);
        assert_eq!(s[0].parts[0].room, None);
        assert_eq!(s[0].parts[0].top, 3.0);
    }

    #[test]
    fn threshold_texture_image_comes_from_content_property() {
        // Sweet Home 3D renames the content entries when it saves; it rewrites the content
        // property but not the name inside our JSON
        let mut home = home();
        set_property(
            &mut home,
            THRESHOLD_PROPERTY,
            r#"{"mode":"stone","height":2,"texture":{"role":null,"name":"Granite","image":"7","width":30,"height":30,"angle":null,"scale":null}}"#,
        );
        if let Furniture::Piece(p) = &mut home.furniture[0] {
            p.properties.push(Property {
                name: THRESHOLD_TEXTURE_PROPERTY.into(),
                value: "3".into(),
                kind: Some("CONTENT".into()),
                ..Default::default()
            });
            let t = threshold_of(p).and_then(|t| t.texture).expect("no texture");
            assert_eq!(t.image, "3");
            assert_eq!(t.name, "Granite");
        }
    }

    #[test]
    fn wall_opening_splits_at_axis() {
        let mut home = home();
        set_property(&mut home, WALL_OPENING_PROPERTY, r#"{"version":1}"#);
        let s = steps(&home);
        assert_eq!(s.len(), 1);
        let mut parts: Vec<_> = s[0]
            .parts
            .iter()
            .map(|p| (p.room.clone().unwrap_or_default(), area(&p.polygon)))
            .collect();
        parts.sort_by(|a, b| a.0.cmp(&b.0));
        assert_eq!(parts.len(), 2, "{parts:?}");
        assert_eq!(parts[0].0, "left");
        assert_eq!(parts[1].0, "right");
        assert!((parts[0].1 - 900.0).abs() < 0.5 && (parts[1].1 - 900.0).abs() < 0.5);
    }

    #[test]
    fn exterior_wall_opening_has_no_stone() {
        let mut home = home();
        home.rooms.remove(1);
        set_property(&mut home, WALL_OPENING_PROPERTY, r#"{"version":1}"#);
        let s = steps(&home);
        assert_eq!(s[0].parts.len(), 1);
        assert_eq!(s[0].parts[0].room.as_deref(), Some("left"));
        assert!((area(&s[0].parts[0].polygon) - 1800.0).abs() < 0.5);
    }

    #[test]
    fn raised_piece_has_no_doorstep() {
        let mut home = home();
        if let Furniture::Piece(p) = &mut home.furniture[0] {
            p.attrs.elevation = Some(0.5);
        }
        assert!(steps(&home).is_empty());
    }

    #[test]
    fn arc_wall_and_crossing_piece_are_ignored() {
        let mut arc = home();
        arc.walls[0].attrs.arc_extent = Some(1.0);
        assert!(steps(&arc).is_empty());
        let mut crossing = home();
        if let Furniture::Piece(p) = &mut crossing.furniture[0] {
            p.attrs.angle = None;
        }
        assert!(steps(&crossing).is_empty());
    }

    #[test]
    fn no_room_on_either_side_has_no_doorstep() {
        let mut home = home();
        home.rooms.clear();
        assert!(steps(&home).is_empty());
    }

    #[test]
    fn hidden_floor_does_not_count_as_room() {
        let mut home = home();
        home.rooms[1].attrs.floor_visible = Some(false);
        // Only the left room has a floor: an exterior door
        let s = steps(&home);
        assert_eq!(s[0].parts[0].room, None);
    }

    #[test]
    fn door_in_group_gets_doorstep() {
        let mut home = home();
        let piece = home.furniture.remove(0);
        home.furniture
            .push(Furniture::Group(Box::new(FurnitureGroup {
                attrs: GroupAttrs {
                    id: Some("g".into()),
                    name: "Group".into(),
                    ..Default::default()
                },
                items: vec![piece],
                ..Default::default()
            })));
        let s = steps(&home);
        assert_eq!(s.len(), 1);
        assert_eq!(s[0].id, "door");
    }

    #[test]
    fn clipped_floor_excludes_doorstep() {
        let mut home = home();
        // The left room reaches to the middle of the wall, as Sweet Home 3D makes it
        home.rooms[0] = rect("left", 0.0, 0.0, 300.0, 300.0);
        let s = steps(&home);
        let floors = clipped_room_floors(&home, &s);
        assert_eq!(floors.len(), 1, "{floors:?}");
        assert_eq!(floors[0].id, "left");
        assert_eq!(floors[0].polygons.len(), 1);
        let a = area(&floors[0].polygons[0]);
        assert!((a - (300.0 * 300.0 - 900.0)).abs() < 0.5, "{a}");
    }

    #[test]
    fn narrow_room_across_doorstep_falls_in_two() {
        let mut home = home();
        home.rooms = vec![rect("narrow", 280.0, 140.0, 320.0, 160.0)];
        let s = steps(&home);
        let floors = clipped_room_floors(&home, &s);
        assert_eq!(floors.len(), 1);
        assert_eq!(floors[0].polygons.len(), 2, "{floors:?}");
        for p in &floors[0].polygons {
            assert!((area(p) - 200.0).abs() < 0.5);
        }
    }
}
