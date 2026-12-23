// TypeScript view of the home model as serialized by the Rust backend
// (crates/msh-model). Only the fields used by the frontend are declared.
// Lengths are in centimeters, angles in radians, colors are ARGB numbers.

import type { ViewFollow } from "./viewFollow";

export type Pt = [number, number];

export type TextStyle = {
  role: string | null;
  font_name: string | null;
  font_size: number;
  bold: boolean | null;
  italic: boolean | null;
  alignment: string | null;
};

export type Texture = {
  role: string | null;
  name: string;
  image: string;
  width: number;
  height: number;
  angle: number | null;
  scale: number | null;
  /** Shift along the width and the height, as a share of the texture from 0 to 1 */
  x_offset?: number | null;
  y_offset?: number | null;
  catalog_id?: string | null;
};

/**
 * Background image of a level or of the home: scale marker in image pixels with its real
 * length in cm, origin of the plan on the image in cm from its top-left corner.
 */
export type BackgroundImage = {
  image: string;
  scale_distance: number;
  scale_distance_x_start: number;
  scale_distance_y_start: number;
  scale_distance_x_end: number;
  scale_distance_y_end: number;
  x_origin: number | null;
  y_origin: number | null;
  visible: boolean | null;
};

/** Scale of a background image in cm per image pixel. */
export function backgroundScale(b: BackgroundImage): number {
  const px = Math.hypot(
    b.scale_distance_x_end - b.scale_distance_x_start,
    b.scale_distance_y_end - b.scale_distance_y_start,
  );
  return px > 0 ? b.scale_distance / px : 1;
}

export type Level = {
  attrs: {
    id: string;
    name: string;
    elevation: number;
    floor_thickness: number;
    height: number;
    elevation_index: number | null;
    visible: boolean | null;
    viewable: boolean | null;
  };
  background_image: BackgroundImage | null;
};

export type Camera = {
  observer: boolean;
  attrs: {
    role: string;
    name: string | null;
    x: number;
    y: number;
    z: number;
    yaw: number;
    pitch: number;
    field_of_view: number;
    /** PINHOLE, NORMAL, FISHEYE or SPHERICAL */
    lens?: string | null;
  };
};

export type PieceKind = "Piece" | "DoorOrWindow" | "Light" | "ShelfUnit";

export type Material = {
  attrs: { name: string; key: string | null; color: number | null; shininess: number | null };
  texture: Texture | null;
};

export type Sash = {
  x_axis: number;
  y_axis: number;
  width: number;
  start_angle: number;
  end_angle: number;
};

/** Light source of a lamp; x, y and z are relative to the piece's width, depth and height. */
export type LightSource = {
  x: number;
  y: number;
  z: number;
  color: number;
  diameter: number | null;
};

export type Piece = {
  type: "piece";
  kind: PieceKind;
  attrs: {
    id: string | null;
    level: string | null;
    catalog_id: string | null;
    name: string;
    model: string | null;
    icon: string | null;
    plan_icon: string | null;
    x: number;
    y: number;
    elevation: number | null;
    angle: number | null;
    pitch: number | null;
    roll: number | null;
    /** `false`: the piece cannot be tilted */
    horizontally_rotatable?: boolean | null;
    /** Size of the bounding box after pitch/roll (plan footprint and height) */
    width_in_plan: number | null;
    depth_in_plan: number | null;
    height_in_plan: number | null;
    width: number;
    depth: number;
    resizable: boolean | null;
    price: string | null;
    /** `false`: width, depth and height only change proportionally */
    deformable: boolean | null;
    height: number;
    visible: boolean | null;
    model_mirrored: boolean | null;
    model_rotation: string | null;
    name_visible: boolean | null;
    name_angle: number | null;
    name_x_offset: number | null;
    name_y_offset: number | null;
    color: number | null;
    shininess: number | null;
    back_face_shown: boolean | null;
    wall_thickness: number | null;
    wall_distance: number | null;
    wall_width: number | null;
    wall_left: number | null;
    wall_height: number | null;
    wall_top: number | null;
    cut_out_shape: string | null;
    width_depth_deformable: boolean | null;
    /** Part of the height other pieces stand on (1 = the top) */
    drop_on_top_elevation?: number | null;
    /** SVG path in the unit square: the hole a staircase cuts in the floor above */
    staircase_cut_out_shape?: string | null;
    power: number | null;
    /** `false`: part of the base plan (fixed furniture) */
    movable: boolean | null;
    description?: string | null;
    /** Link to more information (from the catalog) */
    information?: string | null;
    creator?: string | null;
    license?: string | null;
    /** VAT as a fraction of the price, as a decimal string ("0.2" = 20 %) */
    value_added_tax_percentage?: string | null;
    /** ISO 4217 code of the price */
    currency?: string | null;
  };
  sashes?: Sash[];
  light_sources?: LightSource[];
  /** Materials of the model that glow when the light is on (Sweet Home 3D 7) */
  light_source_materials?: { name: string }[];
  /** Shelves of a shelf unit: an elevation, or a box (all relative to the size) */
  shelves?: {
    elevation?: number | null;
    x_lower?: number | null;
    y_lower?: number | null;
    z_lower?: number | null;
    x_upper?: number | null;
    y_upper?: number | null;
    z_upper?: number | null;
  }[];
  /** Free properties (e.g. `mySweetHome.spotAngle`) */
  properties?: { name: string; value: string }[];
  texture: Texture | null;
  materials?: Material[];
  text_style: TextStyle | null;
};

