import type * as THREE from "three";
import { describe, expect, it } from "vitest";
import type { Home, OpenedHome, Wall } from "../model";
import { WALL_OPENING_PROPERTY } from "../plan2d/stair";
import { makeHome, makePiece, makeRoom, makeWall, straightShape } from "../testFixtures";
import {
  buildRooms,
  buildWalls,
  levelInfos,
  surfaceMaterial,
  visibleLevels,
  WallGeometryCache,
} from "./buildScene";
import { disposeObject } from "./models";

const door = (x: number) =>
  makePiece({ id: "door", x, y: 0, width: 90, depth: 20, height: 210 }, { kind: "DoorOrWindow" });

/** Two walls at a corner, a door in the first one and a table in the room. */
const home = (doorX = 200, tableX = 100): Home =>
  makeHome({
    walls: [
      makeWall("w1", [0, 0], [400, 0], { thickness: 20 }),
      makeWall("w2", [400, 0], [400, 300], { thickness: 20 }),
    ],
    furniture: [door(doorX), makePiece({ id: "table", x: tableX, y: 150 })],
  });

const opened = (h: Home): OpenedHome => ({
  id: 1,
  path: null,
  home: h,
  wallShapes: h.walls.map(straightShape),
  modified: false,
  canUndo: false,
  canRedo: false,
  cameraMoves: 0,
});

const build = (h: Home, cache?: WallGeometryCache) => {
  const group = buildWalls(opened(h), levelInfos(h), visibleLevels(h, null), () => {}, cache);
  cache?.commit();
  const geometry = (name: string) =>
    (group.getObjectByName(name) as THREE.Mesh).geometry as THREE.BufferGeometry;
  return { group, w1: geometry("wall:w1"), w2: geometry("wall:w2") };
};

const positions = (g: THREE.BufferGeometry) => Array.from(g.getAttribute("position").array);

describe("WallGeometryCache", () => {
  it("builds the same walls as without cache", () => {
    const plain = build(home());
    const cached = build(home(), new WallGeometryCache());
    expect(positions(cached.w1)).toEqual(positions(plain.w1));
    expect(cached.w1.groups).toEqual(plain.w1.groups);
    expect(positions(cached.w2)).toEqual(positions(plain.w2));
    // The door opening is cut: more triangles than the closed second wall
    expect(cached.w1.getAttribute("position").count).toBeGreaterThan(
      cached.w2.getAttribute("position").count,
    );
  });

  it("reuses all walls when only other furniture changed", () => {
    const cache = new WallGeometryCache();
    const first = build(home(200, 100), cache);
    const built = cache.built;
    const second = build(home(200, 180), cache);
    expect(cache.built).toBe(built);
    expect(second.w1).toBe(first.w1);
    expect(second.w2).toBe(first.w2);
  });

  it("cuts again only the wall whose opening moved, and frees its old geometry", () => {
    const cache = new WallGeometryCache();
    const first = build(home(200), cache);
    let freed = false;
    first.w1.addEventListener("dispose", () => {
      freed = true;
    });
    const built = cache.built;
    const second = build(home(250), cache);
    expect(cache.built).toBe(built + 1);
    expect(second.w1).not.toBe(first.w1);
    expect(second.w2).toBe(first.w2);
    expect(freed).toBe(true);
    expect(positions(second.w1)).toEqual(positions(build(home(250)).w1));
  });

  it("owns its geometries: disposing the scene leaves them, clear frees them", () => {
    const cache = new WallGeometryCache();
    const { group, w1 } = build(home(), cache);
    let freed = false;
    w1.addEventListener("dispose", () => {
      freed = true;
    });
    disposeObject(group);
    expect(freed).toBe(false);
    cache.clear();
    expect(freed).toBe(true);
  });
});

