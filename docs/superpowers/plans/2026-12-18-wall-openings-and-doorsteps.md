# Wall openings and doorsteps Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Rectangular wall openings (a frameless door/window piece) and computed doorsteps
under every door, window and wall opening at 0 cm (floors meet under the door leaf; exterior
doors get a stone threshold).

**Architecture:** Doorstep geometry and the room floors clipped by it are computed once in
Rust (`msh-geometry::doorstep`) and delivered with the opened home and its patches, like
`wall_shapes`; 3D view, plan and plan export draw from that. Wall openings are generated
`DoorOrWindow` pieces (pattern of floor openings in `commands/opening.rs`); thresholds are a
`mySweetHome.threshold` property set by `door_threshold_update`.

**Tech Stack:** Rust (msh-geometry with `geo`, msh-core, msh-export, Tauri state), React +
TypeScript + three.js (three-bvh-csg), Vitest.

**Spec:** `docs/superpowers/specs/2026-12-18-wall-openings-and-doorsteps-design.md`

## Global Constraints

- Every user action is a msh-core command; UI, CLI and MCP use the registry.
- Own data only in `<property name="mySweetHome.*">`; `.sh3d` must pass `scripts/compat-check.ps1`.
- Property names: `mySweetHome.wallOpening`, `mySweetHome.threshold`.
- Commands: `wall_opening_add`, `door_threshold_update`.
- Doorsteps only for pieces with `|elevation| <= 0.01` cm.
- Defaults: new wall opening 90 × 60 cm, bottom 120 cm; stone threshold 2 cm, color `#C8C8C8`.
- Minimum wall-opening width and height: 5 cm.
- Room outlines and room areas are never changed by doorsteps.
- Code, comments, UI strings, commits in English; UI strings in `t()`, German in `app/src/i18n/de.json`.
- Commit by path only (never `git add -A`); no `.sh3f`/`.sh3t`, nothing from `tests/corpus/private/`.
- Work in worktree `.claude/worktrees/wall-openings-doorsteps`, branch `feat/wall-openings-doorsteps`. Its upstream is `origin/main`: never `git push` without an explicit branch name and the user's yes.
- PowerShell 5.1 for scripts (no `&&`).

## Review Focus

1. A door at 0 cm in an arc wall, or not parallel to any wall: no doorstep, no panic (test in Task 1).
2. A door at 0 cm with no room on either side (a garden wall gate): no doorstep (Task 1).
3. A doorstep that splits a narrow room into two floor pieces: the clipped floor has two polygons and both are drawn (Tasks 1 and 5).
4. A threshold texture survives save → reopen and undo/redo (its image is referenced only from the property) (Task 3).
5. A door inside a furniture group still gets its doorstep (Task 1).

---

### Task 1: Doorstep geometry in msh-geometry

**Files:**
- Create: `crates/msh-geometry/src/doorstep.rs`
- Modify: `crates/msh-geometry/src/lib.rs` (`pub mod doorstep;`)

**Interfaces:**
- Produces (all `Serialize`, `#[serde(rename_all = "camelCase")]`):
  - `pub const THRESHOLD_PROPERTY: &str = "mySweetHome.threshold";`
  - `pub const WALL_OPENING_PROPERTY: &str = "mySweetHome.wallOpening";`
  - `pub enum ThresholdMode { None, Stone }` (serde lowercase)
  - `pub struct ThresholdData { pub mode: ThresholdMode, pub height: f32, pub color: Option<String>, pub texture: Option<msh_model::Texture> }` (also `Deserialize`; color `#RRGGBB`)
  - `pub fn threshold_of(piece: &Piece) -> Option<ThresholdData>` (None = auto)
  - `pub fn is_wall_opening(piece: &Piece) -> bool`
  - `pub struct DoorstepPart { pub polygon: Vec<Pt>, pub top: f32, pub room: Option<String> }` — `room: None` = threshold material; `top` relative to the level elevation (0 for floors, threshold height for stone)
  - `pub struct Doorstep { pub id: String /* piece id */, pub level: Option<String>, pub parts: Vec<DoorstepPart> }`
  - `pub struct RoomFloor { pub id: String /* room id */, pub polygons: Vec<Vec<Pt>> }`
  - `pub fn doorsteps(home: &Home, shapes: &[WallShape]) -> Vec<Doorstep>`
  - `pub fn clipped_room_floors(home: &Home, doorsteps: &[Doorstep]) -> Vec<RoomFloor>` — only rooms whose floor overlaps a doorstep by more than 0.01 cm²

