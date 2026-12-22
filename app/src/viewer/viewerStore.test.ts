import { afterEach, beforeEach, describe, expect, test, vi } from "vitest";
import type { OpenedHome } from "../model";
import { applyHome, useStore } from "../store";
import { makeHome, makeLevel } from "../testFixtures";
import { comeBack, keepMode, keepPlace, useViewer } from "./viewerStore";

let stop = () => {};
beforeEach(() => {
  useStore.setState(useStore.getInitialState(), true);
  useViewer.setState(useViewer.getInitialState(), true);
  stop = keepMode();
});
afterEach(() => stop());

test("a home saved during a virtual visit does not start one on the phone", () => {
  const home = makeHome();
  home.attrs.camera = "observerCamera";
  applyHome({
    id: 1,
    path: null,
    home,
    wallShapes: [],
    modified: false,
    canUndo: false,
    canRedo: false,
    cameraMoves: 0,
  });
  // At once: a view drawn in between would show the level of the stored visitor
  expect(useStore.getState().viewMode).toBe("aerial");
});

test("the 3D view follows the choice, and behind the plan the visit is over", () => {
  useViewer.setState({ mode: "observer" });
  expect(useStore.getState().viewMode).toBe("observer");
  useViewer.setState({ mode: "plan" });
  expect(useStore.getState().viewMode).toBe("aerial");
});

const opened = (levels: string[]): OpenedHome => {
  const home = makeHome({ levels: levels.map((l, i) => makeLevel(l, i * 250)) });
  home.attrs.selected_level = levels[0] ?? null;
  return {
    id: 1,
    path: null,
    home,
    wallShapes: [],
    modified: false,
    canUndo: false,
    canRedo: false,
    cameraMoves: 0,
  };
};
const person = { x: 1, y: 2, z: 420, yaw: 1, pitch: 0, fov: 1 };

describe("a page that is loaded again", () => {
  const session = new Map<string, string>();
  const reload = () => {
    stop();
    useStore.setState(useStore.getInitialState(), true);
    useViewer.setState(useViewer.getInitialState(), true);
    comeBack("Haus");
    stop = keepMode();
  };
  beforeEach(() => {
    session.clear();
    vi.stubGlobal("sessionStorage", {
      getItem: (key: string) => session.get(key) ?? null,
      setItem: (key: string, value: string) => session.set(key, value),
    });
  });
  afterEach(() => vi.unstubAllGlobals());

  test("shows what was shown before", () => {
    applyHome(opened(["a", "b"]));
    useViewer.setState({ mode: "observer", person });
    useStore.getState().selectLevel("b");
    keepPlace("Haus");
    reload();
    applyHome(opened(["a", "b"]));
    expect(useViewer.getState()).toMatchObject({ mode: "observer", person });
    expect(useStore.getState()).toMatchObject({ viewMode: "observer", selectedLevel: "b" });
    // Only at the start
    useStore.getState().selectLevel("a");
    applyHome(opened(["a", "b"]));
    expect(useStore.getState().selectedLevel).toBe("a");
  });

  test("starts anew if the level is gone, for another home, and with anything unreadable", () => {
    applyHome(opened(["a", "b"]));
    useStore.getState().selectLevel("b");
    useViewer.setState({ mode: "plan" });
    keepPlace("Haus");
    reload();
    applyHome(opened(["a"]));
    expect(useStore.getState().selectedLevel).toBe("a");
    for (const text of ["{", "null", '{"mode":"x","person":{"x":"1"}}']) {
      for (const key of session.keys()) session.set(key, text);
      reload();
      expect(useViewer.getState()).toMatchObject({ mode: "aerial", person: null });
    }
    session.clear();
    keepPlace("Another");
    reload();
    expect(useViewer.getState().mode).toBe("aerial");
  });
});
