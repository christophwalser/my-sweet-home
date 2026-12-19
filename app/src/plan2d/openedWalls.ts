// The walls a wall opening belongs to. Doors and windows cut every wall they touch (a wall and
// the insulation in front of it), a wall opening only the wall it was made in.

import type { Home, Piece } from "../model";
import { isWallOpening } from "./stair";

/** Walls whose axes are at most this far apart (cm) count as one wall in line. */
const IN_LINE = 1;

/**
 * IDs of the walls that the wall opening `p` goes through: the parallel straight wall whose
 * axis is nearest to its middle, with the walls in line with it that it reaches. Null if `p`
 * cuts every wall it touches: a door or window, or a wall opening that stands in no such wall.
 */
export function openedWalls(home: Home, p: Piece): Set<string> | null {
  if (!isWallOpening(p)) return null;
  const a = p.attrs;
  const cos = Math.cos(a.angle ?? 0);
  const sin = Math.sin(a.angle ?? 0);
  const hits: { id: string; distance: number }[] = [];
  for (const { attrs: w } of home.walls) {
    if (w.level !== a.level || w.arc_extent) continue;
    const dx = w.x_end - w.x_start;
    const dy = w.y_end - w.y_start;
    const len = Math.hypot(dx, dy);
    if (len < 1e-3 || Math.abs(dx * sin - dy * cos) / len > 0.01) continue;
    const along = ((a.x - w.x_start) * dx + (a.y - w.y_start) * dy) / len;
    const distance = Math.abs((a.x - w.x_start) * dy - (a.y - w.y_start) * dx) / len;
    if (distance > w.thickness / 2) continue;
    if (along + a.width / 2 <= 0 || along - a.width / 2 >= len) continue;
    hits.push({ id: w.id, distance });
  }
  if (hits.length === 0) return null;
  const nearest = Math.min(...hits.map((h) => h.distance));
  return new Set(hits.filter((h) => h.distance <= nearest + IN_LINE).map((h) => h.id));
}
