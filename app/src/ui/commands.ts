// UI commands: one definition per user action, shared by the menu bar, the tool bar, the
// keyboard shortcuts and the command search (Ctrl+K). The actions themselves run commands
// of the msh-core registry, so UI, CLI and MCP stay equivalent.

import { api } from "../api";
import { errorText } from "../errorText";
import { t } from "../i18n";
import { useLayoutStore } from "../layout/layout";
import {
  closeView3DWindow,
  openView3DWindow,
  sendView3DAction,
  type View3DAction,
} from "../layout/view3dWindow";
import { forEachPiece } from "../model";
import { levelGuides } from "../plan2d/guides";
import { isRoof } from "../plan2d/roof";
import { addRoof, startRoofRectangle } from "../plan2d/roofTool";
import { startOpening, startStair } from "../plan2d/stairTool";
import { startWallOpening } from "../plan2d/wallOpeningTool";
import { type Platform, platform } from "../platform";
import { newHomeParams, prefs, usePreferences } from "../preferences";
import { clearRecentHomes, recentHomes, recentLabel, removeRecentHome } from "../recentHomes";
import { syncCameras, type Tool, useStore, VISITOR_ID } from "../store";
import { LEVELS_3D_OPTIONS, levels3dMode } from "../view3d/levels3d";
import { STANDARD_VIEWS, standardViewLabel } from "../view3d/standardViews";
import { view3dAction } from "../view3d/view3dBridge";
import { discardChanges, downloadHome } from "../web/homeActions";
import { useSession } from "../web/session";
import { askConfirm, tell } from "./ask";
import type { IconName } from "./Icon";
import { keyTarget, modalOpen } from "./keyTarget";
import { planActions } from "./planBridge";
import { type ToolKeyState, toolForDigit, toolForLetter, toolShortcut } from "./toolKeys";
import { type DialogName, isDark, useUi } from "./uiStore";
import { stepLabel } from "./undoLabels";

type Need = keyof Platform["can"];

export type Command = {
  id: string;
  label: string;
  icon?: IconName;
  /** Shortcut as shown to the user, e.g. "Ctrl+Shift+S" */
  shortcut?: string;
  /** The shortcut is handled elsewhere (the plan view), not by the global key handler */
  shortcutElsewhere?: boolean;
  /** Longer explanation for tooltips and the command search */
  hint?: string;
  /** Extra words the command search matches */
  keywords?: string;
  /** What the program must be able to do here; without it the command is not offered */
  needs?: Need;
  enabled?: () => boolean;
  checked?: () => boolean;
  run: () => void | Promise<void>;
};

export type MenuEntry =
  | { kind: "command"; command: Command }
  | { kind: "separator" }
  | { kind: "heading"; label: string }
  | {
      kind: "submenu";
      label: string;
      icon?: IconName;
      needs?: Need;
      entries: () => MenuEntry[];
    };

export type Menu = { label: string; entries: () => MenuEntry[] };

// ---------------------------------------------------------------- state helpers

const store = () => useStore.getState();
const hasHome = () => !!store().opened;
/** Selected elements of the home (the visitor is no element). */
const selected = () => store().selection.filter((id) => id !== VISITOR_ID);
const hasSelection = () => hasHome() && selected().length > 0;
/** The 3D view shows the aerial view (its standard views and the projection apply) */
const inAerialView = () => hasHome() && store().viewMode !== "observer";
const run = (command: string, params?: Record<string, unknown>) => store().run(command, params);

/** Selects the elements a command created. */
function selectResult(result: unknown): void {
  const r = result as { id?: string; ids?: string[] } | undefined;
  if (r?.ids) store().setSelection(r.ids);
  else if (r?.id) store().setSelection([r.id]);
}

/** Selected top-level furniture, in selection order. */
function selectedFurniture(): string[] {
  const home = store().opened?.home;
  if (!home) return [];
  const ids = new Set(home.furniture.map((f) => f.attrs.id).filter(Boolean));
  return selected().filter((id) => ids.has(id));
}

function selectedGroups(): string[] {
  const home = store().opened?.home;
  if (!home) return [];
  const sel = selected();
  return home.furniture
    .filter((f) => f.type === "group" && f.attrs.id && sel.includes(f.attrs.id))
    .map((f) => f.attrs.id as string);
}

function selectedWalls(): string[] {
  const home = store().opened?.home;
  const sel = selected();
  return home ? home.walls.filter((w) => sel.includes(w.attrs.id)).map((w) => w.attrs.id) : [];
}

function sortedLevels() {
  return [...(store().opened?.home.levels ?? [])].sort(
    (a, b) =>
      a.attrs.elevation - b.attrs.elevation ||
      (a.attrs.elevation_index ?? 0) - (b.attrs.elevation_index ?? 0),
  );
}

function currentLevel() {
  const id = store().selectedLevel;
  return store().opened?.home.levels.find((l) => l.attrs.id === id) ?? null;
}

/** The window shows no work yet: a new home without changes. */
export function isUntouched(): boolean {
  const o = store().opened;
  return !o || (!o.path && !o.modified && !o.canUndo);
}

// ---------------------------------------------------------------- actions

export async function chooseFile(): Promise<void> {
  const path = await platform.openFile({
    filters: [
      { name: "Sweet Home 3D", extensions: ["sh3d"] },
      { name: "Home.xml", extensions: ["xml"] },
    ],
  });
  if (!path) return;
  await openFile(path);
}

/** Opens a home file: an untouched window takes it, otherwise a new window opens (like SH3D). */
async function openFile(path: string): Promise<void> {
  if (isUntouched()) await store().openHome(path);
  else await api.newWindow(path);
}

/** Opens a home of the recent list; a file that is gone leaves the list. */
async function openRecent(path: string): Promise<void> {
  // The home of this window: nothing to open
  if (store().opened?.path?.toLowerCase() === path.toLowerCase()) return;
  if (!(await api.fileExists(path).catch(() => false))) {
    removeRecentHome(path);
    await tell(
      t("Open recent"),
      t("The file {path} no longer exists. It was removed from the list.", { path }),
    );
    return;
  }
  await openFile(path);
}

function recentEntries(): MenuEntry[] {
  const list = recentHomes();
  if (list.length === 0) return [{ kind: "heading", label: t("No recent homes") }];
  return [
    ...list.map(
      (path, i): MenuEntry => ({
        kind: "command",
        command: {
          id: `file.recent.${i}`,
          label: `${i + 1}  ${recentLabel(path, list)}`,
          hint: path,
          run: () => openRecent(path),
        },
      }),
    ),
    sep,
    {
      kind: "command",
      command: { id: "file.recent.clear", label: t("Clear list"), run: clearRecentHomes },
    },
  ];
}

export function newHome(): void {
  if (isUntouched()) void run("home_new", newHomeParams());
  else void api.newWindow();
}

/** The home of this page on the server. */
function serverHome() {
  const name = useSession.getState().home;
  if (name === null) throw new Error("no home is open");
  return { name, unsaved: !!store().opened?.modified };
}