export type FurnitureGroup = {
  type: "group";
  attrs: {
    id: string | null;
    level: string | null;
    name: string;
    visible: boolean | null;
    x: number | null;
    y: number | null;
    elevation: number | null;
    angle: number | null;
    width: number | null;
    depth: number | null;
    height: number | null;
  };
  items: Furniture[];
};

export type Furniture = Piece | FurnitureGroup;

export type Wall = {
  attrs: {
    id: string;
    level: string | null;
    /** Wall whose end or start touches the start of this wall */
    wall_at_start: string | null;
    /** Wall whose start or end touches the end of this wall */
    wall_at_end: string | null;
    x_start: number;
    y_start: number;
    x_end: number;
    y_end: number;
    height: number | null;
    height_at_end: number | null;
    thickness: number;
    arc_extent: number | null;
    pattern: string | null;
    top_color: number | null;
    left_side_color: number | null;
    right_side_color: number | null;
    /** 0 matt (default) to 1; Sweet Home 3D's "shiny" is 0.25 */
    left_side_shininess?: number | null;
    right_side_shininess?: number | null;
  };
  textures?: Texture[];
  baseboards?: Baseboard[];
};

export type Baseboard = {
  attrs: {
    /** `leftSideBaseboard` or `rightSideBaseboard` */
    role: string;
    thickness: number;
    height: number;
    color: number | null;
  };
  texture: Texture | null;
};

export type Room = {
  attrs: {
    id: string | null;
    level: string | null;
    name: string | null;
    name_angle: number | null;
    name_x_offset: number | null;
    name_y_offset: number | null;
    area_visible: boolean | null;
    area_angle: number | null;
    area_x_offset: number | null;
    area_y_offset: number | null;
    floor_visible: boolean | null;
    floor_color: number | null;
    ceiling_visible: boolean | null;
    ceiling_color: number | null;
    floor_shininess?: number | null;
    ceiling_shininess?: number | null;
  };
  text_styles?: TextStyle[];
  textures?: Texture[];
  points: { x: number; y: number }[];
};

export type Polyline = {
  attrs: {
    id: string | null;
    level: string | null;
    thickness: number | null;
    dash_style: string | null;
    start_arrow_style: string | null;
    end_arrow_style: string | null;
    elevation: number | null;
    color: number | null;
    closed_path: boolean | null;
    /** "CURVED": smooth curve through the points */
    join_style: string | null;
  };
  points: { x: number; y: number }[];
};

export type DimensionLine = {
  attrs: {
    id: string | null;
    level: string | null;
    x_start: number;
    y_start: number;
    x_end: number;
    y_end: number;
    elevation_start: number | null;
    elevation_end: number | null;
    offset: number;
    end_mark_size: number | null;
    pitch: number | null;
    color: number | null;
    visible_in_3d: boolean | null;
  };
  text_style: TextStyle | null;
  /** Free properties (e.g. `mySweetHome.dimensionChain`) */
  properties?: { name: string; value: string }[];
};

export type Label = {
  attrs: {
    id: string | null;
    level: string | null;
    x: number;
    y: number;
    angle: number | null;
    elevation: number | null;
    pitch: number | null;
    color: number | null;
    outline_color: number | null;
  };
  text_style: TextStyle | null;
  text: string;
  /** Free properties (e.g. `mySweetHome.elevationMark`) */
  properties?: { name: string; value: string }[];
};

