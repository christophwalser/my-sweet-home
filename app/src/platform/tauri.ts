// The desktop app: a thin layer over Tauri.

import { invoke } from "@tauri-apps/api/core";
import { emitTo, listen } from "@tauri-apps/api/event";
import { join, tempDir } from "@tauri-apps/api/path";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import {
  getAllWebviewWindows,
  getCurrentWebviewWindow,
  WebviewWindow,
} from "@tauri-apps/api/webviewWindow";
import { open, save } from "@tauri-apps/plugin-dialog";
import type { OtherWindow, Platform } from "./types";

function other(window: WebviewWindow): OtherWindow {
  return {
    focus: () => window.setFocus(),
    close: () => window.close(),
    onClosed: (handler) => {
      void window.once("tauri://destroyed", handler);
      void window.once("tauri://error", handler);
    },
  };
}

export const tauri: Platform = {
  kind: "desktop",
  can: { files: true, windows: true, zoom: true, server: false },
  get windowLabel() {
    return getCurrentWebviewWindow().label;
  },
  clientId: () => null,
  invoke,
  // The custom `msh` URI scheme is served under this address on Windows
  resourceBase: "http://msh.localhost",
  listen: (event, handler) =>
    getCurrentWebviewWindow().listen(event, (e) => handler(e.payload as never)),
  listenAll: (event, handler) => listen(event, (e) => handler(e.payload as never)),
  emitTo: (label, event, payload) => emitTo(label, event, payload),
  setTitle: (title) => void getCurrentWebviewWindow().setTitle(title),
  setZoom: (factor) =>
    void getCurrentWebview()
      .setZoom(factor)
      .catch(() => {}),
  bringToFront: async () => {
    const window = getCurrentWebviewWindow();
    await window.unminimize().catch(() => {});
    await window.setFocus().catch(() => {});
  },
  closeWindow: () => getCurrentWebviewWindow().close(),
  closeAllWindows: async () => {
    for (const w of await getAllWebviewWindows()) await w.close();
  },
  onCloseRequested: (mayClose) =>
    getCurrentWebviewWindow().onCloseRequested(async (event) => {
      if (!(await mayClose())) event.preventDefault();
    }),
  openWindow: (label, options) =>
    other(new WebviewWindow(label, { ...options, dragDropEnabled: false })),
  findWindow: async (label) => {
    const window = await WebviewWindow.getByLabel(label);
    return window && other(window);
  },
  openFile: (options) => open({ ...options, multiple: false }),
  openFiles: async (options) => (await open({ ...options, multiple: true })) ?? [],
  saveFile: (options) => save(options),
  tempFile: async (...parts) => join(await tempDir(), ...parts),
};