async function download(): Promise<void> {
  const home = serverHome();
  // For "Save first"; a saved home stays as it is
  if (home.unsaved) await syncCameras();
  await downloadHome(home.name);
}

/** Chooses a plan tool; tools that create base plan elements unlock the base plan. */
export function chooseTool(tool: Tool): void {
  store().setTool(tool);
  const creates: Tool[] = [
    "wall",
    "arcwall",
    "room",
    "roomauto",
    "polyline",
    "dimension",
    "dimchain",
    "heightdim",
    "elevmark",
    "label",
  ];
  if (creates.includes(tool) && store().opened?.home.attrs.base_plan_locked) {
    void run("home_set", { base_plan_locked: false });
  }
}

/** Opens a dialog of the 3D view, in the separate 3D window if the view is shown there. */
function open3DDialog(dialog: DialogName & View3DAction): void {
  if (useUi.getState().detached) void sendView3DAction(dialog);
  else useUi.getState().openDialog(dialog);
}

export function detach3D(): void {
  const { setDetached } = useUi.getState();
  setDetached(true);
  openView3DWindow(() => setDetached(false)).catch((e) => {
    setDetached(false);
    useStore.setState({ error: errorText(e) });
  });
}

async function addLevel(sameElevation: boolean): Promise<void> {
  const levels = sortedLevels();
  const current = currentLevel();
  const params: Record<string, unknown> = {
    name: t("Level {n}", { n: levels.length || 1 }),
    floor_thickness: prefs().newFloorThickness,
  };
  if (sameElevation && current) {
    params.elevation = current.attrs.elevation;
    params.height = current.attrs.height;
    params.floor_thickness = current.attrs.floor_thickness;
  }
  const result = (await run("level_add", params)) as { id?: string } | undefined;
  // Name the new level right away
  if (result?.id) useUi.getState().setEditingLevel(result.id);
}

/** Position of the shown level among the levels at its elevation, with their number. */
function levelPlace(): { at: number; count: number } | null {
  const level = currentLevel();
  if (!level) return null;
  const same = sortedLevels().filter((l) => l.attrs.elevation === level.attrs.elevation);
  return { at: same.indexOf(level), count: same.length };
}

/** Whether the shown level has a neighbor at its elevation on that side of the tabs. */
function canMoveLevel(by: number): boolean {
  const place = levelPlace();
  return !!place && place.at + by >= 0 && place.at + by < place.count;
}

function moveLevel(by: number): void {
  const level = currentLevel();
  const place = levelPlace();
  if (!level || !place) return;
  void run("level_update", { id: level.attrs.id, elevation_index: place.at + by });
}

/** Deletes the shown level after a confirmation (menu and properties). */
export async function deleteLevel(): Promise<void> {
  const level = currentLevel();
  if (!level) return;
  const yes = await askConfirm({
    title: t("Delete level"),
    message: t(
      'Delete the level "{name}" with all walls, rooms, furniture and other elements on it? Undo restores it.',
      { name: level.attrs.name },
    ),
    confirm: t("Delete"),
    danger: true,
  });
  if (yes) await run("edit_delete", { ids: [level.attrs.id] });
}

/**
 * Rotates the selection by a step, as one undo step. Pieces of furniture alone turn each
 * around its own center; with walls, rooms or other elements among them the whole selection
 * turns around its center.
 */
export function rotateSelection(stepDeg: number): void {
  const opened = store().opened;
  if (!opened) return;
  const sel = selected();
  if (sel.length === 0) return;
  const pieces: string[] = [];
  forEachPiece(opened.home.furniture, (p) => {
    if (p.attrs.id && sel.includes(p.attrs.id)) pieces.push(p.attrs.id);
  });
  if (pieces.length === sel.length) {
    void run("furniture_update", { ids: pieces, rotate_deg: stepDeg });
  } else {
    void run("edit_rotate", { ids: sel, angle_deg: stepDeg });
  }
}

function align(how: string): void {
  const ids = selectedFurniture();
  // The piece selected last leads, like in Sweet Home 3D
  void run("furniture_align", { ids, how, leader: ids[ids.length - 1] });
}

async function about(): Promise<void> {
  const info = await api.appInfo().catch(() => null);
  await tell(
    t("About My Sweet Home"),
    t(
      "My Sweet Home {v0}\n\nA home design app compatible with Sweet Home 3D files (.sh3d, .sh3f, .sh3t). Controllable through the UI, the msh CLI and an MCP server.",
      { v0: info ? `v${info.version}` : "" },
    ),
  );
}

async function exitApp(): Promise<void> {
  // Each window asks to save its changes before it closes
  await platform.closeAllWindows();
}

// ---------------------------------------------------------------- definitions

/** Sizes of the user interface offered in the View menu, in percent. */
export const UI_SCALES = [90, 100, 110, 125, 150];

const multipleFurniture = () => selectedFurniture().length > 1;
const alignCommand = (how: string, label: string, icon: IconName = "align"): Command => ({
  id: `furniture.align.${how}`,
  label,
  icon,
  hint: t("Align the selected furniture to the piece selected last"),
  enabled: multipleFurniture,
  run: () => align(how),
});
const toolCommand = (
  tool: Tool,
  label: string,
  icon: IconName,
  hint: string,
  shortcut?: string,
): Command => ({
  id: `tool.${tool}`,
  label,
  icon,
  hint,
  // Read when shown: the letters can be changed in the preferences
  get shortcut() {
    return shortcut ?? toolShortcut(`tool.${tool}`);
  },
  enabled: hasHome,
  checked: () => store().tool === tool,
  run: () => chooseTool(tool),
});

const onServer = platform.can.server;

