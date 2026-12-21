import { tauri } from "./tauri";
import type { Platform } from "./types";

export type { OtherWindow, Platform } from "./types";

/** The program this page runs in. */
export const platform: Platform = tauri;