describe("wall openings", () => {
  const opening = (attrs = {}) =>
    makePiece(
      { id: "o", x: 200, y: 0, width: 90, depth: 20, height: 60, elevation: 120, ...attrs },
      {
        kind: "DoorOrWindow",
        properties: [{ name: WALL_OPENING_PROPERTY, value: '{"version":1}' }],
      },
    );
  const front = makeWall("front", [0, 0], [400, 0], { thickness: 20 });
  const isCut = (walls: Wall[], id: string, piece = opening()) => {
    const count = (furniture: Home["furniture"]) => {
      const h = makeHome({ walls, furniture });
      const group = buildWalls(opened(h), levelInfos(h), visibleLevels(h, null), () => {});
      const mesh = group.getObjectByName(`wall:${id}`) as THREE.Mesh;
      return mesh.geometry.getAttribute("position").count;
    };
    return count([piece]) !== count([]);
  };

  it("cuts its own wall but not the wall right behind it", () => {
    for (const y of [20, -20]) {
      const back = makeWall("back", [400, y], [0, y], { thickness: 20 });
      expect(isCut([back, front], "front")).toBe(true);
      expect(isCut([back, front], "back")).toBe(false);
    }
  });

  it("takes the nearest wall when two walls overlap", () => {
    const back = makeWall("back", [0, 8], [400, 8], { thickness: 20 });
    expect(isCut([back, front], "front")).toBe(true);
    expect(isCut([back, front], "back")).toBe(false);
  });

  it("goes through both walls at the joint of two walls in line", () => {
    const walls = [
      makeWall("a", [0, 0], [200, 0], { thickness: 20 }),
      makeWall("b", [200, 0], [400, 0], { thickness: 20 }),
    ];
    expect(isCut(walls, "a")).toBe(true);
    expect(isCut(walls, "b")).toBe(true);
  });

  it("leaves doors cutting through all walls they touch", () => {
    const back = makeWall("back", [0, 20], [400, 20], { thickness: 20 });
    expect(isCut([front, back], "front", door(200))).toBe(true);
    expect(isCut([front, back], "back", door(200))).toBe(true);
  });
});

describe("surfaceMaterial", () => {
  it("is matt without shininess and has a highlight when shiny", () => {
    expect(surfaceMaterial({ color: 0xff0000 }, null).type).toBe("MeshLambertMaterial");
    expect(surfaceMaterial({ color: 0xff0000 }, 0).type).toBe("MeshLambertMaterial");
    const shiny = surfaceMaterial({ color: 0xff0000 }, 0.25) as THREE.MeshPhongMaterial;
    expect(shiny.type).toBe("MeshPhongMaterial");
    expect(shiny.shininess).toBe(32);
    expect(shiny.color.getHex()).toBe(0xff0000);
  });
});

describe("buildRooms", () => {
  it("closes the ceiling over a wall lower than the ceiling, next to a room", () => {
    const room = makeRoom(
      [
        [0, 0],
        [300, 0],
        [300, 200],
        [0, 200],
      ],
      { id: "r" },
    );
    const h = (height: number | null) =>
      makeHome({
        rooms: [room],
        walls: [makeWall("low", [100, 205], [200, 205], { thickness: 10, height })],
      });
    const caps = (home: Home) =>
      buildRooms(
        opened(home),
        levelInfos(home),
        visibleLevels(home, null),
        () => {},
      ).children.filter((c) => c.name.startsWith("wallCeiling:"));
    expect(caps(h(100)).map((c) => c.name)).toEqual(["wallCeiling:low"]);
    // A wall up to the ceiling needs none
    expect(caps(h(null))).toEqual([]);
  });

  it("builds the floor of a room clipped by doorsteps from its pieces", () => {
    const room = makeRoom(
      [
        [0, 0],
        [300, 0],
        [300, 40],
        [0, 40],
      ],
      { id: "r", ceiling_visible: false },
    );
    const home = makeHome({ rooms: [room] });
    const floorOf = (o: OpenedHome) =>
      buildRooms(o, levelInfos(home), visibleLevels(home, null), () => {}).children.find(
        (c) => c.name === "floor:r",
      ) as THREE.Mesh;
    // A doorstep from x 100 to 200 cuts the room in two
    const clipped: OpenedHome = {
      ...opened(home),
      roomFloors: [
        {
          id: "r",
          polygons: [
            [
              [0, 0],
              [100, 0],
              [100, 40],
              [0, 40],
            ],
            [
              [200, 0],
              [300, 0],
              [300, 40],
              [200, 40],
            ],
          ],
        },
      ],
    };
    const xs = (m: THREE.Mesh) => {
      const pos = m.geometry.getAttribute("position");
      const out = new Set<number>();
      for (let i = 0; i < pos.count; i++) out.add(Math.round(pos.getX(i)));
      return [...out].sort((a, b) => a - b);
    };
    expect(xs(floorOf(opened(home)))).toEqual([0, 300]);
    expect(xs(floorOf(clipped))).toEqual([0, 100, 200, 300]);
  });
});