const LIST: Command[] = [
  // File
  {
    id: "file.new",
    label: t("New window"),
    icon: "new",
    // Browsers keep Ctrl+N for themselves
    shortcut: onServer ? "Alt+N" : "Ctrl+N",
    run: onServer ? () => void window.open("/", "_blank") : newHome,
  },
  {
    id: "file.open",
    label: t("Open…"),
    icon: "open",
    shortcut: "Ctrl+O",
    // The list of homes; nothing gets lost, the server keeps unsaved changes
    run: onServer ? () => window.location.assign("/") : chooseFile,
  },
  {
    id: "file.save",
    label: t("Save"),
    icon: "save",
    shortcut: "Ctrl+S",
    enabled: hasHome,
    run: () => store().save(),
  },
  {
    id: "file.saveAs",
    label: t("Save as…"),
    icon: "save",
    shortcut: "Ctrl+Shift+S",
    enabled: hasHome,
    run: () => store().save(true),
  },
  {
    id: "file.download",
    label: t("Download"),
    icon: "import",
    hint: t("Get the home as a file (.sh3d) for this computer"),
    needs: "server",
    enabled: hasHome,
    run: download,
  },
  {
    id: "file.discard",
    label: t("Discard changes…"),
    icon: "undo",
    hint: t("Go back to the home as it was saved last"),
    keywords: "revert reset",
    needs: "server",
    enabled: () => !!store().opened?.modified,
    run: async () => void (await discardChanges(serverHome().name)),
  },
  {
    id: "file.print",
    label: t("Print / export…"),
    needs: "files",
    icon: "print",
    shortcut: "Ctrl+P",
    hint: t(
      "Print the home or save it as PDF; export the plan (PDF, SVG, PNG), the furniture list (CSV) or the 3D view (OBJ)",
    ),
    keywords: "pdf svg png csv obj export",
    enabled: hasHome,
    run: () => useUi.getState().openDialog("export"),
  },
  {
    id: "file.preferences",
    label: t("Preferences…"),
    icon: "settings",
    shortcut: "Ctrl+,",
    keywords: "settings options rulers grid magnetism",
    run: () => useUi.getState().openDialog("preferences"),
  },
  {
    id: "file.close",
    label: t("Close window"),
    needs: "windows",
    icon: "close",
    shortcut: "Ctrl+W",
    run: () => platform.closeWindow(),
  },
  {
    id: "file.exit",
    label: t("Exit"),
    needs: "windows",
    icon: "exit",
    keywords: "quit",
    run: exitApp,
  },
  // Edit
  {
    id: "edit.undo",
    // Names the step: "Undo: Wall: changed"
    get label() {
      const step = store().opened?.undoHistory?.[0];
      return step ? t("Undo: {step}", { step: stepLabel(step) }) : t("Undo");
    },
    icon: "undo",
    shortcut: "Ctrl+Z",
    enabled: () => !!store().opened?.canUndo,
    run: () => store().undo(),
  },
  {
    id: "edit.redo",
    get label() {
      const step = store().opened?.redoHistory?.[0];
      return step ? t("Redo: {step}", { step: stepLabel(step) }) : t("Redo");
    },
    icon: "redo",
    shortcut: "Ctrl+Y",
    enabled: () => !!store().opened?.canRedo,
    run: () => store().redo(),
  },
  {
    id: "edit.cut",
    label: t("Cut"),
    icon: "cut",
    shortcut: "Ctrl+X",
    shortcutElsewhere: true,
    enabled: hasSelection,
    run: async () => {
      const ids = selected();
      if (await run("edit_copy", { ids })) await run("edit_delete", { ids });
    },
  },
  {
    id: "edit.copy",
    label: t("Copy"),
    icon: "copy",
    shortcut: "Ctrl+C",
    shortcutElsewhere: true,
    enabled: hasSelection,
    run: () => void run("edit_copy", { ids: selected() }),
  },
  {
    id: "edit.paste",
    label: t("Paste"),
    icon: "paste",
    shortcut: "Ctrl+V",
    shortcutElsewhere: true,
    enabled: hasHome,
    run: () => planActions()?.paste(),
  },
  {
    id: "edit.pasteStyle",
    label: t("Paste style"),
    icon: "pastestyle",
    shortcut: "Ctrl+Shift+V",
    hint: t("Apply the colors, textures and text style of the copied element to the selection"),
    enabled: hasSelection,
    run: () => void run("edit_paste_style", { ids: selected() }),
  },
  {
    id: "edit.duplicate",
    label: t("Duplicate"),
    icon: "duplicate",
    shortcut: "Ctrl+D",
    shortcutElsewhere: true,
    enabled: hasSelection,
    run: () => void run("edit_duplicate", { ids: selected() }).then(selectResult),
  },
  {
    id: "edit.delete",
    label: t("Delete"),
    icon: "delete",
    shortcut: "Del",
    shortcutElsewhere: true,
    enabled: hasSelection,
    run: () => void run("edit_delete", { ids: selected() }),
  },
  {
    id: "edit.selectAll",
    label: t("Select all"),
    icon: "selectall",
    shortcut: "Ctrl+A",
    shortcutElsewhere: true,
    enabled: hasHome,
    run: () => planActions()?.selectAll(),
  },
  {
    id: "edit.selectSimilar",
    label: t("Select similar"),
    icon: "selectall",
    hint: t(
      "Selects all elements of the level of the same kind: all walls, all rooms, the same furniture",
    ),
    enabled: hasSelection,
    run: () => planActions()?.selectSimilar(),
  },
  {
    id: "edit.lockBasePlan",
    label: t("Lock base plan"),
    icon: "lock",
    hint: t(
      "Walls, rooms, dimensions, texts, doors, windows and fixed furniture can no longer be selected in the plan, only movable furniture. Drawing unlocks it.",
    ),
    enabled: hasHome,
    checked: () => store().opened?.home.attrs.base_plan_locked === true,
    run: async () => {
      const lock = store().opened?.home.attrs.base_plan_locked !== true;
      await run("home_set", { base_plan_locked: lock });
      // Locked elements leave the selection, as in Sweet Home 3D
      if (lock) store().setSelection([]);
    },
  },
  // Plan tools
  toolCommand(
    "select",
    t("Select"),
    "select",
    t("Select and move; drag the handles to resize or rotate"),
    "Esc",
  ),
  toolCommand(
    "pan",
    t("Pan"),
    "pan",
    t("Drag to move the plan (also with the right mouse button)"),
  ),
  toolCommand(
    "wall",
    t("Straight walls"),
    "wall",
    t("Click to add points, double-click to finish"),
  ),
  toolCommand("arcwall", t("Round walls"), "arcwall", t("Walls drawn as quarter circle arcs")),
  toolCommand("room", t("Room by corners"), "room", t("Click the corners, double-click to finish")),
  toolCommand(
    "roomauto",
    t("Room from walls"),
    "roomauto",
    t("Click inside walls to create the room of that area"),
  ),
  toolCommand("polyline", t("Lines"), "polyline", t("Click to add points, double-click to finish")),
  toolCommand("dimension", t("Dimension"), "dimension", t("Click start and end point")),
  toolCommand(
    "dimchain",
    t("Dimension chain along a wall"),
    "dimchain",
    t("Click a wall: its doors and windows, the adjoining walls and the whole length, in rows"),
  ),
  toolCommand(
    "heightdim",
    t("Height dimension"),
    "heightdim",
    t("Click where the height of the level is measured"),
  ),
  toolCommand(
    "elevmark",
    t("Elevation mark"),
    "elevmark",
    t("Click where the elevation of the floor is shown, e.g. +2.62"),
  ),
  toolCommand("label", t("Text"), "text", t("Click to place a text")),
  toolCommand("measure", t("Measure"), "measure", t("Measure a distance without adding anything")),
  toolCommand(
    "ruler",
    t("Guide line"),
    "guide",
    t(
      "Draw a guide line that stays in the plan for placing elements; select it and press Del to remove it",
    ),
  ),
  {
    id: "plan.clearGuides",
    label: t("Delete guide lines of this level"),
    icon: "delete",
    enabled: () => guidesOfLevel().length > 0,
    run: () => void run("guide_clear", levelParam()),
  },
  // Plan: walls
  {
    id: "wall.join",
    label: t("Join walls"),
    icon: "joinwalls",
    shortcut: "J",
    shortcutElsewhere: true,
    enabled: () => selectedWalls().length >= 2,
    run: () => void run("wall_join", { ids: selectedWalls() }),
  },
  {
    id: "wall.split",
    label: t("Split wall in the middle"),
    icon: "splitwall",
    enabled: () => selectedWalls().length === 1,
    run: () => {
      const id = selectedWalls()[0];
      const w = store().opened?.home.walls.find((x) => x.attrs.id === id);
      if (!w) return;
      const a = w.attrs;
      const at = [(a.x_start + a.x_end) / 2, (a.y_start + a.y_end) / 2].map(
        (v) => Math.round(v * 10) / 10,
      );
      void run("wall_split", { id, at }).then(selectResult);
    },
  },
  {
    id: "wall.reverse",
    label: t("Reverse wall direction"),
    icon: "reverse",
    enabled: () => selectedWalls().length > 0,
    run: () => void run("wall_reverse", { ids: selectedWalls() }),
  },
  {
    id: "wall.detach",
    label: t("Detach walls"),
    icon: "splitwall",
    enabled: () => selectedWalls().length > 0,
    run: () => void run("wall_detach", { ids: selectedWalls() }),
  },
  // Plan: view
  {
    id: "plan.zoomIn",
    label: t("Zoom in"),
    icon: "zoomin",
    shortcut: "Ctrl++",
    enabled: hasHome,
    run: () => planActions()?.zoom(1.5),
  },
  {
    id: "plan.zoomOut",
    label: t("Zoom out"),
    icon: "zoomout",
    shortcut: "Ctrl+-",
    enabled: hasHome,
    run: () => planActions()?.zoom(1 / 1.5),
  },
  {
    id: "plan.fit",
    label: t("Fit plan to window"),
    icon: "zoomfit",
    shortcut: "Ctrl+0",
    enabled: hasHome,
    run: () => store().requestFit(),
  },
  {
    id: "plan.zoomSelection",
    label: t("Zoom to the selection"),
    icon: "zoomfit",
    enabled: hasSelection,
    run: () => planActions()?.zoomToSelection(),
  },
  {
    id: "plan.rulers",
    label: t("Rulers"),
    icon: "rulers",
    checked: () => usePreferences.getState().rulers,
    run: () => usePreferences.getState().update({ rulers: !usePreferences.getState().rulers }),
  },
  {
    id: "plan.grid",
    label: t("Grid"),
    icon: "grid",
    checked: () => usePreferences.getState().grid,
    run: () => usePreferences.getState().update({ grid: !usePreferences.getState().grid }),
  },
  {
    id: "plan.magnetism",
    label: t("Magnetism"),
    icon: "grid",
    shortcut: "F9",
    hint: t("Snap to walls, angles and lengths while drawing and moving; Alt inverts it"),
    checked: () => usePreferences.getState().magnetism,
    run: () =>
      usePreferences.getState().update({ magnetism: !usePreferences.getState().magnetism }),
  },
  {
    id: "plan.snapAngles",
    label: t("Snap to angles"),
    icon: "grid",
    enabled: () => usePreferences.getState().magnetism,
    checked: () => usePreferences.getState().snapAngles,
    run: () =>
      usePreferences.getState().update({ snapAngles: !usePreferences.getState().snapAngles }),
  },
  {
    id: "plan.snapObjects",
    label: t("Snap to objects"),
    icon: "grid",
    shortcut: "F3",
    enabled: () => usePreferences.getState().magnetism,
    checked: () => usePreferences.getState().snapObjects,
    run: () =>
      usePreferences.getState().update({ snapObjects: !usePreferences.getState().snapObjects }),
  },
  {
    id: "plan.snapRulers",
    label: t("Snap to guide lines"),
    icon: "grid",
    enabled: () => usePreferences.getState().magnetism,
    checked: () => usePreferences.getState().snapToRulers,
    run: () =>
      usePreferences.getState().update({ snapToRulers: !usePreferences.getState().snapToRulers }),
  },
  {
    id: "plan.snapGrid",
    label: t("Snap to the grid"),
    icon: "snapgrid",
    hint: t("Drawn points and moved elements land on the grid lines where no object catches"),
    keywords: "grid raster magnetism",
    enabled: () => usePreferences.getState().magnetism,
    checked: () => usePreferences.getState().snapGrid,
    run: () => usePreferences.getState().update({ snapGrid: !usePreferences.getState().snapGrid }),
  },
  {
    id: "plan.backgroundImport",
    label: t("Import background image…"),
    needs: "imports",
    icon: "background",
    keywords: "floor plan pdf scan",
    enabled: hasHome,
    run: () => useUi.getState().openDialog("backgroundImport"),
  },
  {
    id: "plan.backgroundModify",
    label: t("Modify background image…"),
    icon: "background",
    enabled: () => !!currentBackground(),
    run: () => useUi.getState().openDialog("backgroundModify"),
  },
  {
    id: "plan.backgroundToggle",
    label: t("Show background image"),
    icon: "background",
    enabled: () => !!currentBackground(),
    checked: () => currentBackground()?.visible !== false,
    run: () => {
      const bg = currentBackground();
      if (bg)
        void run("background_image_update", { ...levelParam(), visible: bg.visible === false });
    },
  },
  {
    id: "plan.backgroundDelete",
    label: t("Delete background image"),
    icon: "delete",
    enabled: () => !!currentBackground(),
    run: () => void run("background_image_remove", levelParam()),
  },
  // Roofs
  {
    id: "roof.add",
    label: t("Roof over the walls"),
    icon: "roof",
    hint: t(
      "Add a roof over the walls of the shown level; its shape, pitch and overhang are in its properties",
    ),
    keywords: "gable hip shed flat pitch eave ridge",
    enabled: hasHome,
    run: () => addRoof(),
  },
  {
    id: "roof.addRect",
    label: t("Roof over a rectangle…"),
    icon: "roof",
    hint: t("Click two corners along one side and a point on the opposite side"),
    keywords: "gable hip shed flat pitch eave ridge",
    enabled: hasHome,
    run: startRoofRectangle,
  },
  // Stairs and floor openings
  {
    id: "stair.add",
    label: t("Straight stairs…"),
    icon: "staircase",
    hint: t(
      "Click where the first step starts and the direction the stairs climb in; riser count and tread follow from the height of the level",
    ),
    keywords: "staircase steps flight riser tread",
    enabled: hasHome,
    run: () => void startStair("straight"),
  },
  {
    id: "stair.addL",
    label: t("L-shaped stairs…"),
    icon: "stairl",
    hint: t(
      "Click where the first step starts and the direction the stairs climb in; riser count and tread follow from the height of the level",
    ),
    keywords: "staircase steps landing quarter turn riser tread",
    enabled: hasHome,
    run: () => void startStair("l"),
  },
  {
    id: "stair.addU",
    label: t("U-shaped stairs…"),
    icon: "stairu",
    hint: t(
      "Click where the first step starts and the direction the stairs climb in; riser count and tread follow from the height of the level",
    ),
    keywords: "staircase steps landing half turn riser tread",
    enabled: hasHome,
    run: () => void startStair("u"),
  },
  {
    id: "stair.addSpiral",
    label: t("Spiral stairs…"),
    icon: "stairspiral",
    hint: t(
      "Click where the first step starts and the direction the stairs climb in; riser count and tread follow from the height of the level",
    ),
    keywords: "staircase steps helical winding column riser tread",
    enabled: hasHome,
    run: () => void startStair("spiral"),
  },
  {
    id: "opening.add",
    label: t("Floor opening…"),
    icon: "opening",
    hint: t(
      "A hole in the floor of the shown level and in the ceiling below: click two corners along one side and a point on the opposite side",
    ),
    keywords: "hole void gallery shaft ceiling slab cut-out",
    enabled: hasHome,
    run: startOpening,
  },
  {
    id: "wallOpening.add",
    label: t("Wall opening…"),
    icon: "opening",
    hint: t("A rectangular hole in a wall, e.g. a niche or a pass-through: click on a wall"),
    keywords: "niche pass-through hatch recess gap partial wall shower cut-out",
    enabled: hasHome,
    run: startWallOpening,
  },
  // Levels
  {
    id: "level.add",
    label: t("Add level"),
    icon: "leveladd",
    hint: t("Add a level above the highest one"),
    enabled: hasHome,
    run: () => addLevel(false),
  },
  {
    id: "level.addSame",
    label: t("Add level at same elevation"),
    icon: "leveladd",
    hint: t("Add a level at the elevation of the selected one, e.g. for a split level"),
    enabled: () => !!currentLevel(),
    run: () => addLevel(true),
  },
  {
    id: "level.duplicate",
    label: t("Duplicate level…"),
    icon: "duplicate",
    hint: t("Add a level with copies of the walls of this one, exactly above them"),
    enabled: () => !!currentLevel(),
    run: () => useUi.getState().openDialog("duplicateLevel"),
  },
  {
    id: "level.moveLeft",
    label: t("Move level to the left"),
    icon: "level",
    hint: t("Change the order of the levels at the same elevation"),
    enabled: () => canMoveLevel(-1),
    run: () => moveLevel(-1),
  },
  {
    id: "level.moveRight",
    label: t("Move level to the right"),
    icon: "level",
    hint: t("Change the order of the levels at the same elevation"),
    enabled: () => canMoveLevel(1),
    run: () => moveLevel(1),
  },
  {
    id: "level.rename",
    label: t("Rename level"),
    icon: "level",
    enabled: () => !!currentLevel(),
    run: () => useUi.getState().setEditingLevel(currentLevel()?.attrs.id ?? null),
  },
  {
    id: "level.viewable",
    label: t("Show level in 3D"),
    icon: "level",
    enabled: () => !!currentLevel(),
    checked: () => currentLevel()?.attrs.viewable !== false,
    run: () => {
      const l = currentLevel();
      if (l) void run("level_update", { id: l.attrs.id, viewable: l.attrs.viewable === false });
    },
  },
  {
    id: "level.delete",
    label: t("Delete level…"),
    icon: "delete",
    enabled: () => !!currentLevel(),
    run: deleteLevel,
  },
  // Levels shown in the 3D view
  ...LEVELS_3D_OPTIONS.map(
    ([mode, label]): Command => ({
      id: `view3d.levels.${mode}`,
      label,
      icon: "alllevels",
      hint: t("Levels shown in the 3D view"),
      enabled: () => (store().opened?.home.levels.length ?? 0) > 1,
      checked: () => {
        const home = store().opened?.home;
        return !!home && levels3dMode(home) === mode;
      },
      run: () => void run("view3d_update", { levels: mode }),
    }),
  ),
  // Furniture
  {
    id: "furniture.import",
    label: t("Import into the library…"),
    needs: "imports",
    icon: "import",
    hint: t("Import 3D models, textures, libraries, online items or furniture of the home"),
    keywords:
      "add model obj dae 3ds gltf fbx texture image pbr material online internet ambientcg poly haven sh3f sh3t",
    run: () => useUi.getState().openDialog("libraries", "import"),
  },
  {
    id: "furniture.libraries",
    label: t("Libraries…"),
    needs: "imports",
    icon: "library",
    hint: t("Edit furniture and texture libraries: items, categories, names"),
    keywords: "sh3f sh3t catalog edit category rename library editor",
    run: () => useUi.getState().openDialog("libraries"),
  },
  {
    id: "furniture.group",
    label: t("Group"),
    icon: "group",
    shortcut: "Ctrl+G",
    shortcutElsewhere: true,
    enabled: multipleFurniture,
    run: () => void run("furniture_group", { ids: selectedFurniture() }).then(selectResult),
  },
  {
    id: "furniture.ungroup",
    label: t("Ungroup"),
    icon: "ungroup",
    shortcut: "Ctrl+Shift+G",
    shortcutElsewhere: true,
    enabled: () => selectedGroups().length > 0,
    run: () => void run("furniture_ungroup", { ids: selectedGroups() }).then(selectResult),
  },
  alignCommand("left", t("Align left sides")),
  alignCommand("right", t("Align right sides")),
  alignCommand("front", t("Align front sides")),
  alignCommand("back", t("Align back sides")),
  alignCommand("top", t("Align tops")),
  alignCommand("bottom", t("Align bottoms (elevation)")),
  alignCommand("side_by_side", t("Place side by side"), "distribute"),
  {
    id: "furniture.distributeH",
    label: t("Distribute horizontally"),
    icon: "distribute",
    enabled: () => selectedFurniture().length > 2,
    run: () => void run("furniture_distribute", { ids: selectedFurniture(), axis: "horizontal" }),
  },
  {
    id: "furniture.distributeV",
    label: t("Distribute vertically"),
    icon: "distribute",
    enabled: () => selectedFurniture().length > 2,
    run: () => void run("furniture_distribute", { ids: selectedFurniture(), axis: "vertical" }),
  },
  {
    id: "edit.flipH",
    label: t("Flip horizontally"),
    icon: "flip",
    enabled: hasSelection,
    run: () => void run("edit_flip", { ids: selected(), axis: "horizontal" }),
  },
  {
    id: "edit.flipV",
    label: t("Flip vertically"),
    icon: "flipv",
    enabled: hasSelection,
    run: () => void run("edit_flip", { ids: selected(), axis: "vertical" }),
  },
  {
    id: "furniture.rotate",
    label: t("Rotate by 15°"),
    icon: "rotate",
    shortcut: "R",
    shortcutElsewhere: true,
    enabled: hasSelection,
    run: () => rotateSelection(15),
  },
  {
    id: "edit.rotateBy",
    label: t("Rotate…"),
    icon: "rotate",
    enabled: hasSelection,
    run: () => useUi.getState().openDialog("rotate"),
  },
  {
    id: "edit.moveBy",
    label: t("Move…"),
    icon: "pan",
    enabled: hasSelection,
    run: () => useUi.getState().openDialog("move"),
  },
  // 3D view
  {
    id: "view3d.aerial",
    label: t("Aerial view"),
    icon: "aerial",
    shortcut: "F7",
    enabled: hasHome,
    checked: () => store().viewMode === "aerial",
    run: () => store().setViewMode("aerial"),
  },
  {
    id: "view3d.visit",
    label: t("Virtual visit"),
    icon: "visit",
    shortcut: "F8",
    enabled: hasHome,
    checked: () => store().viewMode === "observer",
    run: () => store().setViewMode("observer"),
  },
  ...STANDARD_VIEWS.map(
    (view): Command => ({
      id: `view3d.view.${view}`,
      label: standardViewLabel(view),
      icon: "aerial",
      hint: t("Shows the whole home from this side in the 3D view"),
      keywords: "standard view elevation isometric plan",
      enabled: inAerialView,
      run: () => view3dAction(`view:${view}`),
    }),
  ),
  {
    id: "view3d.parallel",
    label: t("Parallel projection"),
    icon: "aerial",
    hint: t("Draws the aerial view without perspective, as elevations and isometric views need it"),
    keywords: "orthographic perspective isometric",
    enabled: inAerialView,
    checked: () => useUi.getState().parallel,
    run: () => view3dAction("parallel"),
  },
  {
    id: "view3d.fit",
    label: t("Fit the home in the 3D view"),
    icon: "zoomfit",
    enabled: inAerialView,
    run: () => view3dAction("fit"),
  },
  {
    id: "view3d.zoomSelection",
    label: t("Zoom the 3D view to the selection"),
    icon: "zoomfit",
    enabled: () => inAerialView() && hasSelection(),
    run: () => view3dAction("zoomSelection"),
  },
  {
    id: "view3d.shadows",
    label: t("Shadows"),
    icon: "shadows",
    enabled: hasHome,
    checked: () => useUi.getState().shadows,
    run: () => {
      if (useUi.getState().detached) void sendView3DAction("shadows");
      else useUi.getState().setShadows(!useUi.getState().shadows);
    },
  },
  {
    id: "view3d.roofs",
    label: t("Roofs"),
    icon: "roof",
    hint: t("Show the roofs in the 3D view, or leave them out to look into the rooms"),
    enabled: () => {
      let any = false;
      const home = store().opened?.home;
      if (home) {
        forEachPiece(home.furniture, (p) => {
          if (isRoof(p)) any = true;
        });
      }
      return any;
    },
    checked: () => useUi.getState().roofs,
    run: () => {
      if (useUi.getState().detached) void sendView3DAction("roofs");
      else useUi.getState().setRoofs(!useUi.getState().roofs);
    },
  },
  {
    id: "view3d.settings",
    label: t("3D settings, location and sun…"),
    icon: "settings",
    hint: t("Ground, sky, light, walls transparency, section, location, compass, date and time"),
    keywords: "compass time date city location sun section cut study",
    enabled: hasHome,
    run: () => open3DDialog("settings3d"),
  },
  {
    id: "view3d.photo",
    label: t("Create photo…"),
    needs: "files",
    icon: "photo",
    keywords: "render image picture",
    enabled: hasHome,
    run: () => open3DDialog("photo"),
  },
  {
    id: "view3d.video",
    label: t("Create video…"),
    needs: "files",
    icon: "video",
    keywords: "movie animation",
    enabled: hasHome,
    run: () => open3DDialog("video"),
  },
  {
    id: "view3d.detach",
    label: t("Open 3D view in own window"),
    needs: "view3dWindow",
    icon: "detach",
    enabled: hasHome,
    checked: () => useUi.getState().detached,
    run: () => {
      if (useUi.getState().detached) void closeView3DWindow();
      else detach3D();
    },
  },
  // Window
  {
    id: "window.theme",
    label: t("Dark mode"),
    icon: "moon",
    hint: t("Switch between light and dark mode (the default follows Windows)"),
    keywords: "theme light dark colors",
    checked: isDark,
    run: () => useUi.getState().setTheme(isDark() ? "light" : "dark"),
  },
  {
    id: "window.themeSystem",
    label: t("Follow Windows theme"),
    icon: "sun",
    keywords: "theme light dark colors system",
    checked: () => useUi.getState().theme === "system",
    run: () => useUi.getState().setTheme("system"),
  },
  {
    id: "window.search",
    label: t("Search commands…"),
    icon: "search",
    shortcut: "Ctrl+K",
    run: () => useUi.getState().setPaletteOpen(true),
  },
  // View: panels, panes and the size of the user interface
  {
    id: "view.catalog",
    label: t("Catalog and furniture list"),
    icon: "collapsedown",
    shortcut: "F6",
    hint: t("Show or hide the catalog on the left"),
    keywords: "panel sidebar hide show",
    checked: () => !useLayoutStore.getState().leftHidden,
    run: () =>
      useLayoutStore.getState().update({ leftHidden: !useLayoutStore.getState().leftHidden }),
  },
  {
    id: "view.properties",
    label: t("Properties"),
    icon: "collapsedown",
    shortcut: "F4",
    hint: t("Show or hide the properties on the right"),
    keywords: "panel sidebar inspector hide show",
    checked: () => !useLayoutStore.getState().rightHidden,
    run: () =>
      useLayoutStore.getState().update({ rightHidden: !useLayoutStore.getState().rightHidden }),
  },
  {
    id: "view.onlyPlan",
    label: t("Plan only"),
    icon: "maximize",
    enabled: () => !useUi.getState().detached,
    checked: () => useLayoutStore.getState().maximized === "plan",
    run: () => useLayoutStore.getState().update({ maximized: "plan" }),
  },
  {
    id: "view.only3d",
    label: t("3D view only"),
    icon: "maximize",
    enabled: () => !useUi.getState().detached,
    checked: () => useLayoutStore.getState().maximized === "3d",
    run: () => useLayoutStore.getState().update({ maximized: "3d" }),
  },
  {
    id: "view.both",
    label: t("Plan and 3D view"),
    icon: "restore",
    enabled: () => !useUi.getState().detached,
    checked: () => useLayoutStore.getState().maximized === null,
    run: () => useLayoutStore.getState().update({ maximized: null }),
  },
  ...UI_SCALES.map(
    (percent): Command => ({
      id: `view.scale.${percent}`,
      label: `${percent} %`,
      needs: "zoom",
      keywords: "zoom size font larger smaller scale",
      checked: () => usePreferences.getState().uiScale === percent,
      run: () => usePreferences.getState().update({ uiScale: percent }),
    }),
  ),
  // Help
  {
    id: "help.guide",
    label: t("User guide"),
    icon: "info",
    shortcut: "F1",
    keywords: "help manual documentation guide",
    run: () => useUi.getState().openDialog("help"),
  },
  {
    id: "help.shortcuts",
    label: t("Keyboard shortcuts"),
    icon: "keyboard",
    run: () => useUi.getState().openDialog("shortcuts"),
  },
  { id: "help.about", label: t("About My Sweet Home"), icon: "info", run: about },
];

