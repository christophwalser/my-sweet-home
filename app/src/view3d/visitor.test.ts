import * as THREE from "three";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { Pt } from "../model";
import { WALL_OPENING_PROPERTY } from "../plan2d/stair";
import { makeHome, makeLevel, makePiece, makeWall, roundPt, straightShape } from "../testFixtures";
import {
  blocked,
  buildColliders,
  clearance,
  collide,
  groundAt,
  levelOfEye,
  stairTopAt,
  VISITOR_RADIUS,
  VisitorControls,
} from "./visitor";

const flat = (_level: string | null) => 0;

/** A wall along the y axis at x = 100 (thickness 10, height 250). */
function wallHome(furniture = [] as ReturnType<typeof makePiece>[]) {
  const wall = makeWall("w", [100, -500], [100, 500]);
  return { home: makeHome({ walls: [wall], furniture }), shapes: [straightShape(wall)] };
}

describe("levelOfEye", () => {
  const home = makeHome({ levels: [makeLevel("first", 250), makeLevel("ground", 0)] });

  it("is null without levels", () => {
    expect(levelOfEye(makeHome(), 170)).toBeNull();
  });

  it("is the highest level at least 60 cm below the eyes", () => {
    expect(levelOfEye(home, 170)).toBe("ground");
    expect(levelOfEye(home, 309)).toBe("ground");
    expect(levelOfEye(home, 310)).toBe("first");
  });

  it("falls back to the lowest level below all floors", () => {
    expect(levelOfEye(home, -100)).toBe("ground");
  });
});

describe("clearance and collisions", () => {
  it("is infinite without walls", () => {
    const { home } = { home: makeHome() };
    expect(clearance(buildColliders(home, [], flat), [0, 0], 170)).toBe(Number.POSITIVE_INFINITY);
  });

  it("measures the distance to the nearest wall side, negative inside", () => {
    const { home, shapes } = wallHome();
    const c = buildColliders(home, shapes, flat);
    expect(clearance(c, [50, 0], 170)).toBeCloseTo(45);
    expect(clearance(c, [100, 0], 170)).toBeCloseTo(-5);
  });

  it("is blocked closer than the visitor radius", () => {
    const { home, shapes } = wallHome();
    const c = buildColliders(home, shapes, flat);
    expect(blocked(c, [95 - VISITOR_RADIUS - 1, 0], 170)).toBe(false);
    expect(blocked(c, [95 - VISITOR_RADIUS + 1, 0], 170)).toBe(true);
  });

  it("ignores walls below the knees and above the head", () => {
    const low = makeWall("w", [100, -500], [100, 500], { height: 20 });
    const c = buildColliders(makeHome({ walls: [low] }), [straightShape(low)], flat);
    expect(clearance(c, [100, 0], 170)).toBe(Number.POSITIVE_INFINITY);
  });

  it("lets the visitor through doors reaching the floor", () => {
    const door = makePiece(
      { x: 100, y: 0, width: 90, depth: 10, height: 210, angle: Math.PI / 2 },
      { kind: "DoorOrWindow" },
    );
    const { home, shapes } = wallHome([door]);
    const c = buildColliders(home, shapes, flat);
    expect(c.passages).toHaveLength(1);
    expect(clearance(c, [100, 0], 170)).toBe(Number.POSITIVE_INFINITY);
    const end = collide(c, [0, 0], [200, 0], 170);
    expect(roundPt(end)).toEqual([200, 0]);
  });

  it("lets the visitor through a wall opening but not through the wall behind it", () => {
    const front = makeWall("front", [100, -500], [100, 500]);
    const back = makeWall("back", [110, -500], [110, 500]);
    const opening = makePiece(
      { x: 100, y: 0, angle: Math.PI / 2, width: 100, depth: 10, height: 200 },
      {
        kind: "DoorOrWindow",
        properties: [{ name: WALL_OPENING_PROPERTY, value: '{"version":1}' }],
      },
    );
    const colliders = (walls: (typeof front)[]) =>
      buildColliders(makeHome({ walls, furniture: [opening] }), walls.map(straightShape), flat);
    expect(blocked(colliders([front]), [100, 0], 170)).toBe(false);
    expect(blocked(colliders([front, back]), [100, 0], 170)).toBe(true);
  });

  it("does not make passages of windows or low openings", () => {
    const window = makePiece(
      { x: 100, y: 0, height: 120, elevation: 90 },
      { kind: "DoorOrWindow" },
    );
    const { home, shapes } = wallHome([window]);
    expect(buildColliders(home, shapes, flat).passages).toEqual([]);
  });

  it("stops at a wall", () => {
    const { home, shapes } = wallHome();
    const c = buildColliders(home, shapes, flat);
    const end = collide(c, [0, 0], [200, 0], 170);
    expect(end[0]).toBeLessThan(95 - VISITOR_RADIUS + 1e-6);
    expect(end[0]).toBeGreaterThan(95 - VISITOR_RADIUS - VISITOR_RADIUS / 2);
  });

  it("slides along a wall instead of stopping", () => {
    const { home, shapes } = wallHome();
    const c = buildColliders(home, shapes, flat);
    const end = collide(c, [70, 0], [120, 100], 170);
    expect(end[0]).toBeLessThan(95 - VISITOR_RADIUS + 1e-6);
    expect(end[1]).toBeCloseTo(100);
  });

  it("does not move for a zero-length step", () => {
    const { home, shapes } = wallHome();
    const c = buildColliders(home, shapes, flat);
    const p: Pt = [0, 0];
    expect(collide(c, p, p, 170)).toEqual(p);
  });
});

