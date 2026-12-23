// What the viewer shows, and where the person of the virtual visit stands: set on the plan and by
// walking, kept while the plan or the 3D view is shown. Belongs to this device only.

import { create } from "zustand";
import { useStore } from "../store";
import type { CameraPose } from "../view3d/camera";

export type Mode = "plan" | "aerial" | "observer";

export const useViewer = create<{ mode: Mode; person: CameraPose | null }>(() => ({
  mode: "aerial",
  person: null,
}));

/**
 * Keeps the kind of 3D view as chosen here: a home brings its own when it is opened. Behind the
 * plan the visit is over, so that it starts anew where the person is put.
 */
export function keepMode(): () => void {
  const keep = () => {
    const wanted = useViewer.getState().mode === "observer" ? "observer" : "aerial";
    const { viewMode, setViewMode } = useStore.getState();
    if (viewMode !== wanted) setViewMode(wanted);
  };
  keep();
  const stops = [useStore.subscribe(keep), useViewer.subscribe(keep)];
  return () => {
    for (const stop of stops) stop();
  };
}

const key = (home: string) => `msh.viewer.${home}`;

/** Remembers what is shown of a home for a page that is loaded again, see `comeBack`. */
export function keepPlace(home: string): void {
  const { mode, person } = useViewer.getState();
  const place = { mode, person, level: useStore.getState().selectedLevel };
  try {
    sessionStorage.setItem(key(home), JSON.stringify(place));
  } catch {
    // Nothing is kept here: the page starts anew
  }
}

/**
 * Shows what was shown before the page was loaded again: after an update of the server, or when
 * the phone needed the memory of the page. For the start, before the home is there.
 */
export function comeBack(home: string): void {
  let place: { mode?: unknown; person?: Partial<CameraPose> | null; level?: unknown } | null;
  try {
    place = JSON.parse(sessionStorage.getItem(key(home)) ?? "null");
  } catch {
    return;
  }
  if (!place) return;
  const { mode, person: p, level } = place;
  if (mode === "plan" || mode === "aerial" || mode === "observer") useViewer.setState({ mode });
  if (p && [p.x, p.y, p.z, p.yaw, p.pitch, p.fov].every(Number.isFinite)) {
    useViewer.setState({ person: p as CameraPose });
  }
  // The level when the home is there, before anything is drawn
  const stop = useStore.subscribe(({ opened, selectLevel }) => {
    if (!opened) return;
    stop();
    const found = opened.home.levels.find((l) => l.attrs.id === level);
    if (found) selectLevel(found.attrs.id);
  });
}
