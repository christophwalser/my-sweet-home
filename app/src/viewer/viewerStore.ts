// Where the person of the virtual visit stands in the viewer: set on the plan
// and by walking, kept while the plan or the 3D view is shown. Belongs to this device only.

import { create } from "zustand";
import type { CameraPose } from "../view3d/camera";

export const useViewer = create<{ person: CameraPose | null }>(() => ({ person: null }));
