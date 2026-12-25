import { afterEach, beforeEach, expect, test, vi } from "vitest";
import type { Camera, OpenedHome } from "./model";
import { platform } from "./platform";
import { applyHome, useStore } from "./store";
import { makeHome, makeLevel } from "./testFixtures";
import type { CameraPose } from "./view3d/camera";

const onServer = { ...platform.can, server: true };

const camera = (role: string, x: number): Camera => ({
  observer: role === "observerCamera",
  attrs: { role, name: null, x, y: 0, z: 170, yaw: 0, pitch: 0, field_of_view: 1 },
});

/** A home as the server sends it when it loaded the file (anew): with another `id`. */
function loaded(id: number, levels = ["a", "b"]): OpenedHome {
  const home = makeHome({
    cameras: [camera("topCamera", id), camera("observerCamera", id)],
    levels: levels.map((l, i) => makeLevel(l, i * 250)),
  });
  home.attrs.selected_level = levels[0];
  return {
    id,
    path: null,
    home,
    wallShapes: [],
    modified: false,
    canUndo: false,
    canRedo: false,
    cameraMoves: 0,
  };
}

const pose: CameraPose = { x: 1, y: 2, z: 3, yaw: 0, pitch: 0, fov: 1 };
const lookAround = () =>
  useStore.setState({ selectedLevel: "b", viewMode: "observer", visitorPose: pose });

afterEach(() => vi.restoreAllMocks());

beforeEach(() => {
  vi.spyOn(platform, "can", "get").mockReturnValue(onServer);
  vi.spyOn(platform, "clientIds").mockReturnValue(["me"]);
  useStore.setState(useStore.getInitialState(), true);
});

test("a home the server loaded anew keeps the view of this browser", () => {
  applyHome(loaded(1));
  const before = useStore.getState().opened;
  lookAround();
  applyHome(loaded(2));
  const after = useStore.getState();
  expect(after).toMatchObject({ selectedLevel: "b", viewMode: "observer", visitorPose: pose });
  expect(after.opened?.id).toBe(2);
  expect(after.opened?.view).toBe(before?.view);
  expect(after.opened?.follow).toEqual(before?.follow);
});

test("a level that is gone afterwards is left", () => {
  applyHome(loaded(1));
  lookAround();
  applyHome(loaded(2, ["c"]));
  expect(useStore.getState().selectedLevel).toBe("c");
});

test("another home in the desktop app starts with its own view", () => {
  vi.restoreAllMocks();
  applyHome(loaded(1));
  const before = useStore.getState().opened;
  lookAround();
  applyHome(loaded(2));
  const after = useStore.getState();
  expect(after).toMatchObject({ selectedLevel: "a", viewMode: "aerial", visitorPose: null });
  expect(after.opened?.view).not.toBe(before?.view);
});