Rules (the leaf line is always a wall face, so they reduce to these):
- Candidates: every piece (`Home::for_each_piece`, groups included) with `kind == DoorOrWindow`, `|elevation| <= 0.01`, whose center lies inside the polygon of a straight wall on its level that is parallel to it (`|sin(angle − wall angle)| < 0.01`).
- Doorstep polygon = wall polygon ∩ rectangle along the piece: cut width `width × wall_width` (default 1), offset by `wall_left` like `openingBrush` (mirrored with `model_mirrored`), across ±(thickness + depth).
- Front of a piece = `(-sin θ, cos θ)`. Room lookup: room on the same level with `floor_visible != false` containing the point `cut center ± front × (thickness/2 + 1)`; the last such room in `home.rooms` wins.
- Mode: property, else auto = `Stone` if not a wall opening and exactly one side has a room, else `None`.
- `Stone`: one part, whole doorstep, `top = height`, `room = None`.
- `None`, door or window: whole doorstep to the back room (side opposite the front); if there is none, to the front room; neither → no doorstep.
- `None`, wall opening: split along the wall axis; back half to the back room, front half to the front room; a missing side's half goes to the other room; neither → none.

- [ ] **Step 1: Write the failing tests** in `doorstep.rs` `#[cfg(test)] mod tests`, using a home of two rooms (`0..300` and `300..600` in x, 300 deep) separated by a wall from (300,0) to (300,300), thickness 20, plus a door 90 wide at (300,150) with angle 90° (front pointing −x):
  - `interior_door_gives_doorstep_to_back_room`: one part, room = right room id, polygon area ≈ 90 × 20 = 1800, top 0.
  - `exterior_door_gets_stone_by_default`: remove the right room → one part, `room == None`, `top == 2.0`.
  - `threshold_none_runs_inside_floor_through`: as above with property `{"mode":"none","height":2}` → part with room = left room id.
  - `wall_opening_splits_at_axis`: piece with `WALL_OPENING_PROPERTY` → two parts, areas ≈ 900 each, rooms left and right.
  - `raised_piece_has_no_doorstep`: elevation 0.5 → empty.
  - `arc_wall_and_crossing_piece_are_ignored`: arc wall, and piece at angle 0 → empty, no panic.
  - `no_room_on_either_side_has_no_doorstep`.
  - `door_in_group_gets_doorstep`.
  - `clipped_floor_excludes_doorstep`: a room drawn to the wall middle (x 0..310) → `RoomFloor` with one polygon of area 310·300 − 90·10; a 15 cm deep room crossing the doorstep fully → two polygons.
- [ ] **Step 2:** Run `cargo test -p msh-geometry doorstep` — expect compile errors / FAIL.
- [ ] **Step 3:** Implement the interface above with `geo` `BooleanOps` (`intersection`, `difference`), coordinates rounded with `round_cm` (private in `lib.rs`: make it `pub(crate)`).
- [ ] **Step 4:** Run `cargo test -p msh-geometry` — PASS.
- [ ] **Step 5:** Commit `crates/msh-geometry/src/doorstep.rs crates/msh-geometry/src/lib.rs` — "Compute doorsteps under doors at floor level".

### Task 2: `wall_opening_add`

**Files:**
- Create: `crates/msh-core/src/commands/wall_opening.rs`
- Modify: `crates/msh-core/src/commands/mod.rs` (module + `register`), `crates/msh-core/src/commands/furniture.rs` (`fit_in_wall`, `refit_openings`: wall openings always take the wall thickness as depth)
- Test: `crates/msh-core/tests/cmd_wall_opening.rs`

**Interfaces:**
- Consumes: `msh_geometry::doorstep::{WALL_OPENING_PROPERTY, is_wall_opening}`; `generated::{store_model, ModelPart, ModelTriangle}`; `furniture::{fit_in_wall, set_property}`.
- Produces: command `wall_opening_add` with params `{ wall_id: String, offset: f32, width: f32, elevation: f32, height: f32, name: Option<String> }`, result `{ "id", "x", "y", "angle_deg" }`.

