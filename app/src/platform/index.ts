import { tauri } from "./tauri";
import type { Platform } from "./types";
import { web } from "./web";

export type { OtherWindow, Platform } from "./types";

const inBrowser = typeof window !== "undefined" && !("__TAURI_INTERNALS__" in window);

/** The program this page runs in. */
export const platform: Platform = inBrowser ? web : tauri;