function currentBackground() {
  const opened = store().opened;
  if (!opened) return null;
  const level = currentLevel();
  return level ? (level.background_image ?? null) : (opened.home.background_image ?? null);
}

/** Ruler guides of the shown level (not those of other levels shown on all levels). */
function guidesOfLevel() {
  const opened = store().opened;
  if (!opened) return [];
  const level = currentLevel()?.attrs.id ?? null;
  return levelGuides(opened.home, level).filter((g) => !level || g.level === level);
}

function levelParam(): Record<string, unknown> {
  const level = currentLevel();
  return level ? { level: level.attrs.id } : {};
}

const ALL = new Map(LIST.map((c) => [c.id, c]));

/** Whether the program can run the command here at all (`isEnabled`: right now). */
export function isAvailable({ needs }: { needs?: Need }): boolean {
  return !needs || platform.can[needs];
}

/** The commands that are available here. */
export const COMMANDS: ReadonlyMap<string, Command> = new Map(
  [...ALL].filter(([, c]) => isAvailable(c)),
);

/** The command with this ID (throws for unknown IDs, which are programming errors). */
export function command(id: string): Command {
  const c = ALL.get(id);
  if (!c) throw new Error(`unknown command '${id}'`);
  return c;
}

export function isEnabled(c: Command): boolean {
  return isAvailable(c) && (c.enabled ? c.enabled() : true);
}