export type Home = {
  attrs: {
    name: string | null;
    camera: string | null;
    selected_level: string | null;
    wall_height: number | null;
    /** Walls, rooms, texts, doors, windows and fixed furniture cannot be selected */
    base_plan_locked: boolean | null;
  };
  /** Columns of the furniture list (Sweet Home 3D's property names), empty: defaults */
  furniture_visible_properties?: string[];
  /** Free properties of the home (e.g. `mySweetHome.guides`) */
  properties?: { name: string; value: string }[];
  environment: {
    attrs: {
      ground_color: number | null;
      sky_color: number | null;
      light_color: number | null;
      walls_alpha: number | null;
      all_levels_visible: boolean | null;
      /** Gray light under the ceilings of rooms in photos (black or none: off) */
      ceiling_light_color: number | null;
    };
    /** Key points of the camera path of the video (role `cameraPath`) */
    cameras?: Camera[];
    textures: Texture[];
  } | null;
  compass: {
    attrs: {
      x: number;
      y: number;
      diameter: number;
      north_direction: number | null;
      latitude: number | null;
      longitude: number | null;
      /** IANA time zone of the location */
      time_zone?: string | null;
      visible: boolean | null;
    };
  } | null;
  background_image: BackgroundImage | null;
  cameras: Camera[];
  levels: Level[];
  furniture: Furniture[];
  walls: Wall[];
  rooms: Room[];
  polylines: Polyline[];
  dimension_lines: DimensionLine[];
  labels: Label[];
};

export type WallShape = { id: string; left: Pt[]; right: Pt[] };

/** One surface of a doorstep (`msh_geometry::doorstep`). */
export type DoorstepPart = {
  polygon: Pt[];
  /** Height of the top above the level elevation: 0 for floors, the height of a threshold */
  top: number;
  /** Room whose floor covers the part; null for the threshold of the piece */
  room: string | null;
};

/** The floor under a door, window or wall opening that stands on the floor. */
export type Doorstep = { id: string; level: string | null; parts: DoorstepPart[] };

/** The floor of a room that reaches into doorsteps, without them. */
export type RoomFloor = { id: string; polygons: Pt[][]; holes?: Pt[][] };

/** State of the open home as sent by the backend (`HomeView` in app/src-tauri/src/state.rs). */
export type OpenedHome = {
  /** Changes when another home is opened or created */
  id: number;
  path: string | null;
  home: Home;
  wallShapes: WallShape[];
  /** Doorsteps under doors at floor level (missing in states made by tests and older code) */
  doorsteps?: Doorstep[];
  /** Floors of rooms clipped by doorsteps; rooms not listed keep their own outline */
  roomFloors?: RoomFloor[];
  modified: boolean;
  canUndo: boolean;
  canRedo: boolean;
  /** Number of this state: the changes sent next apply to it (see homePatch.ts) */
  seq?: number;
  /** Command names of the steps that can be undone and redone, the next one first */
  undoHistory?: string[];
  redoHistory?: string[];
  /** Counts camera moves by commands (camera_set, viewpoint_go) */
  cameraMoves: number;
  /** Homes on a server: addresses of the contents by the first part of their names */
  resources?: Record<string, string>;
  /** Homes on a server: pictures equal to another one, with the name of the first one */
  copies?: Record<string, string>;
  /** Homes on a server: the browser whose command led to this state */
  by?: string;
  /**
   * Number of the view: the same while level, cameras and the like are kept (set when the state
   * is applied, see viewFollow.ts)
   */
  view?: number;
  /** What the view of this window follows (set when the state is applied) */
  follow?: ViewFollow;
};

/** Calls `fn` for every piece, hidden ones too, expanding groups. */
export function forEveryPiece(items: Furniture[], fn: (p: Piece) => void): void {
  for (const item of items) {
    if (item.type === "group") forEveryPiece(item.items, fn);
    else fn(item);
  }
}

/** Calls `fn` for every visible piece, expanding groups. */
export function forEachPiece(items: Furniture[], fn: (p: Piece) => void): void {
  for (const item of items) {
    if (item.type === "group") {
      if (item.attrs.visible !== false) forEachPiece(item.items, fn);
    } else if (item.attrs.visible !== false) {
      fn(item);
    }
  }
}

/**
 * Visible pieces with the ID and level of their top-level element: the piece
 * itself, or the group it belongs to (a group is selected and moved as a whole).
 */
