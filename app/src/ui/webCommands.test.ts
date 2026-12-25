// @vitest-environment jsdom
import { beforeEach, describe, expect, test, vi } from "vitest";
import type { Command, MenuEntry } from "./commands";

/** The commands as the desktop app or the browser loads them. */
async function load(kind: "desktop" | "web") {
  vi.resetModules();
  if (kind === "desktop") Object.assign(window, { __TAURI_INTERNALS__: {} });
  else Reflect.deleteProperty(window, "__TAURI_INTERNALS__");
  const commands = await import("./commands");
  const { platform } = await import("../platform");
  expect(platform.kind).toBe(kind);
  return { ...commands, platform };
}

/** One line per menu: commands by ID, submenus in brackets, "|" for lines between groups. */
function outline(entries: MenuEntry[]): string {
  return entries
    .map((e) => {
      if (e.kind === "command") return e.command.id;
      if (e.kind === "submenu") return `[${e.label}: ${outline(e.entries())}]`;
      return e.kind === "heading" ? `(${e.label})` : "|";
    })
    .join(" ");
}

function commandsOf(entries: MenuEntry[]): Command[] {
  return entries.flatMap((e) =>
    e.kind === "command" ? [e.command] : e.kind === "submenu" ? commandsOf(e.entries()) : [],
  );
}

beforeEach(() => localStorage.clear());

describe("menus of the desktop app", () => {
  test("stay as they are", async () => {
    const { MENUS } = await load("desktop");
    const lines = MENUS.map((m) => `${m.label}: ${outline(m.entries())}`);
    expect(lines).toMatchInlineSnapshot(`
      [
        "File: file.new file.open [Open recent: (No recent homes)] | file.save file.saveAs | [Import: furniture.import plan.backgroundImport] file.print | file.preferences | file.close file.exit",
        "Edit: edit.undo edit.redo | edit.cut edit.copy edit.paste edit.pasteStyle edit.duplicate edit.delete | edit.moveBy edit.rotateBy furniture.rotate [Flip: edit.flipH edit.flipV] | edit.selectAll edit.selectSimilar edit.lockBasePlan",
        "View: plan.zoomIn plan.zoomOut plan.fit plan.zoomSelection | plan.rulers plan.grid [Magnetism: plan.magnetism | plan.snapAngles plan.snapObjects plan.snapRulers plan.snapGrid] | view.catalog view.properties | view.both view.onlyPlan view.only3d view3d.detach | window.theme window.themeSystem [Size of the user interface: view.scale.90 view.scale.100 view.scale.110 view.scale.125 view.scale.150] | window.search",
        "Plan: tool.select tool.pan (Draw) tool.wall tool.arcwall tool.room tool.roomauto tool.polyline roof.add roof.addRect stair.add stair.addL stair.addU stair.addSpiral opening.add wallOpening.add (Annotate) tool.dimension tool.dimchain tool.heightdim tool.elevmark tool.label (Measure) tool.measure tool.ruler plan.clearGuides | [Walls: wall.join wall.split wall.reverse wall.detach] [Background image: plan.backgroundImport plan.backgroundModify plan.backgroundToggle plan.backgroundDelete]",
        "Levels: level.add level.addSame level.duplicate | level.rename level.moveLeft level.moveRight level.viewable | level.delete",
        "Furniture: furniture.import furniture.libraries | furniture.group furniture.ungroup | [Align: furniture.align.left furniture.align.right furniture.align.front furniture.align.back furniture.align.top furniture.align.bottom furniture.align.side_by_side] furniture.distributeH furniture.distributeV",
        "3D view: view3d.aerial view3d.visit | [Standard views: view3d.view.top view3d.view.north view3d.view.east view3d.view.south view3d.view.west view3d.view.isoNE view3d.view.isoSE view3d.view.isoSW view3d.view.isoNW] view3d.parallel view3d.fit view3d.zoomSelection | [Points of view: (No stored points of view)] | view3d.shadows view3d.roofs [Levels shown: view3d.levels.selected view3d.levels.up_to_selected view3d.levels.all] view3d.settings | view3d.photo view3d.video",
        "Help: help.guide help.shortcuts | help.about",
      ]
    `);
  });
});