Piece: `kind DoorOrWindow`, name default "Wall opening", `depth` = wall thickness, `wall_thickness` 1, `wall_distance` 0, `wall_cut_out_on_both_sides` true, `bound_to_wall` true, `movable` default, placeholder icon (`model_package::placeholder_icon`), property `mySweetHome.wallOpening` = `{"version":1}`. Model `wall_opening` OBJ: the four inner faces of the unit box x∈[−0.5,0.5], y∈[0,1], z∈[−0.5,0.5], normals into the hole, part `wall_opening_reveal` color `[0.9, 0.9, 0.88]`.

- [ ] **Step 1: Write the failing tests** (`mod common;`, helpers `new_doc`, `run`, `run_err`, `check_undo_redo`, `save_and_reopen`):
  - `adds_opening_in_wall`: wall 0,0→400,0 thickness 20 height 250; add offset 200 width 90 elevation 120 height 60 → piece kind DoorOrWindow, x ≈ 200, y ≈ 0, width 90, height 60, elevation 120, depth 20, property present, model resource exists; undo/redo.
  - `rejects_bad_input`: offset 500 → error contains "outside the wall"; width 4 → "at least 5 cm"; elevation 200 height 60 → "above the wall"; unknown wall → "unknown wall".
  - `sloped_wall_uses_height_at_point`: `height` 250, `height_at_end` 150; offset 360 elevation 120 height 60 fails, offset 40 succeeds.
  - `thicker_wall_refits_opening`: `wall_update` thickness 30 → opening depth 30, still centered on the axis.
  - `survives_save_and_reopen`: property and model kept.
- [ ] **Step 2:** `cargo test -p msh-core --test cmd_wall_opening` — FAIL.
- [ ] **Step 3:** Implement; placement like `furniture_add_in_wall` (angle along the wall, `fit_in_wall`).
- [ ] **Step 4:** `cargo test -p msh-core --test cmd_wall_opening` and `--test cmd_furniture` — PASS.
- [ ] **Step 5:** Commit the three files and the test — "Add wall openings".

### Task 3: `door_threshold_update`

**Files:**
- Create: `crates/msh-core/src/commands/threshold.rs`
- Modify: `crates/msh-core/src/commands/mod.rs`, `crates/msh-core/src/document.rs` (`referenced_contents` adds the image of a threshold texture)
- Test: `crates/msh-core/tests/cmd_threshold.rs`

**Interfaces:**
- Consumes: `ThresholdData`, `ThresholdMode`, `THRESHOLD_PROPERTY`, `threshold_of`; `wall::texture_for(doc, Some(id), "thresholdTexture")`; `furniture::set_property`.
- Produces: command `door_threshold_update` with params `{ ids: Vec<String>, mode: "auto" | "none" | "stone", height: Option<f32>, color: Option<String>, texture: Option<String> }`; `auto` removes the property; otherwise unspecified fields keep the stored value, then the defaults (2 cm, `#C8C8C8`); `texture: ""` removes it. Result `{ "updated": [ids] }`.

- [ ] **Step 1: Write the failing tests:**
  - `sets_and_clears_threshold`: target = a piece made by `wall_opening_add` (needs no catalog) → `mode stone height 3` stores `{"mode":"stone","height":3,...}`; `mode auto` removes it; undo/redo with `check_undo_redo`.
  - `rejects_non_openings`: a plain piece pushed into `home_mut().furniture` → error contains "not a door, window or wall opening"; height −1 or > 20 → error containing "height".
  - `texture_survives_save`: in an `isolated_catalog("texture_survives_save")` child, import a PNG (`png_bytes`) with `texture_import` as `cmd_import.rs` does, set it with `texture: <id>` → after `save_and_reopen` the property's `texture.image` names an existing entry; `check_undo_redo` passes.
- [ ] **Step 2:** `cargo test -p msh-core --test cmd_threshold` — FAIL.
- [ ] **Step 3:** Implement; one undo step for all ids.
- [ ] **Step 4:** `cargo test -p msh-core` — PASS.
- [ ] **Step 5:** Commit — "Add door thresholds".