/** Runs a command if it is enabled; errors end up in the error bar. */
export function runCommand(c: Command): void {
  if (!isEnabled(c)) return;
  Promise.resolve()
    .then(() => c.run())
    .catch((e) => useStore.setState({ error: errorText(e) }));
}

// ---------------------------------------------------------------- menus

const cmd = (id: string): MenuEntry => ({ kind: "command", command: command(id) });
const sep: MenuEntry = { kind: "separator" };

function viewpointEntries(): MenuEntry[] {
  const cameras = store().opened?.home.cameras.filter((c) => c.attrs.role === "storedCamera");
  if (!cameras?.length) return [{ kind: "heading", label: t("No stored points of view") }];
  return cameras.map((c) => {
    const name = c.attrs.name ?? "";
    return {
      kind: "command",
      command: {
        id: `viewpoint.${name}`,
        label: name,
        icon: "viewpoint",
        run: () => void run("viewpoint_go", { name }),
      },
    };
  });
}

function levelEntries(): MenuEntry[] {
  return sortedLevels().map((l) => ({
    kind: "command",
    command: {
      id: `level.select.${l.attrs.id}`,
      label: l.attrs.name,
      icon: "level",
      checked: () => store().selectedLevel === l.attrs.id,
      run: () => store().selectLevel(l.attrs.id),
    },
  }));
}