export function piecesWithTop(
  items: Furniture[],
): { piece: Piece; topId: string | null; level: string | null }[] {
  const out: { piece: Piece; topId: string | null; level: string | null }[] = [];
  for (const item of items) {
    if (item.attrs.visible === false) continue;
    if (item.type === "group") {
      forEachPiece(item.items, (piece) =>
        out.push({ piece, topId: item.attrs.id, level: item.attrs.level ?? piece.attrs.level }),
      );
    } else {
      out.push({ piece: item, topId: item.attrs.id, level: item.attrs.level });
    }
  }
  return out;
}

/** Calls `fn` for every group (recursively). */
export function forEachGroup(items: Furniture[], fn: (g: FurnitureGroup) => void): void {
  for (const item of items) {
    if (item.type === "group") {
      fn(item);
      forEachGroup(item.items, fn);
    }
  }
}

/** CSS color from an ARGB number; RGB-only colors (alpha 0) are treated as opaque. */
export function cssColor(argb: number | null | undefined, fallback: string): string {
  if (argb === null || argb === undefined) return fallback;
  const rgb = argb & 0xffffff;
  return `#${rgb.toString(16).padStart(6, "0")}`;
}

/** Polygon outline of a wall: left side forward, right side backward. */
export function wallPolygon(s: WallShape): Pt[] {
  return [...s.left, ...[...s.right].reverse()];
}

/** Whether an item on `itemLevel` belongs to the level `levelId` (no levels = everything). */
export function onLevel(itemLevel: string | null, levelId: string | null): boolean {
  return levelId === null || itemLevel === levelId || (itemLevel === null && levelId === null);
}

/** Elevation and elevation index of a level (0 for homes without levels). */
function levelPosition(home: Home, id: string | null): { elevation: number; index: number } | null {
  const l = home.levels.find((lv) => lv.attrs.id === id);
  return l ? { elevation: l.attrs.elevation, index: l.attrs.elevation_index ?? 0 } : null;
}

/** True if `own` is a lower level at the same elevation as `level` (Sweet Home 3D's rule). */
function sameElevationBelow(
  own: { elevation: number; index: number },
  level: { elevation: number; index: number },
): boolean {
  return own.elevation === level.elevation && own.index < level.index;
}

/**
 * Like Sweet Home 3D's `Wall.isAtLevel`: walls of the level, of lower levels at the same
 * elevation, and walls of levels below that reach into this level.
 */
export function wallAtLevel(home: Home, wall: Wall, levelId: string | null): boolean {
  if (levelId === null || wall.attrs.level === levelId) return true;
  const own = levelPosition(home, wall.attrs.level);
  const level = levelPosition(home, levelId);
  if (!own || !level) return false;
  const a = wall.attrs;
  const height = Math.max(a.height ?? home.attrs.wall_height ?? 250, a.height_at_end ?? 0);
  return (
    sameElevationBelow(own, level) ||
    (own.elevation < level.elevation && own.elevation + height > level.elevation)
  );
}

/**
 * Like Sweet Home 3D's `HomePieceOfFurniture.isAtLevel`: pieces of the level, of lower
 * levels at the same elevation, and pieces of levels below whose top reaches into this
 * level (staircases up to its floor, other pieces above its floor thickness).
 */
export function pieceAtLevel(home: Home, piece: Piece, levelId: string | null): boolean {
  if (levelId === null || piece.attrs.level === levelId) return true;
  const own = levelPosition(home, piece.attrs.level);
  const level = levelPosition(home, levelId);
  if (!own || !level) return false;
  if (sameElevationBelow(own, level)) return true;
  // A reference object that is cut (a scanned house) shows its cut on every level
  if (isReference(piece) && sectionHeight(piece) !== null) return true;
  if (own.elevation >= level.elevation) return false;
  // Reference objects (terrain, scans) lie under the plan of every level above theirs
  if (isReference(piece)) return true;
  const a = piece.attrs;
  const top = own.elevation + (a.elevation ?? 0) + (a.height_in_plan ?? a.height);
  if (a.staircase_cut_out_shape) return top >= level.elevation;
  const floor = home.levels.find((l) => l.attrs.id === levelId)?.attrs.floor_thickness ?? 12;
  return top > level.elevation + floor;
}

/** Piece property marking a reference object (terrain, scan, neighbor house). */
export const REFERENCE_PROPERTY = "mySweetHome.reference";