### Task 4: Deliver doorsteps and clipped floors to the app

**Files:**
- Modify: `app/src-tauri/src/state.rs` (`HomeView` gains `doorsteps`, `room_floors`), `crates/msh-core/src/patch.rs` (`HomeChanges` gains `doorsteps: Option<ListPatch>`, `room_floors: Option<ListPatch>`, both keyed by `id`, included in `is_empty`), `app/src/model.ts` (types `Doorstep`, `DoorstepPart`, `RoomFloor`; `OpenedHome.doorsteps`, `OpenedHome.roomFloors`), `app/src/homePatch.ts`, `app/src/store.ts` (`shareStructure` for both)
- Test: `crates/msh-core/tests/patch.rs`, `app/src/homePatch.test.ts`

**Interfaces:**
- Consumes: Task 1 `doorsteps`, `clipped_room_floors`.
- Produces: TS `type DoorstepPart = { polygon: Pt[]; top: number; room: string | null }`, `type Doorstep = { id: string; level: string | null; parts: DoorstepPart[] }`, `type RoomFloor = { id: string; polygons: Pt[][] }`.

- [ ] **Step 1:** Failing tests: Rust `patch.rs` — moving a door changes only its doorstep entry; deleting the door removes it (order patch). TS `homePatch.test.ts` — applying a patch with `doorsteps`/`roomFloors` updates them and keeps unchanged entries identical (`toBe`).
- [ ] **Step 2:** Run `cargo test -p msh-core --test patch` and `pnpm test homePatch` (in `app/`) — FAIL.
- [ ] **Step 3:** Implement; compute both next to `wall_shapes` wherever `state.rs` computes them.
- [ ] **Step 4:** Both test runs PASS; `cargo build -p msh-app` compiles.
- [ ] **Step 5:** Commit — "Send doorsteps and clipped room floors to the app".

### Task 5: 3D view

**Files:**
- Create: `app/src/view3d/doorsteps.ts`, `app/src/view3d/doorsteps.test.ts`
- Modify: `app/src/view3d/buildScene.ts` (`buildRooms` uses `opened.roomFloors` polygons for the floor shape when present — one `THREE.Shape` per polygon, stair holes as before), `app/src/view3d/View3D.tsx` (add `buildDoorsteps` group; skip wall-opening pieces like floor openings at the `isOpening` check), `app/src/view3d/select3d.ts` (`doorstep:<pieceId>` selects that piece)

**Interfaces:**
- Produces: `export function buildDoorsteps(opened: OpenedHome, levels: Map<string | null, LevelInfo>, shown: Set<string | null>, requestRender: () => void): THREE.Group`; `export function isWallOpening(p: Piece): boolean` (in `app/src/plan2d/stair.ts` next to `isOpening`); `export function thresholdOf(p: Piece): ThresholdData | null`.
- Part mesh: extruded slab of `polygon`, top at `elevation + top`, down to `elevation − floorThickness`; material = room floor material (reuse the code `buildRooms` uses: color, texture, shininess, `FLOOR_OFFSET_UNITS` polygon offset) or threshold color/texture; mesh name `doorstep:<pieceId>`.

- [ ] **Step 1:** Failing Vitest tests: `buildDoorsteps` makes one mesh named `doorstep:door1` whose bounding box top is at level elevation + 2 for a stone part and + 0 for a floor part; a room with a `RoomFloor` of two polygons gives a floor geometry covering both (bounding box) in `buildRooms`; `elementOf` maps `doorstep:door1` to the piece.
- [ ] **Step 2:** `pnpm test view3d` — FAIL.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** `pnpm test` — PASS.
- [ ] **Step 5:** Commit — "Show doorsteps and thresholds in 3D".

### Task 6: Plan and plan export