describe("floors and staircases", () => {
  const levels = [makeLevel("ground", 0), makeLevel("first", 250)];
  const elevation = (id: string | null) => (id === "first" ? 250 : 0);
  // Staircase 100 × 300 rising towards −y (its back), up to the first floor
  const stairs = makePiece({
    id: "stairs",
    level: "ground",
    x: 0,
    y: 0,
    width: 100,
    depth: 300,
    height: 260,
    staircase_cut_out_shape: "M0,0 L1,0 L1,1 L0,1 Z",
  });
  const home = makeHome({ levels, furniture: [stairs] });

  it("collects the floors and ramps", () => {
    const c = buildColliders(home, [], elevation);
    expect(c.floors).toEqual([0, 250]);
    expect(c.ramps).toHaveLength(1);
    expect(c.ramps[0].top).toBe(250);
    expect(c.ramps[0].holes).toHaveLength(1);
  });

  it("stands on the floor away from staircases", () => {
    const c = buildColliders(home, [], elevation);
    expect(groundAt(c, [500, 500], 170, 0)).toBe(0);
    expect(groundAt(c, [500, 500], 420, 250)).toBe(250);
  });

  it("rises along the ramp of a staircase", () => {
    const c = buildColliders(home, [], elevation);
    expect(groundAt(c, [0, 150], 170, 0)).toBeCloseTo(0);
    expect(groundAt(c, [0, 0], 170, 100)).toBeCloseTo(125);
    expect(groundAt(c, [0, -150], 400, 240)).toBeCloseTo(250);
  });

  it("does not jump onto a ramp far above or below", () => {
    const c = buildColliders(home, [], elevation);
    // In the middle of the staircase, but coming from the floor 125 cm below
    expect(groundAt(c, [0, 0], 170, 0)).toBe(0);
  });

  it("reports the level a staircase leads to while on its steps", () => {
    const c = buildColliders(home, [], elevation);
    expect(stairTopAt(c, [0, 0], 125)).toBe(250);
    expect(stairTopAt(c, [0, 0], 0)).toBeNull();
    expect(stairTopAt(c, [500, 0], 125)).toBeNull();
  });

  it("prefers the steps of the model when they are loaded", () => {
    const c = { ...buildColliders(home, [], elevation), stepSurfaces: () => [17, 34, 51] };
    expect(groundAt(c, [0, 100], 170, 20)).toBe(34);
  });
});

