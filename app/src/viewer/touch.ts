// Fingers on the plan and on the stick of the virtual visit (viewer for phones).
// No browser API here, so it can be tested.

import type { Pt } from "../model";
import type { ViewTransform } from "../plan2d/drawPlan";

/** Share of the stick's radius around its middle that does nothing. */
const DEAD_ZONE = 0.15;

const middle = (p: Pt[]): Pt => [
  p.reduce((sum, q) => sum + q[0], 0) / p.length,
  p.reduce((sum, q) => sum + q[1], 0) / p.length,
];

const spread = (p: Pt[]) => (p.length < 2 ? 0 : Math.hypot(p[1][0] - p[0][0], p[1][1] - p[0][1]));

/**
 * The plan after one or two fingers moved from `from` to `to` (canvas pixels): what was under
 * them stays under them, two fingers also zoom.
 */
export function moveView(
  view: ViewTransform,
  from: Pt[],
  to: Pt[],
  minScale = 0,
  maxScale = Number.POSITIVE_INFINITY,
): ViewTransform {
  const before = spread(from);
  const after = spread(to);
  const wanted = before > 0 && after > 0 ? (view.scale * after) / before : view.scale;
  const scale = Math.max(minScale, Math.min(maxScale, wanted));
  const [fx, fy] = middle(from);
  const [tx, ty] = middle(to);
  const k = scale / view.scale;
  return {
    scale,
    offsetX: tx - (fx - view.offsetX) * k,
    offsetY: ty - (fy - view.offsetY) * k,
  };
}

/** How fast to walk (0 to 1) for a stick pushed `dx`, `dy` pixels away from its middle. */
export function stickVector(
  dx: number,
  dy: number,
  radius: number,
): { forward: number; side: number } {
  const length = Math.hypot(dx, dy);
  const pushed = Math.min(1, length / radius);
  if (pushed <= DEAD_ZONE) return { forward: 0, side: 0 };
  const speed = (pushed - DEAD_ZONE) / (1 - DEAD_ZONE) / length;
  // Plus 0: no negative zero for a stick that is pushed straight
  return { forward: -dy * speed + 0, side: dx * speed + 0 };
}

type Person = { x: number; y: number; yaw: number };

/** Where the handle that turns the person is, `distance` in front of it. */
export function handlePoint(p: Person, distance: number): Pt {
  return [p.x - Math.sin(p.yaw) * distance, p.y + Math.cos(p.yaw) * distance];
}

/** Direction in which the person looks at `to`. */
export function yawTowards(p: { x: number; y: number }, to: Pt): number {
  return Math.atan2(p.x - to[0], to[1] - p.y);
}

/** What a finger at `at` takes: the person, its handle or, farther than `radius`, nothing. */
export function personUnder(
  p: Person,
  at: Pt,
  distance: number,
  radius: number,
): "move" | "turn" | null {
  const handle = handlePoint(p, distance);
  const toHandle = Math.hypot(at[0] - handle[0], at[1] - handle[1]);
  const toBody = Math.hypot(at[0] - p.x, at[1] - p.y);
  if (Math.min(toHandle, toBody) > radius) return null;
  return toHandle < toBody ? "turn" : "move";
}

/** Share of the distance to the home the view moves in a second with the stick pushed fully. */
const MOVE_SPEED = 0.6;

/**
 * How far (x, z) the 3D view moves over the ground in `seconds` for a pushed stick; `right` is
 * the direction (x, z) to the right in the picture, `distance` how far away the camera is.
 */
export function groundMove(
  right: Pt,
  distance: number,
  stick: { forward: number; side: number },
  seconds: number,
): Pt {
  const k = (distance * MOVE_SPEED * seconds) / (Math.hypot(right[0], right[1]) || 1);
  return [
    (right[0] * stick.side + right[1] * stick.forward) * k,
    (right[1] * stick.side - right[0] * stick.forward) * k,
  ];
}

/**
 * For the element around the views. The 3D view hears the moves of all fingers on the page and
 * takes each for its own: those of fingers that started elsewhere, e.g. on the stick, end here.
 */
export const fingersOfTheirOwn = {
  onPointerMove(e: { pointerType: string; target: EventTarget; stopPropagation(): void }) {
    if (e.pointerType !== "mouse" && !(e.target instanceof HTMLCanvasElement)) e.stopPropagation();
  },
};