describe("menus of the browser", () => {
  test("offer no command the browser cannot run", async () => {
    const { MENUS, platform } = await load("web");
    const offered = MENUS.flatMap((m) => commandsOf(m.entries()));
    for (const c of offered) if (c.needs) expect(platform.can[c.needs], c.id).toBe(true);
    const ids = offered.map((c) => c.id);
    for (const missing of ["file.print", "file.close", "file.exit", "file.recent.clear"]) {
      expect(ids).not.toContain(missing);
    }
    for (const missing of ["view3d.photo", "view3d.video", "view.scale.100"]) {
      expect(ids).not.toContain(missing);
    }
    for (const has of ["furniture.import", "furniture.libraries", "view3d.detach"]) {
      expect(ids).toContain(has);
    }
    for (const own of ["file.save", "file.saveAs", "file.download", "file.discard"]) {
      expect(ids).toContain(own);
    }
  });

  test("have no empty submenus and no lines without entries between them", async () => {
    const { MENUS } = await load("web");
    const lines = MENUS.map((m) => outline(m.entries()));
    for (const line of lines) expect(line).not.toMatch(/^\||\|$|\| \||: \]|\[[^:]*: \|/);
    expect(lines[0]).toBe(
      "file.new file.open | file.save file.saveAs file.download file.discard | [Import: furniture.import plan.backgroundImport] | file.preferences",
    );
  });

  test("a command that is not offered does not run either", async () => {
    const { COMMANDS, handleGlobalShortcut } = await load("web");
    const { useUi } = await import("./uiStore");
    expect(COMMANDS.has("file.print")).toBe(false);
    const press = new KeyboardEvent("keydown", { key: "p", ctrlKey: true, cancelable: true });
    Object.defineProperty(press, "target", { value: document.body });
    handleGlobalShortcut(press);
    expect(useUi.getState().dialog).toBeNull();
  });
});

describe("the 3D window", () => {
  test("that the browser blocks leaves the 3D view in its place", async () => {
    const { detach3D } = await load("web");
    const { useUi } = await import("./uiStore");
    const { useStore } = await import("../store");
    vi.spyOn(window, "open").mockReturnValue(null);
    detach3D();
    await vi.waitFor(() => expect(useStore.getState().error).toMatch(/blocked/), 4000);
    expect(useUi.getState().detached).toBe(false);
  });
});

describe("shortcuts", () => {
  test("of the browser stay with the browser", async () => {
    const { COMMANDS } = await load("web");
    const taken = ["Ctrl+N", "Ctrl+W", "Ctrl+T", "Ctrl+Shift+N", "Ctrl+Shift+T", "Ctrl+Shift+W"];
    for (const c of COMMANDS.values()) expect(taken, c.id).not.toContain(c.shortcut);
    expect(COMMANDS.get("file.new")?.shortcut).toBe("Alt+N");
  });

  test.each(["desktop", "web"] as const)("belong to one command each (%s)", async (kind) => {
    const { COMMANDS } = await load(kind);
    const used = [...COMMANDS.values()].flatMap((c) => c.shortcut ?? []);
    expect(new Set(used).size).toBe(used.length);
  });

  test("with Alt run their command", async () => {
    const { handleGlobalShortcut } = await load("web");
    const open = vi.spyOn(window, "open").mockReturnValue(null);
    const press = new KeyboardEvent("keydown", { key: "n", altKey: true, cancelable: true });
    Object.defineProperty(press, "target", { value: document.body });
    handleGlobalShortcut(press);
    await Promise.resolve();
    expect(press.defaultPrevented).toBe(true);
    expect(open).toHaveBeenCalledWith("/", "_blank");
  });
});