const ALL_MENUS: Menu[] = [
  {
    label: t("File"),
    entries: () => [
      cmd("file.new"),
      cmd("file.open"),
      {
        kind: "submenu",
        label: t("Open recent"),
        icon: "open",
        needs: "files",
        entries: recentEntries,
      },
      sep,
      cmd("file.save"),
      cmd("file.saveAs"),
      cmd("file.download"),
      cmd("file.discard"),
      sep,
      {
        kind: "submenu",
        label: t("Import"),
        icon: "import",
        entries: () => [cmd("furniture.import"), cmd("plan.backgroundImport")],
      },
      cmd("file.print"),
      sep,
      cmd("file.preferences"),
      sep,
      cmd("file.close"),
      cmd("file.exit"),
    ],
  },
  {
    label: t("Edit"),
    entries: () => [
      cmd("edit.undo"),
      cmd("edit.redo"),
      sep,
      cmd("edit.cut"),
      cmd("edit.copy"),
      cmd("edit.paste"),
      cmd("edit.pasteStyle"),
      cmd("edit.duplicate"),
      cmd("edit.delete"),
      sep,
      cmd("edit.moveBy"),
      cmd("edit.rotateBy"),
      cmd("furniture.rotate"),
      {
        kind: "submenu",
        label: t("Flip"),
        icon: "flip",
        entries: () => [cmd("edit.flipH"), cmd("edit.flipV")],
      },
      sep,
      cmd("edit.selectAll"),
      cmd("edit.selectSimilar"),
      cmd("edit.lockBasePlan"),
    ],
  },
  {
    label: t("View"),
    entries: () => [
      cmd("plan.zoomIn"),
      cmd("plan.zoomOut"),
      cmd("plan.fit"),
      cmd("plan.zoomSelection"),
      sep,
      cmd("plan.rulers"),
      cmd("plan.grid"),
      {
        kind: "submenu",
        label: t("Magnetism"),
        icon: "magnet",
        entries: () => [
          cmd("plan.magnetism"),
          sep,
          cmd("plan.snapAngles"),
          cmd("plan.snapObjects"),
          cmd("plan.snapRulers"),
          cmd("plan.snapGrid"),
        ],
      },
      sep,
      cmd("view.catalog"),
      cmd("view.properties"),
      sep,
      cmd("view.both"),
      cmd("view.onlyPlan"),
      cmd("view.only3d"),
      cmd("view3d.detach"),
      sep,
      cmd("window.theme"),
      cmd("window.themeSystem"),
      {
        kind: "submenu",
        label: t("Size of the user interface"),
        icon: "zoomin",
        entries: () => UI_SCALES.map((percent) => cmd(`view.scale.${percent}`)),
      },
      sep,
      cmd("window.search"),
    ],
  },
  {
    label: t("Plan"),
    entries: () => [
      cmd("tool.select"),
      cmd("tool.pan"),
      { kind: "heading", label: t("Draw") },
      cmd("tool.wall"),
      cmd("tool.arcwall"),
      cmd("tool.room"),
      cmd("tool.roomauto"),
      cmd("tool.polyline"),
      cmd("roof.add"),
      cmd("roof.addRect"),
      cmd("stair.add"),
      cmd("stair.addL"),
      cmd("stair.addU"),
      cmd("stair.addSpiral"),
      cmd("opening.add"),
      cmd("wallOpening.add"),
      { kind: "heading", label: t("Annotate") },
      cmd("tool.dimension"),
      cmd("tool.dimchain"),
      cmd("tool.heightdim"),
      cmd("tool.elevmark"),
      cmd("tool.label"),
      { kind: "heading", label: t("Measure") },
      cmd("tool.measure"),
      cmd("tool.ruler"),
      cmd("plan.clearGuides"),
      sep,
      {
        kind: "submenu",
        label: t("Walls"),
        icon: "wall",
        entries: () => [
          cmd("wall.join"),
          cmd("wall.split"),
          cmd("wall.reverse"),
          cmd("wall.detach"),
        ],
      },
      {
        kind: "submenu",
        label: t("Background image"),
        icon: "background",
        entries: () => [
          cmd("plan.backgroundImport"),
          cmd("plan.backgroundModify"),
          cmd("plan.backgroundToggle"),
          cmd("plan.backgroundDelete"),
        ],
      },
    ],
  },
  {
    label: t("Levels"),
    entries: () => [
      ...levelEntries(),
      ...(sortedLevels().length > 0 ? [sep] : []),
      cmd("level.add"),
      cmd("level.addSame"),
      cmd("level.duplicate"),
      sep,
      cmd("level.rename"),
      cmd("level.moveLeft"),
      cmd("level.moveRight"),
      cmd("level.viewable"),
      sep,
      cmd("level.delete"),
    ],
  },
  {
    label: t("Furniture"),
    entries: () => [
      cmd("furniture.import"),
      cmd("furniture.libraries"),
      sep,
      cmd("furniture.group"),
      cmd("furniture.ungroup"),
      sep,
      {
        kind: "submenu",
        label: t("Align"),
        icon: "align",
        entries: () => [
          cmd("furniture.align.left"),
          cmd("furniture.align.right"),
          cmd("furniture.align.front"),
          cmd("furniture.align.back"),
          cmd("furniture.align.top"),
          cmd("furniture.align.bottom"),
          cmd("furniture.align.side_by_side"),
        ],
      },
      cmd("furniture.distributeH"),
      cmd("furniture.distributeV"),
    ],
  },
  {
    label: t("3D view"),
    entries: () => [
      cmd("view3d.aerial"),
      cmd("view3d.visit"),
      sep,
      {
        kind: "submenu",
        label: t("Standard views"),
        icon: "aerial",
        entries: () => STANDARD_VIEWS.map((view) => cmd(`view3d.view.${view}`)),
      },
      cmd("view3d.parallel"),
      cmd("view3d.fit"),
      cmd("view3d.zoomSelection"),
      sep,
      {
        kind: "submenu",
        label: t("Points of view"),
        icon: "viewpoint",
        entries: viewpointEntries,
      },
      sep,
      cmd("view3d.shadows"),
      cmd("view3d.roofs"),
      {
        kind: "submenu",
        label: t("Levels shown"),
        icon: "alllevels",
        entries: () => LEVELS_3D_OPTIONS.map(([mode]) => cmd(`view3d.levels.${mode}`)),
      },
      cmd("view3d.settings"),
      sep,
      cmd("view3d.photo"),
      cmd("view3d.video"),
    ],
  },
  {
    label: t("Help"),
    entries: () => [cmd("help.guide"), cmd("help.shortcuts"), sep, cmd("help.about")],
  },
];

