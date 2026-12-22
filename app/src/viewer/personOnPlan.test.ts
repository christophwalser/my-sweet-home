import { expect, test } from "vitest";
import type { Camera, OpenedHome } from "../model";
import { makeHome, makeLevel, makeWall, straightShape } from "../testFixtures";
import { putPerson, startPerson } from "./personOnPlan";

const before = { x: 5, y: 6, z: 170, yaw: 1, pitch: 0.4, fov: 1.3 };

function opened(parts: Parameters<typeof makeHome>[0]): OpenedHome {
  const home = makeHome(parts);
  return {
    id: 1,
    path: null,
    home,
    wallShapes: home.walls.map(straightShape),
    modified: false,
    canUndo: false,
    canRedo: false,
    cameraMoves: 0,
  };
}

test("the person stands on the floor of the shown level and keeps its direction", () => {
  const home = makeHome({ levels: [makeLevel("a", 0), makeLevel("b", 280)] });
  const person = putPerson(home, "b", [100, 200], before);
  expect(person).toEqual({ x: 100, y: 200, z: 450, yaw: 1, pitch: 0, fov: 1.3 });
  expect(putPerson(home, "a", [1, 2], null)).toMatchObject({ x: 1, y: 2, z: 170, yaw: 0 });
});

test("a home without levels has one floor", () => {
  expect(putPerson(makeHome(), null, [1, 2], before).z).toBe(170);
});

test("the visit starts where the home has its visitor", () => {
  const visitor: Camera = {
    observer: true,
    attrs: {
      role: "observerCamera",
      name: null,
      x: 1,
      y: 2,
      z: 3,
      yaw: 4,
      pitch: 5,
      field_of_view: 0.9,
    },
  };
  const start = startPerson(opened({ cameras: [visitor] }));
  expect(start).toEqual({ x: 1, y: 2, z: 3, yaw: 4, pitch: 5, fov: 0.9 });
});

test("without a visitor it starts in the middle of the ground floor", () => {
  const levels = [makeLevel("cellar", -250), makeLevel("ground", 0), makeLevel("up", 250)];
  const walls = [makeWall("w", [0, 0], [400, 0]), makeWall("v", [400, 0], [400, 200])];
  for (const w of walls) w.attrs.level = "ground";
  walls.push(makeWall("far", [9000, 0], [9900, 0], { level: "up" }));
  const person = startPerson(opened({ levels, walls }));
  expect(person.x).toBeCloseTo(202.5);
  expect(person.y).toBeCloseTo(97.5);
  expect(person.z).toBe(170);
});

test("an empty home has a start too", () => {
  expect(startPerson(opened({}))).toMatchObject({ x: 0, y: 0, z: 170 });
  expect(startPerson(opened({ levels: [makeLevel("cellar", -250)] })).z).toBe(-80);
});
