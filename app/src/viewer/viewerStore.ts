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
