// Adding a wall opening from the plan: a rectangular hole in a wall at some height, such as a
// niche or a pass-through. One click on the wall places it; its size is the one used last
// (or the one of the wall opening selected when the tool starts), changed afterwards in the
// properties like the size of a window.

import { t } from "../i18n";
import { forEachPiece, type Home, type Piece, type Pt } from "../model";
import { DEFAULT_PREFERENCES, usePreferences } from "../preferences";
import { useStore } from "../store";
import { useUi } from "../ui/uiStore";
import { nearestWall } from "./interaction";
import { isWallOpening } from "./stair";

/** Width, height above the floor and height of a wall opening in cm. */
export type WallOpeningSize = { width: number; elevation: number; height: number };

export const DEFAULT_WALL_OPENING_SIZE: WallOpeningSize = DEFAULT_PREFERENCES.wallOpeningSize;

/** How far from a wall a click still finds it, in cm. */
const WALL_REACH = 30;

/**
 * Parameters of `wall_opening_add` for a click at `p`: on the nearest straight wall of the
 * level, moved along it so the opening stays inside; null without a wall near the click.
 */
export function wallOpeningParams(
  home: Home,
  levelId: string | null,
  p: Pt,
  size: WallOpeningSize,
): ({ wall_id: string; offset: number } & WallOpeningSize) | null {
  const near = nearestWall(home, levelId, p, WALL_REACH);
  if (!near || near.distance > WALL_REACH) return null;
  const wall = home.walls.find((w) => w.attrs.id === near.id);
  if (!wall) return null;
  const a = wall.attrs;
  const length = Math.hypot(a.x_end - a.x_start, a.y_end - a.y_start);
  const half = Math.min(size.width / 2, length / 2);
  const offset = Math.min(Math.max(near.offset, half), length - half);
  return { wall_id: near.id, offset, ...size };
}

/** The size of a wall opening, or null for other pieces. */
export function wallOpeningSizeOf(piece: Piece | undefined): WallOpeningSize | null {
  if (!piece || !isWallOpening(piece)) return null;
  const a = piece.attrs;
  return { width: a.width, elevation: a.elevation ?? 0, height: a.height };
}

/** Asks for a point on a wall and adds a wall opening there. */
export function startWallOpening(): void {
  const { opened, selection } = useStore.getState();
  // A selected wall opening gives its size to the next ones
  let selected: Piece | undefined;
  if (opened && selection.length === 1) {
    forEachPiece(opened.home.furniture, (p) => {
      if (p.attrs.id === selection[0]) selected = p;
    });
  }
  const fromSelection = wallOpeningSizeOf(selected);
  if (fromSelection) usePreferences.getState().update({ wallOpeningSize: fromSelection });
  useUi.getState().setPointPick({
    labels: [t("Wall opening: click on a wall · Esc cancels")],
    points: [],
    onDone: async ([p]) => {
      const { opened, run, selectedLevel, setSelection } = useStore.getState();
      if (!p || !opened) return;
      const levelId = opened.home.levels.length ? selectedLevel : null;
      const params = wallOpeningParams(
        opened.home,
        levelId,
        p,
        usePreferences.getState().wallOpeningSize,
      );
      if (!params) {
        useStore.setState({ error: t("Click on a straight wall to add a wall opening") });
        return;
      }
      const result = (await run("wall_opening_add", {
        ...params,
        name: t("Wall opening"),
      })) as { id?: string } | undefined;
      if (result?.id) setSelection([result.id]);
    },
  });
}
