// The person of the virtual visit in the viewer: put on the plan, and where it stands at first.

import type { Home, OpenedHome, Pt } from "../model";
import { planBounds } from "../plan2d/drawPlan";
import type { CameraPose } from "../view3d/camera";
import { EYE_HEIGHT } from "../view3d/visitor";

/** Field of view of the person if the home has none. */
const FOV = 1.1;

/** The person at a point of the plan of a level, looking where it looked `before`. */
export function putPerson(
  home: Home,
  levelId: string | null,
  at: Pt,
  before: CameraPose | null,
): CameraPose {
  const elevation = home.levels.find((l) => l.attrs.id === levelId)?.attrs.elevation ?? 0;
  return {
    x: at[0],
    y: at[1],
    z: elevation + EYE_HEIGHT,
    yaw: before?.yaw ?? 0,
    pitch: 0,
    fov: before?.fov ?? FOV,
  };
}

/** The visitor stored in the home, else a person in the middle of the ground floor. */
export function startPerson(opened: OpenedHome): CameraPose {
  const { home, wallShapes } = opened;
  const a = home.cameras.find((c) => c.attrs.role === "observerCamera")?.attrs;
  if (a) return { x: a.x, y: a.y, z: a.z, yaw: a.yaw, pitch: a.pitch, fov: a.field_of_view };
  const levels = [...home.levels].sort((l, m) => l.attrs.elevation - m.attrs.elevation);
  const ground = levels.find((l) => l.attrs.elevation >= 0) ?? levels[levels.length - 1];
  const levelId = ground?.attrs.id ?? null;
  const b = planBounds({ home, wallShapes, levelId, icons: new Map() });
  return putPerson(home, levelId, b ? [(b[0] + b[2]) / 2, (b[1] + b[3]) / 2] : [0, 0], null);
}