/** True for a reference object: shown in the plan and in 3D, but not picked or snapped to. */
export function isReference(piece: Piece): boolean {
  return (
    piece.properties?.some((pr) => pr.name === REFERENCE_PROPERTY && pr.value === "true") ?? false
  );
}

/** Piece properties of reference objects (set with `furniture_update`). */
export const PLAN_HIDDEN_PROPERTY = "mySweetHome.planHidden";
export const HIDDEN_3D_PROPERTY = "mySweetHome.hidden3d";
export const PLAN_OPACITY_PROPERTY = "mySweetHome.planOpacity";
export const SECTION_HEIGHT_PROPERTY = "mySweetHome.sectionHeight";
export const SECTION_SNAP_PROPERTY = "mySweetHome.sectionSnap";
export const TERRAIN_PROPERTY = "mySweetHome.terrain";

function pieceProperty(piece: Piece, name: string): string | null {
  return piece.properties?.find((pr) => pr.name === name)?.value ?? null;
}

/** True for a reference object that is hidden in the plan only (it still shows in 3D). */
export function hiddenInPlan(piece: Piece): boolean {
  return isReference(piece) && pieceProperty(piece, PLAN_HIDDEN_PROPERTY) === "true";
}

/** True for a reference object that is hidden in 3D only (it still shows in the plan). */
export function hiddenIn3d(piece: Piece): boolean {
  return isReference(piece) && pieceProperty(piece, HIDDEN_3D_PROPERTY) === "true";
}

/** Opacity of a reference object in the plan (0 to 1), or null for the default. */
export function planOpacity(piece: Piece): number | null {
  if (!isReference(piece)) return null;
  const v = Number.parseFloat(pieceProperty(piece, PLAN_OPACITY_PROPERTY) ?? "");
  return Number.isFinite(v) ? Math.max(0, Math.min(1, v)) : null;
}

/**
 * Height in cm above the floor of the shown level at which the plan cuts a reference object
 * instead of showing it from above, or null (no cut).
 */
export function sectionHeight(piece: Piece): number | null {
  if (!isReference(piece)) return null;
  const v = Number.parseFloat(pieceProperty(piece, SECTION_HEIGHT_PROPERTY) ?? "");
  return Number.isFinite(v) && v >= 0 ? v : null;
}

/** True if the lines of the cut through a reference object attract the pointer. */
export function sectionSnaps(piece: Piece): boolean {
  return sectionHeight(piece) !== null && pieceProperty(piece, SECTION_SNAP_PROPERTY) === "true";
}

/** True for a reference object that is marked as terrain. */
export function isTerrain(piece: Piece): boolean {
  return isReference(piece) && pieceProperty(piece, TERRAIN_PROPERTY) === "true";
}

/** True for terrain shown in 3D: the flat ground makes room for it there. */
export function replacesGround(piece: Piece): boolean {
  return isTerrain(piece) && !hiddenIn3d(piece);
}

/**
 * Height above the bottom of a reference object at which the plan of `levelId` cuts it, or
 * null (no cut): its section height is measured from the floor of the shown level.
 */
export function sectionHeightIn(home: Home, piece: Piece, levelId: string | null): number | null {
  const height = sectionHeight(piece);
  if (height === null) return null;
  const own = levelPosition(home, piece.attrs.level)?.elevation ?? 0;
  const shown = levelPosition(home, levelId)?.elevation ?? own;
  return shown + height - own - (piece.attrs.elevation ?? 0);
}

/**
 * True if the plan of the level shows the piece only as a backdrop: a reference object, or a
 * piece of a lower level that reaches up into this one (staircases excepted, their cut-out
 * matters here). The plan draws it faint and does not pick or snap to it.
 */
export function pieceIsBackdrop(home: Home, piece: Piece, levelId: string | null): boolean {
  if (isReference(piece)) return true;
  if (levelId === null || piece.attrs.level === levelId || piece.attrs.staircase_cut_out_shape) {
    return false;
  }
  const own = levelPosition(home, piece.attrs.level);
  const level = levelPosition(home, levelId);
  return !!own && !!level && own.elevation < level.elevation;
}

/** True if the piece can be picked and snapped to in the plan of the level. */
export function piecePickable(home: Home, piece: Piece, levelId: string | null): boolean {
  return pieceAtLevel(home, piece, levelId) && !pieceIsBackdrop(home, piece, levelId);
}