/** The entries available here, without submenus and separators that are left over. */
function offered(entries: MenuEntry[]): MenuEntry[] {
  const kept = entries.flatMap((e): MenuEntry[] => {
    if (e.kind === "command") return isAvailable(e.command) ? [e] : [];
    if (e.kind !== "submenu") return [e];
    if (!isAvailable(e)) return [];
    const inside = () => offered(e.entries());
    return inside().length > 0 ? [{ ...e, entries: inside }] : [];
  });
  const isLine = (e: MenuEntry | undefined) => e?.kind === "separator";
  return kept.filter(
    (e, i) =>
      !isLine(e) ||
      (i < kept.length - 1 && !isLine(kept[i + 1]) && !kept.slice(0, i).every(isLine)),
  );
}

export const MENUS: Menu[] = ALL_MENUS.map(({ label, entries }) => ({
  label,
  entries: () => offered(entries()),
}));

/** Letters that commands use with Alt; the menu bar leaves them to these. */
export const ALT_LETTERS = [...COMMANDS.values()].flatMap(
  (c) => c.shortcut?.match(/^Alt\+([A-Z])$/)?.[1].toLowerCase() ?? [],
);

// ---------------------------------------------------------------- keyboard

/** Normalized shortcut of a key event, e.g. "Ctrl+Shift+S", in the notation of `shortcut`. */
export function eventShortcut(e: KeyboardEvent): string {
  let key = e.key;
  if (key === " ") key = "Space";
  else if (key === "Delete") key = "Del";
  else if (key === "+" || key === "=") key = "+";
  else if (key.length === 1) key = key.toUpperCase();
  const mods = [
    e.ctrlKey || e.metaKey ? "Ctrl" : "",
    e.altKey ? "Alt" : "",
    e.shiftKey ? "Shift" : "",
  ];
  // Ctrl++ is typed with Shift on many layouts
  if (key === "+") mods[2] = "";
  return [...mods.filter(Boolean), key].join("+");
}

