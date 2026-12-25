// The mark of pieces with notes: a small sheet of paper in the plan of the editor. It keeps its
// size on the screen and is not part of prints and exports.

import { forEveryPiece, type Home, isReference, type Piece, type Pt } from "../model";
import { roofOf } from "./roof";
import { openingOf, stairOf } from "./stair";

/** The piece with this ID if its properties have the field for notes, else null. */
export function notablePiece(home: Home, id: string): Piece | null {
  let found: Piece | null = null;
  forEveryPiece(home.furniture, (p) => {
    if (p.attrs.id !== id || isReference(p)) return;
    if (!roofOf(p) && !stairOf(p) && !openingOf(p)) found = p;
  });
  return found;
}

/** Size of the mark in CSS pixels. */
export const NOTE_MARK_SIZE = 14;

/**
 * Middle of the mark of a piece in plan coordinates: inside its corner at the top right of the
 * plan, however it is turned. `size` is the size of the mark in cm; null if the piece is smaller.
 */
export function noteMarkAt(piece: Piece, size: number): Pt | null {
  const a = piece.attrs;
  const w = a.width_in_plan ?? a.width;
  const d = a.depth_in_plan ?? a.depth;
  if (Math.max(w, d) < size) return null;
  const sin = Math.sin(a.angle ?? 0);
  const cos = Math.cos(a.angle ?? 0);
  // From the middle of the piece to the corner furthest to the right and up
  let corner: Pt = [0, 0];
  for (const x of [-w / 2, w / 2]) {
    for (const y of [-d / 2, d / 2]) {
      const p: Pt = [x * cos - y * sin, x * sin + y * cos];
      if (p[0] - p[1] > corner[0] - corner[1]) corner = p;
    }
  }
  const length = Math.hypot(...corner);
  const inside = Math.max(0, length - size * 0.8) / length;
  return [a.x + corner[0] * inside, a.y + corner[1] * inside];
}

/** Draws the mark with its middle at `at`; `size` in cm. */
export function drawNoteMark(ctx: CanvasRenderingContext2D, at: Pt, size: number): void {
  const w = size * 0.8;
  const fold = size * 0.28;
  const [l, t] = [at[0] - w / 2, at[1] - size / 2];
  const [r, b] = [l + w, t + size];
  ctx.save();
  ctx.fillStyle = "#ffd54a";
  ctx.strokeStyle = "#5f4700";
  ctx.lineWidth = size / 14;
  ctx.lineJoin = "round";
  ctx.beginPath();
  ctx.moveTo(l, t);
  ctx.lineTo(r - fold, t);
  ctx.lineTo(r, t + fold);
  ctx.lineTo(r, b);
  ctx.lineTo(l, b);
  ctx.closePath();
  ctx.fill();
  // The folded corner and two lines of writing
  ctx.moveTo(r - fold, t);
  ctx.lineTo(r - fold, t + fold);
  ctx.lineTo(r, t + fold);
  for (const y of [0.52, 0.74]) {
    ctx.moveTo(l + w * 0.22, t + size * y);
    ctx.lineTo(r - w * 0.22, t + size * y);
  }
  ctx.stroke();
  ctx.restore();
}
