import { expect, test } from "vitest";
import type { Camera, OpenedHome } from "./model";
import { makeHome, makeLevel } from "./testFixtures";
import { followView, isOwn, levelAfterChange, modeAfterChange, viewOf } from "./viewFollow";

const camera = (role: string, x: number): Camera => ({
  observer: role === "observerCamera",
  attrs: { role, name: null, x, y: 0, z: 170, yaw: 0, pitch: 0, field_of_view: 1 },
});

type Changes = { x?: number; top?: number; moves?: number; id?: number; level?: string };

/** A home with a visitor at `x`; its state is as after `applyHome`. */
function home({ x = 0, top = 0, moves = 0, id = 1, level = "a" }: Changes = {}): OpenedHome {
  const home = makeHome({
    cameras: [camera("topCamera", top), camera("observerCamera", x)],
    levels: [makeLevel("a", 0), makeLevel("b", 250)],
  });
  home.attrs.selected_level = level;
  home.attrs.camera = x === 0 ? "topCamera" : "observerCamera";
  return {
    id,
    view: id,
    path: null,
    home,
    wallShapes: [],
    modified: false,
    canUndo: false,
    canRedo: false,
    cameraMoves: moves,
  };
}

const opened = (changes: Changes = {}) => {
  const first = home(changes);
  return { ...first, follow: followView(null, first, false) };
};
const after = (prev: OpenedHome, next: OpenedHome, own: boolean) => ({
  ...next,
  follow: followView(prev, next, own),
});

test("an own camera command moves the view", () => {
  const before = opened();
  const next = after(before, home({ x: 5, moves: 1 }), true);
  expect(next.follow.observerCamera).not.toBe(before.follow.observerCamera);
  expect(next.follow.topCamera).toBe(before.follow.topCamera);
  expect(next.follow.moves).not.toBe(before.follow.moves);
});

test("saving in another browser does not move the view", () => {
  const before = opened();
  expect(after(before, home({ x: 5, top: 3, moves: 2 }), false).follow).toEqual(before.follow);
});

test("a later own edit does not catch up with a foreign camera", () => {
  const before = opened();
  const foreign = after(before, home({ x: 5, moves: 1 }), false);
  expect(after(foreign, home({ x: 5, moves: 1 }), true).follow).toEqual(before.follow);
});

test("the same point of view again moves the view", () => {
  const before = opened({ x: 5, moves: 1 });
  const next = after(before, home({ x: 5, moves: 2 }), true);
  expect(next.follow.moves).not.toBe(before.follow.moves);
});

test("another home brings its own cameras", () => {
  const next = home({ x: 9, moves: 4, id: 2 });
  expect(followView(opened(), next, false)).toEqual(followView(null, next, false));
});

test("a foreign level change keeps the level", () => {
  const [before, next] = [home(), home({ level: "b" })];
  expect(levelAfterChange(next, before, "a", false)).toBe("a");
  expect(levelAfterChange(next, before, "a", true)).toBe("b");
});

test("a deleted level is left", () => {
  const next = home();
  expect(levelAfterChange(next, home(), "gone", false)).toBe("a");
});

test("the kind of view follows own commands only", () => {
  const [before, next] = [home(), home({ x: 5 })];
  expect(modeAfterChange(next, before, "aerial", true)).toBe("observer");
  expect(modeAfterChange(next, before, "aerial", false)).toBe("aerial");
  expect(modeAfterChange(next, null, "aerial", false)).toBe("observer");
});

test("on the desktop every update is own", () => {
  expect(isOwn(undefined, null, "editor")).toBe(true);
  expect(isOwn("a", ["a"], "editor")).toBe(true);
  expect(isOwn("b", ["a"], "editor")).toBe(false);
  // Made in the 3D window of this editor
  expect(isOwn("b", ["a", "b"], "editor")).toBe(true);
  // Made by the server itself, e.g. when the file was replaced
  expect(isOwn(undefined, ["a"], "editor")).toBe(false);
});

test("editors follow Claude, viewers do not", () => {
  expect(isOwn("mcp", ["a"], "editor")).toBe(true);
  expect(isOwn("mcp", ["a"], "viewer")).toBe(false);
  expect(isOwn("a", ["a"], "viewer")).toBe(true);
});

test("another home gets a new view", () => {
  const first = home();
  expect(viewOf(null, first, false)).toBe(1);
  expect(viewOf({ ...first, view: 7 }, home({ x: 5 }), false)).toBe(7);
  expect(viewOf({ ...first, view: 7 }, home({ id: 2 }), false)).toBe(8);
  expect(viewOf({ ...first, view: 7 }, home({ id: 2 }), true)).toBe(7);
});
