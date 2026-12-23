import { describe, expect, it } from "vitest";
import type { Pt } from "../model";
import { groundMove, handlePoint, moveView, personUnder, stickVector, yawTowards } from "./touch";

const view = { scale: 2, offsetX: 10, offsetY: 20 };
/** Point of the plan shown at a point of the canvas */
const world = (v: typeof view, p: Pt): Pt => [
  (p[0] - v.offsetX) / v.scale,
  (p[1] - v.offsetY) / v.scale,
];
const close = (a: Pt, b: Pt) => {
  expect(a[0]).toBeCloseTo(b[0], 6);
  expect(a[1]).toBeCloseTo(b[1], 6);
};

describe("moveView", () => {
  it("moves the plan with one finger", () => {
    const next = moveView(view, [[100, 100]], [[130, 90]]);
    expect(next.scale).toBe(2);
    close(world(next, [130, 90]), world(view, [100, 100]));
  });

  it("keeps what is between two fingers while they zoom and move", () => {
    const next = moveView(
      view,
      [
        [100, 100],
        [200, 100],
      ],
      [
        [100, 150],
        [300, 150],
      ],
    );
    expect(next.scale).toBeCloseTo(4, 6);
    close(world(next, [200, 150]), world(view, [150, 100]));
  });

  it("stops zooming at the limits without jumping", () => {
    const from: Pt[] = [
      [100, 100],
      [101, 100],
    ];
    const to: Pt[] = [
      [0, 100],
      [2000, 100],
    ];
    const next = moveView(view, from, to, 0.1, 5);
    expect(next.scale).toBe(5);
    close(world(next, [1000, 100]), world(view, [100.5, 100]));
  });

  it("survives two fingers on the same point", () => {
    const p: Pt[] = [
      [50, 50],
      [50, 50],
    ];
    expect(moveView(view, p, p)).toEqual(view);
  });
});

describe("stickVector", () => {
  it("stands still near the middle", () => {
    expect(stickVector(3, -3, 50)).toEqual({ forward: 0, side: 0 });
  });

  it("walks forward when pushed up and sideways when pushed right", () => {
    expect(stickVector(0, -50, 50)).toEqual({ forward: 1, side: 0 });
    expect(stickVector(50, 0, 50)).toEqual({ forward: 0, side: 1 });
  });

  it("is slower when pushed less, and never faster than at the edge", () => {
    expect(stickVector(0, -30, 50).forward).toBeGreaterThan(0.3);
    expect(stickVector(0, -30, 50).forward).toBeLessThan(0.8);
    const far = stickVector(400, 300, 50);
    expect(Math.hypot(far.forward, far.side)).toBeCloseTo(1, 6);
  });
});

describe("the person on the plan", () => {
  const person = { x: 100, y: 200, yaw: 0 };

  it("looks where the handle is dragged", () => {
    for (const yaw of [0, 1, -2, 3]) {
      const handle = handlePoint({ ...person, yaw }, 50);
      expect(yawTowards(person, handle)).toBeCloseTo(yaw, 6);
      expect(Math.hypot(handle[0] - person.x, handle[1] - person.y)).toBeCloseTo(50, 6);
    }
    // Yaw 0 looks down in the plan, as the 3D view does
    close(handlePoint(person, 50), [100, 250]);
  });

  it("is taken by its body or by its handle, else not at all", () => {
    expect(personUnder(person, [105, 195], 50, 20)).toBe("move");
    expect(personUnder(person, [100, 255], 50, 20)).toBe("turn");
    expect(personUnder(person, [160, 200], 50, 20)).toBeNull();
    // Between the two, the nearer one counts
    expect(personUnder(person, [100, 218], 30, 20)).toBe("turn");
  });
});

describe("groundMove", () => {
  it("moves the view where the stick is pushed, seen from the camera", () => {
    // Right of the picture is +x: forward is -z
    close(groundMove([1, 0], 1000, { forward: 1, side: 0 }, 0.1), [0, -60]);
    close(groundMove([1, 0], 1000, { forward: 0, side: 1 }, 0.1), [60, 0]);
    // Camera turned by a quarter: right is +z, forward is +x
    close(groundMove([0, 1], 1000, { forward: 1, side: 0 }, 0.1), [60, 0]);
  });

  it("is faster far away and slower with a stick pushed less", () => {
    const [x] = groundMove([1, 0], 1000, { forward: 0, side: 1 }, 0.1);
    expect(groundMove([1, 0], 3000, { forward: 0, side: 1 }, 0.1)[0]).toBeCloseTo(3 * x, 6);
    expect(groundMove([1, 0], 1000, { forward: 0, side: 0.5 }, 0.1)[0]).toBeCloseTo(x / 2, 6);
  });
});
