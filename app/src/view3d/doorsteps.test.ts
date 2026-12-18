import * as THREE from "three";
import { describe, expect, it } from "vitest";
import type { Doorstep, Home, OpenedHome } from "../model";
import { THRESHOLD_PROPERTY } from "../plan2d/stair";
import { makeHome, makePiece, makeRoom, straightShape } from "../testFixtures";
import { levelInfos, visibleLevels } from "./buildScene";
import { buildDoorsteps } from "./doorsteps";
import { elementOf } from "./select3d";

const square: [number, number][] = [
  [290, 105],
  [310, 105],
  [310, 195],
  [290, 195],
];

const door = (threshold?: string) =>
  makePiece(
    { id: "door1", x: 300, y: 150, width: 90, depth: 20, height: 210 },
    {
      kind: "DoorOrWindow",
      properties: threshold ? [{ name: THRESHOLD_PROPERTY, value: threshold }] : [],
    },
  );

const opened = (home: Home, doorsteps: Doorstep[]): OpenedHome => ({
  id: 1,
  path: null,
  home,
  wallShapes: home.walls.map(straightShape),
  doorsteps,
  modified: false,
  canUndo: false,
  canRedo: false,
  cameraMoves: 0,
});

const build = (home: Home, doorsteps: Doorstep[]) =>
  buildDoorsteps(opened(home, doorsteps), levelInfos(home), visibleLevels(home, null), () => {});

const box = (o: THREE.Object3D) => new THREE.Box3().setFromObject(o);

describe("buildDoorsteps", () => {
  it("makes a stone threshold with its height and color", () => {
    const home = makeHome({
      furniture: [door(JSON.stringify({ mode: "stone", height: 3, color: "#806040" }))],
    });
    const group = build(home, [
      { id: "door1", level: null, parts: [{ polygon: square, top: 3, room: null }] },
    ]);
    expect(group.children.map((c) => c.name)).toEqual(["doorstep:door1"]);
    const mesh = group.children[0] as THREE.Mesh;
    expect(box(mesh).max.y).toBeCloseTo(3);
    expect(box(mesh).min.x).toBeCloseTo(290);
    const mat = (
      Array.isArray(mesh.material) ? mesh.material[0] : mesh.material
    ) as THREE.MeshLambertMaterial;
    expect(mat.color.getHexString()).toBe("806040");
  });

  it("covers a doorstep with the floor of its room at floor height", () => {
    const room = makeRoom(
      [
        [310, 0],
        [600, 0],
        [600, 300],
        [310, 300],
      ],
      { id: "right", floor_color: 0xff336699 },
    );
    const home = makeHome({ rooms: [room], furniture: [door()] });
    const group = build(home, [
      { id: "door1", level: null, parts: [{ polygon: square, top: 0, room: "right" }] },
    ]);
    const mesh = group.children[0] as THREE.Mesh;
    expect(box(mesh).max.y).toBeCloseTo(0);
    const mat = (
      Array.isArray(mesh.material) ? mesh.material[0] : mesh.material
    ) as THREE.MeshLambertMaterial;
    expect(mat.color.getHexString()).toBe("336699");
  });

  it("wins the depth test over the cut face of a wall reaching down through the floor", () => {
    // Walls of upper levels reach down through the floor slab, so the cut of a door at 0 cm
    // leaves a face of the wall exactly at the top of the doorstep
    const room = makeRoom(
      [
        [310, 0],
        [600, 0],
        [600, 300],
        [310, 300],
      ],
      { id: "right" },
    );
    const home = makeHome({ rooms: [room], furniture: [door()] });
    const group = build(home, [
      {
        id: "door1",
        level: null,
        parts: [
          { polygon: square, top: 0, room: "right" },
          { polygon: square, top: 2, room: null },
        ],
      },
    ]);
    for (const mesh of group.children as THREE.Mesh[]) {
      for (const m of mesh.material as THREE.Material[]) {
        expect(m.polygonOffset).toBe(true);
        expect(m.polygonOffsetUnits).toBeLessThan(0);
      }
    }
  });

  it("selects the door when its doorstep is clicked", () => {
    const home = makeHome({ furniture: [door()] });
    const group = build(home, [
      { id: "door1", level: null, parts: [{ polygon: square, top: 2, room: null }] },
    ]);
    expect(elementOf(group.children[0])).toEqual({ id: "door1", kind: "furniture" });
  });

  it("leaves out doorsteps of hidden levels", () => {
    const home = makeHome({ furniture: [door()] });
    const group = buildDoorsteps(
      opened(home, [
        { id: "door1", level: "other", parts: [{ polygon: square, top: 2, room: null }] },
      ]),
      levelInfos(home),
      visibleLevels(home, null),
      () => {},
    );
    expect(group.children).toEqual([]);
  });
});
