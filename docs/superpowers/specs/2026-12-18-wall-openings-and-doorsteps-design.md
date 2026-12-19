# Wall openings and doorsteps – design

Date: 2026-12-18 · Status: draft for approval

## 1. Intent

The user plans a real house (bath, shower, basement) and wants the model to look as built:

1. **Wall openings.** Parts of a wall that start at a height, e.g. a shower wall that is solid
   from the floor to 120 cm and again from 180 cm to 238 cm, with the gap over **part of the
   wall's length** only. In the user's words: walls or wall parts that start at a given height.
2. **Doorsteps.** A door at 0 cm shows the ground (grass) through the floor under it; at
   0.5 cm a white strip (the wall's top material). The user wants the floor under doors shown
   exactly: interior doors without a threshold, the floor changing under the closed door leaf;
   exterior doors with a slightly raised stone threshold.

### Why it happens today (findings)

- The 3D view cuts a door's opening from its elevation up (`buildScene.ts`, `openingBrush`).
  On the lowest level the wall starts at the level elevation, so a door at 0 cm removes the
  wall completely across the opening. On upper levels the wall reaches down through the floor
  slab (`LEVEL_WALL_OVERLAP`) and the remaining part shows its top material at floor height.
- Rooms made by double-click (`msh_geometry::enclosed_area`) end at the wall faces. Nothing
  covers the doorstep, so the ground plane (y = −0.5) shows through.
- At 0.5 cm a 0.5 cm sliver of wall stays; its top shows the wall's top color or texture.
- Sweet Home 3D (`PlanController.computeRoomPointsAt`, checked in 7.6.1) adds the doorstep
  of doors at elevation 0 to rooms made by double-click, so floors meet in the middle of the
  wall. We do not, and the user chose not to (section 4.2).
- Sweet Home 3D's `Wall` has `height` and `heightAtEnd` only; there is no bottom elevation.

## 2. Goals, non-goals, anti-goals

Goals
- A wall opening: a rectangular hole of any width, bottom and height in a wall, added in the
  plan, in the CLI and over MCP (one msh-core command), edited like a window.
- Doorsteps under every door, window and wall opening that stands at 0 cm: the floors of the
  rooms on both sides run into the opening and meet under the closed leaf; exterior doors get
  a stone threshold with height and color or texture.
- Existing homes look right at once, without editing their rooms, also homes whose rooms
  already reach into doorsteps (Sweet Home 3D's double-click).
- Files still open in Sweet Home 3D 7.x (compat-check green).

Non-goals
- A "starts at height" attribute on walls (rejected, section 4.1).
- Changing room outlines or room areas because of doors (areas stay as for a floor-area
  calculation: door niches are not counted).
- Arched or shaped wall openings (rectangular only for now).
- Doorsteps for pieces above 0 cm (a door at 0.5 cm keeps today's look; the user sets such
  doors back to 0 cm).

Anti-goals
- Two ways to the same result (user rule: one way per result). No second "wall with bottom"
  tool next to the opening; one place to set a threshold (the door).
- Editing the home slower than today (measure with `scripts/perf.ps1`).

## 3. Constraints

- Every user action is a msh-core command (UI, CLI, MCP from one registry).
- `.sh3d` stays compatible; our own data goes into `<property name="mySweetHome.*">`
  elements, as for roofs, stairs and floor openings.
- Windows only; tests for new commands in `crates/msh-core/tests/cmd_<module>.rs`, pure
  frontend logic in `*.test.ts`; UI strings English in `t()`, German in `de.json`.
- The name "opening" is taken by floor openings (`opening_add`, `mySweetHome.opening`).

## 4. Approaches (decided with the user)

### 4.1 Wall openings

| | Approach | Trade-off |
|---|---|---|
| **A (chosen)** | A *wall opening* piece: a door/window piece without frame, rectangular cut-out, generated model | Sweet Home 3D shows the same hole (it is a window to it); the wall stays one wall with its textures, joins and length; fits the pattern of floor openings |
| B | Walls get a bottom ("starts at") | The shower wall becomes four walls with more joins; Sweet Home 3D has no bottom and shows the gap closed |
| C | Both | Two ways to one result |

The user picked A because the gap covers part of a wall and Sweet Home 3D shows it the same.
A wall part that "starts at 180 cm" over a passage is an opening from 0 to 180 cm.

### 4.2 Doorsteps

| | Approach | Trade-off |
|---|---|---|
| **A (chosen)** | The doorstep belongs to the door: computed each time from the door and the rooms on both sides; the threshold setting is stored on the door | Follows a moved door; existing homes are right at once; room areas stay correct. Sweet Home 3D does not know the setting and keeps showing the gap |
| B | Doorsteps as real things in the file: room outlines extended to the leaf, stone threshold as a generated piece | Sweet Home 3D shows both, but every door move must drag room outlines and threshold along; room areas include door niches; old rooms need a fix-up command |

The user picked A.

## 5. Design

### 5.1 Wall openings

**Model.** A `doorOrWindow` piece (kind `DoorOrWindow`) named "Wall opening", with:
- `width`, `height`, `elevation` = the opening (bottom = elevation), `depth` = wall thickness,
  `wallThickness` 1, `wallDistance` 0, `wallCutOutOnBothSides` true, `boundToWall` true,
  no sashes, no cut-out shape (the whole front is cut).
- A generated OBJ model: the four faces of the reveal (looking into the hole), in a light
  neutral color, so Sweet Home 3D shows the reveal. In our 3D view the cut wall already shows
  its reveal (cut faces get the wall's top material), so the piece itself is left out of the
  3D scene, like floor openings.
- Property `mySweetHome.wallOpening` (JSON, e.g. `{"version":1}`) marks the piece, so plan,
  3D view and dialogs recognize it.
- The model is made for a unit box and scaled by the piece size (as Sweet Home 3D scales
  models), so resizing needs no new model.

**Command** `wall_opening_add` (module `commands/wall_opening.rs`): `wall_id`, `offset`
(cm from the wall start, along the wall), `width`, `elevation` (bottom), `height`, optional
`name`. Validation: inside the wall length, width ≥ 5 cm, height ≥ 5 cm, top not above the
wall height at that point. It places the piece like `furniture_add_in_wall`
(`fit_in_wall`) and returns its id. Moving, resizing and raising use `furniture_update` and
the handles like any window (one way); a thicker wall refits it through `refit_openings`.
*Builder's call:* `fit_in_wall`/`refit_openings` take a piece's current depth as its real
depth when it has no catalog id; for wall openings the wall thickness is always the depth,
so the opening keeps filling the whole wall.

**Plan.** An opening with a bottom above 0 cm: the wall stays drawn, the opening's outline is
dashed over it (it lies above the plan's cut height). An opening at 0 cm: the wall is cleared
across its width like a door, outline drawn, no sash. Exports and prints (`msh-export`) draw
the same.

**UI.** A tool "Wall opening" in the plan's tool bar (next to doors and windows): a click on a
wall places an opening of 90 × 60 cm with its bottom at 120 cm (defaults remembered as the
last values used), centered under the pointer, then it is selected; the furniture dialog edits
width, height and elevation. German: „Aussparung".

### 5.2 Doorsteps

**Which pieces.** Every door, window and wall opening whose elevation is 0 (±0.01 cm) and that
stands in a wall (parallel to it, center inside it), on a level shown in 3D.

**Geometry** (computed in Rust, `msh-geometry`, one implementation for the app and exports):
- The doorstep is the part of the wall polygon under the opening: across the full wall
  thickness, along the cut width of the piece (`width × wallWidth`, offset by `wallLeft`).
- The **leaf line** splits it. A door's closed leaf sits on the side it opens to (the front of
  the piece, local +y): the leaf line is the wall face on that side. A wall opening (no leaf)
  is split in the middle of the wall.
- Each side of the leaf line belongs to the room found just beyond the wall face on that side
  (point 1 cm in front of the face, room on the same level with a visible floor). Interior
  door: the room on the side away from the leaf fills the doorstep up to the leaf; the room on
  the leaf side ends at its wall as today.
- **Threshold** setting of the piece:
  - `auto` (no property; default): a door with a room on one side only is an exterior door
    and gets a stone threshold; otherwise none. Wall openings: none. *Builder's call:* the
    model has no door flag (`PieceKind::DoorOrWindow` only), so every door or window at 0 cm
    except wall openings counts as a door; a floor-length window in an outer wall is a
    French window and gets a sill too.
  - `none`: floors as above; with a room on one side only, that room's floor runs through
    the whole wall thickness.
  - `stone`: a slab over the part of the doorstep outside the leaf line (from the outer wall
    face to the leaf line; the whole doorstep for a wall opening), its top `height` cm above
    the floor (default 2 cm), with color (default light grey) or texture; the room side up to
    the leaf line is that room's floor. *Builder's call:* when the leaf line is the outer face
    (a door opening outwards, or set the wrong way round), the stone covers the whole wall
    thickness instead of vanishing. Since the leaf line is always a wall face, the stone
    covers the whole doorstep in every case; the plan implements it that way.
- Result per piece: a list of parts `{polygon, top elevation, thickness, material}` where
  material is "floor of room X" or the threshold's color/texture. Delivered with the opened
  home and patched on change like `wall_shapes`; only doorsteps of changed doors, walls or
  rooms are recomputed.

**Rooms that already reach into the doorstep** (made by double-click in Sweet Home 3D, drawn
to the wall's middle, or pulled under the door by hand): the change still lies under the
leaf (decided by the user). Where a doorstep is computed, room floors are clipped by the
doorstep polygon in the 3D view, the plan and exports, and the doorstep parts take that
place. The stored room outlines and the room areas do not change.

**Storage.** Property `mySweetHome.threshold` on the piece (JSON: `mode` none|stone, `height`,
`color`, texture reference like wall textures). No property = `auto`. Sweet Home 3D keeps the
property and ignores it.

**Command** `door_threshold_update`: `ids` (doors, windows or wall openings), `mode`
(auto|none|stone), `height`, `color`, `texture` (catalog texture id, embedded like wall
textures). One undo step.

**3D view.** Doorstep parts are slabs like room floors (floor thickness below the top, the
room's floor material or the threshold's material, same polygon offset as floors so they win
against the wall sliver and the ground). Clicking a doorstep part selects its door.

**Plan.** When the plan shows room floors in color or texture, the doorstep parts are filled
the same way; a stone threshold is drawn as a filled rectangle with an outline. Without
floor colors the plan stays as today.

**Door dialog.** A section "Threshold" for pieces at 0 cm: Automatic / None / Stone, height,
color or texture (texture picker as for walls). Several selected doors are edited together.

### 5.3 Docs and tests

- `ARCHITECTURE.md`: a new section for both features.
- Rust tests: `cmd_wall_opening.rs` (add, validation, refit on wall thickness, round trip
  through `.sh3d`), `cmd_threshold.rs` (modes, undo, texture embedding); geometry tests in
  `msh-geometry` (leaf line, interior/exterior, room lookup, opening in the middle).
- Frontend tests for the plan drawing decisions and the doorstep meshes.
- `compat-check.ps1` with a home that has wall openings and thresholds.
- Real-app check over CDP (memory: real-app-driving): shower wall with an opening, interior
  and exterior door at 0 cm on the lowest and an upper level; `perf.ps1` before and after.

## 6. Left to the builder

- Exact JSON field names and the reveal model's color.
- How doorstep parts are keyed for the patch and the 3D geometry cache.
- How the plan export draws dashed openings (follow the app plan).
- Whether the door's frame model visibly pokes into a raised stone threshold; if it does,
  note it in `OFFENE-PUNKTE`-style open points rather than altering door models.