**Files:**
- Modify: `app/src/plan2d/drawPlan.ts` (room fill from `roomFloors` polygons; doorstep parts filled with the room's fill when floors are drawn in color, i.e. the branch at the `floor_color` fill; stone part: filled `#C8C8C8`/threshold color with `wallStroke` outline; `drawDoorOrWindow` for wall openings: elevation > 0.01 → do not clear the wall, draw the outline dashed `[4px, 3px]`; at 0 → clear like a door, outline, no sash), `crates/msh-export/src/plan.rs` (`draw_door_or_window` and rooms likewise, using `msh_geometry::doorstep`)
- Test: `app/src/plan2d/drawPlan.test.ts`, the existing export tests in `crates/msh-export` (add one)

- [ ] **Step 1:** Failing tests: drawing a raised wall opening issues no background `fillRect` over the wall and one dashed `strokeRect`; a stone doorstep issues a fill with the threshold color; export SVG of a raised wall opening contains `stroke-dasharray`.
- [ ] **Step 2:** `pnpm test drawPlan` and `cargo test -p msh-export` — FAIL.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** Both PASS.
- [ ] **Step 5:** Commit — "Draw wall openings and doorsteps in the plan".

### Task 7: UI – tool and threshold section

**Files:**
- Create: `app/src/plan2d/wallOpeningTool.ts`, `app/src/panels/ThresholdSection.tsx`
- Modify: `app/src/ui/commands.ts` (command `wallOpening.add`, label `t("Wall opening…")`, icon `opening`, hint `t("A rectangular hole in a wall, e.g. a niche or a pass-through: click on a wall")`), `app/src/ui/ToolBar.tsx` (append `"wallOpening.add"` to the variants that hold `"opening.add"` — there is no door tool; this group is where openings live), `app/src/panels/PropertiesPanel.tsx` (render `ThresholdSection` for `DoorOrWindow` pieces with `|elevation| <= 0.01`, several selected together), `app/src/i18n/de.json`
- Test: `app/src/plan2d/wallOpeningTool.test.ts`

**Interfaces:**
- Consumes: `nearestWall(home, levelId, p, maxDistance)` from `plan2d/interaction.ts`; commands `wall_opening_add`, `door_threshold_update`; `TextureField` for the texture.
- Produces: `export function wallOpeningParams(home: Home, levelId: string | null, p: Pt, last: { width: number; elevation: number; height: number }): { wall_id: string; offset: number; width: number; elevation: number; height: number } | null` — offset clamped so the opening stays inside the wall; null when no wall within 30 cm. Last values remembered in `preferences` (key `wallOpeningSize`), defaults 90 / 120 / 60.
- German: "Wall opening…" → „Aussparung…", "Threshold" → „Schwelle", "Automatic" → „Automatisch", "None" → „Keine", "Stone" → „Stein".

- [ ] **Step 1:** Failing tests for `wallOpeningParams`: click 5 cm beside a wall at offset 30 with width 90 → offset 45 (clamped); click far away → null.
- [ ] **Step 2:** `pnpm test wallOpeningTool` — FAIL.
- [ ] **Step 3:** Implement tool (one point pick, label `t("Wall opening: click on a wall · Esc cancels")`), command, panel section, translations.
- [ ] **Step 4:** `pnpm test`; `node scripts/i18n-check.mjs --missing` in `app/` lists none of the new texts — PASS.
- [ ] **Step 5:** Commit — "Add wall opening tool and threshold settings".

### Task 8: Docs, checks in the real app, compat

**Files:**
- Modify: `docs/ARCHITECTURE.md` (new section "4.63 Wall openings and doorsteps (2026-12-xx)": what, commands, properties, rules of Task 1, plan drawing, what Sweet Home 3D shows), `crates/msh-core/tests/build_house.rs` or `scripts/compat-check.ps1` input so a home with a wall opening and a threshold is checked by the original reader.

- [ ] **Step 1:** Add the compat case; run `.\scripts\compat-check.ps1` — PASS (file opens, the opening is a door/window with its model).
- [ ] **Step 2:** `.\scripts\check.ps1` — all green.
- [ ] **Step 3:** Real app (memory "real-app-driving": WebView2 debug port + CDP): shower wall with opening 120–180 cm, interior door and exterior door at 0 cm on the lowest and on an upper level, a room reaching to the wall middle; screenshots of 3D and plan; set a texture on a threshold in the dialog. Save the screenshots to the scratchpad and show them to the user.
- [ ] **Step 4:** `.\scripts\perf.ps1 -Release` before (on `origin/main`) and after; report the times of each stage. Doorstep computation must not add a measurable step to typical edits.
- [ ] **Step 5:** Write ARCHITECTURE section; commit by path — "Document wall openings and doorsteps".
