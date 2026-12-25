// Which changes of a home move the view of this window. On a server several browsers show one
// home; each keeps its own camera, level and kind of view, and follows only the changes that it
// made itself. On the desktop every change counts, also those of the CLI and MCP.

import type { OpenedHome } from "./model";
import type { Role } from "./platform/types";

/** What the 3D view follows. A value differs from the one before when the view has to move. */
export type ViewFollow = {
  /** Counts the camera moves by commands, maybe to the same place again */
  moves: number;
  /** Pose of the stored camera of each kind of view */
  topCamera: string;
  observerCamera: string;
};

export type CameraRole = "topCamera" | "observerCamera";
export type ViewMode = "aerial" | "observer";

/** Names Claude in `by` of the updates of a server. */
const CLAUDE = "mcp";

/**
 * Whether an update made by the browser `by` was made by this one
 * (`clients`: its names, with that of its 3D window or editor; null: desktop).
 * Changes of Claude count as own in an editor: it shows what Claude does. A viewer stays where
 * its user is.
 */
export function isOwn(
  by: string | undefined,
  clients: readonly string[] | null,
  role: Role,
): boolean {
  return (
    clients === null ||
    (by !== undefined && clients.includes(by)) ||
    (by === CLAUDE && role === "editor")
  );
}

/** The pose of a stored camera. The time (sun) and the lens (photo) do not move the view. */
function poseKey(opened: OpenedHome, role: CameraRole): string {
  const a = opened.home.cameras.find((c) => c.attrs.role === role)?.attrs;
  return a ? JSON.stringify([a.x, a.y, a.z, a.yaw, a.pitch, a.field_of_view]) : "";
}

/**
 * Number of the view of `next`. A new one starts with another home. A page of a server
 * (`onServer`) shows one home for good: when the server loaded it anew, e.g. while a phone
 * slept, only its `id` is another one.
 */
export function viewOf(prev: OpenedHome | null, next: OpenedHome, onServer: boolean): number {
  const before = prev?.view ?? 0;
  return prev && (onServer || prev.id === next.id) ? before : before + 1;
}

/** `prev`: the state before with its `follow`; `own`: this window made the change. */
export function followView(prev: OpenedHome | null, next: OpenedHome, own: boolean): ViewFollow {
  const follow = prev?.view === next.view ? prev?.follow : undefined;
  if (!prev || !follow) {
    return {
      moves: next.cameraMoves,
      topCamera: poseKey(next, "topCamera"),
      observerCamera: poseKey(next, "observerCamera"),
    };
  }
  if (!own) return follow;
  const camera = (role: CameraRole) => {
    const key = poseKey(next, role);
    return key === poseKey(prev, role) ? follow[role] : key;
  };
  return {
    moves: follow.moves + (next.cameraMoves === prev.cameraMoves ? 0 : 1),
    topCamera: camera("topCamera"),
    observerCamera: camera("observerCamera"),
  };
}

/** Level to show after a change; `prev` is null for a home that was not shown before. */
export function levelAfterChange(
  next: OpenedHome,
  prev: OpenedHome | null,
  current: string | null,
  own: boolean,
): string | null {
  const levels = next.home.levels;
  const homeSelected = next.home.attrs.selected_level;
  // A command selected another level (e.g. level_add): follow it
  const selected = homeSelected && homeSelected !== prev?.home.attrs.selected_level;
  if (selected && (own || !prev)) return homeSelected;
  if (current && levels.some((l) => l.attrs.id === current)) return current;
  return levels.find((l) => l.attrs.id === homeSelected)?.attrs.id ?? levels[0]?.attrs.id ?? null;
}

/** Kind of view after a change: a command may switch the camera (e.g. viewpoint_go). */
export function modeAfterChange(
  next: OpenedHome,
  prev: OpenedHome | null,
  current: ViewMode,
  own: boolean,
): ViewMode {
  const { camera } = next.home.attrs;
  if (prev && (!own || camera === prev.home.attrs.camera)) return current;
  return camera === "observerCamera" ? "observer" : "aerial";
}