describe("levels close to each other", () => {
  const levels = (...heights: number[]) =>
    makeHome({ levels: heights.map((h, i) => makeLevel("abc"[i], h)) });

  it("stays on the shown one of two levels at the same height", () => {
    const home = levels(0, 0);
    expect(levelOfEye(home, 170, "a")).toBe("a");
    expect(levelOfEye(home, 170, "b")).toBe("b");
  });

  it("stays on the shown level while one stands on its floor", () => {
    // A floor one meter higher is reached with the eyes, not with the feet
    const home = levels(0, 100);
    expect(levelOfEye(home, 170, "a")).toBe("a");
    expect(levelOfEye(home, 270, "a")).toBe("b");
  });

  it("changes on the stairs as before", () => {
    const home = levels(0, 250);
    expect(levelOfEye(home, 300, "a")).toBe("a");
    expect(levelOfEye(home, 320, "a")).toBe("b");
    expect(levelOfEye(home, 320, "b")).toBe("b");
    expect(levelOfEye(home, 300, "b")).toBe("a");
    expect(levelOfEye(home, 170, "gone")).toBe("a");
  });
});

describe("VisitorControls on a touch screen", () => {
  let now = 0;
  let frames: ((t: number) => void)[] = [];
  const handlers = new Map<string, (e: unknown) => void>();
  const dom = {
    tabIndex: 0,
    focus() {},
    setPointerCapture() {},
    hasPointerCapture: () => false,
    addEventListener: (name: string, f: (e: unknown) => void) => handlers.set(name, f),
    removeEventListener() {},
  } as unknown as HTMLElement;
  const run = (seconds: number) => {
    for (let i = 0; i < seconds * 50; i++) {
      now += 20;
      for (const f of frames.splice(0)) f(now);
    }
  };
  const visitor = () => {
    const v = new VisitorControls(new THREE.PerspectiveCamera(), dom);
    v.enabled = true;
    return v;
  };
  beforeEach(() => {
    now = 0;
    frames = [];
    vi.stubGlobal("window", { setTimeout: () => 0 });
    vi.stubGlobal("requestAnimationFrame", (f: (t: number) => void) => frames.push(f));
    vi.spyOn(performance, "now").mockImplementation(() => now);
  });
  afterEach(() => {
    vi.unstubAllGlobals();
    vi.restoreAllMocks();
  });

  it("walks while the stick is pushed and stops when it is let go", () => {
    const v = visitor();
    v.setWalk(1, 0);
    run(1);
    const full = v.pose.y;
    expect(full).toBeGreaterThan(20);
    v.setWalk(0, 0);
    run(1);
    expect(v.pose.y).toBe(full);
    expect(frames).toHaveLength(0);
  });

  it("walks slower when the stick is pushed less", () => {
    const fast = visitor();
    fast.setWalk(1, 0);
    run(1);
    fast.setWalk(0, 0);
    const slow = visitor();
    slow.setWalk(0.5, 0);
    run(1);
    expect(slow.pose.y / fast.pose.y).toBeCloseTo(0.5, 1);
  });

  it("stands still after the visit ended with the stick still pushed", () => {
    const v = visitor();
    v.setWalk(1, 0);
    run(0.5);
    v.enabled = false;
    run(0.5);
    const { y } = v.pose;
    // The page takes the stick away: it is let go then
    v.setWalk(0, 0);
    v.enabled = true;
    run(0.5);
    expect(v.pose.y).toBe(y);
    expect(frames).toHaveLength(0);
  });

  it("looks around with the first finger only", () => {
    const v = visitor();
    const send = (type: string, pointerId: number, clientX: number) =>
      handlers.get(type)?.({ button: 0, pointerId, clientX, clientY: 0 });
    send("pointerdown", 1, 100);
    send("pointerdown", 2, 500);
    send("pointermove", 2, 600);
    expect(v.pose.yaw).toBe(0);
    send("pointerup", 2, 600);
    send("pointermove", 1, 110);
    expect(v.pose.yaw).toBeCloseTo(0.04, 6);
  });
});