/** Digit typed last, for choosing an entry of a tool group with a second digit. */
let toolKeys: ToolKeyState = null;

/** Further shortcuts of commands: typed shortcut → shortcut shown in the menus. */
const SHORTCUT_ALIASES: Record<string, string> = { "Ctrl+Shift+Z": "Ctrl+Y" };

/** Keys a browser would use for the page itself: save, open or print it. */
const KEYS_OF_THE_PAGE = ["Ctrl+S", "Ctrl+O", "Ctrl+P"];

/**
 * Handles the global shortcuts of the commands. Shortcuts the plan view handles itself (with
 * the selection in mind) are left to it.
 */
export function handleGlobalShortcut(e: KeyboardEvent): void {
  const typed = eventShortcut(e);
  if (onServer && KEYS_OF_THE_PAGE.includes(typed)) e.preventDefault();
  // A dialog takes all keys: no command may change the home behind it
  if (modalOpen()) return;
  const focus = keyTarget(e.target as HTMLElement);
  const shortcut = SHORTCUT_ALIASES[typed] ?? typed;
  // While typing only function keys and the command search apply
  if (focus === "text" && !/^F\d+$/.test(shortcut) && shortcut !== "Ctrl+K") return;
  // Digits choose plan tools, except while a drawing takes a typed length or a drop-down
  // or slider has the focus (Ctrl shortcuts still work there)
  const digit = /^\d$/.test(shortcut);
  if (digit) {
    if (focus !== "other") return;
    if (planActions()?.isDrawing() ?? true) return;
    const chosen = toolForDigit(toolKeys, shortcut, performance.now());
    toolKeys = chosen.state;
    const c = chosen.command ? COMMANDS.get(chosen.command) : undefined;
    if (c) {
      e.preventDefault();
      runCommand(c);
    }
    return;
  }
  // Plain letters choose plan tools too (W wall, M measure, ...), under the same conditions.
  // The 3D view keeps its own keys (W A S D walk in the virtual visit).
  if (/^[A-Z]$/.test(shortcut) && focus === "other") {
    const in3D = (e.target as HTMLElement).closest?.(".view3d-canvas");
    const id = in3D || (planActions()?.isDrawing() ?? true) ? null : toolForLetter(shortcut);
    const c = id ? COMMANDS.get(id) : undefined;
    if (c) {
      e.preventDefault();
      runCommand(c);
      return;
    }
  }
  // Other plain letters and Del belong to the plan view (rotate, join, delete, ...)
  if (!digit && !/^(Ctrl\+|Alt\+|F\d+$)/.test(shortcut)) return;
  for (const c of COMMANDS.values()) {
    if (c.shortcut === shortcut && !c.shortcutElsewhere) {
      e.preventDefault();
      runCommand(c);
      return;
    }
  }
}
