import { afterEach, beforeEach, expect, test } from "vitest";
import { applyHome, useStore } from "../store";
import { makeHome } from "../testFixtures";
import { keepMode, useViewer } from "./viewerStore";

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
