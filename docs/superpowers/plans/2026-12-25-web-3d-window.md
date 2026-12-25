# 3D window in the browser: Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:executing-plans. Steps use checkbox (`- [ ]`) syntax.

**Goal:** The browser version opens the 3D view in its own window, like the desktop app.

**Architecture:** `web/windows.ts` connects the editor page and its 3D window (`postMessage`, opener). The web
platform implements the window functions of `Platform` with it, so `layout/view3dWindow.ts` stays shared.

**Tech Stack:** React, TypeScript, Vitest; no change of the server.

**Spec:** `docs/superpowers/specs/2026-12-25-web-3d-window-design.md`

## Global Constraints

- Code, comments and docs in English; UI texts through `t()` with entries in `de.json`, `fr.json`, `it.json`.
- The desktop app behaves as before.

## Review Focus

- The browser blocks the window: the view stays, a message appears. (Task 2)
- The 3D window loads slowly: it must not reset the level or selection of the editor. (Task 2)
- A command of one window moves the camera: the other one follows. (Task 1)
- The home is renamed, then the 3D window is reloaded: still the 3D window. (Task 1)
- Claude asks for an image while the editor was used last. (Task 1)

### Task 1: The two windows know each other

**Files:** create `app/src/web/windows.ts`, `windows.test.ts`; modify `platform/types.ts`, `platform/web.ts`,
`platform/tauri.ts`, `viewFollow.ts`, `store.ts`, `web/session.ts` and their tests.

**Interfaces, produced:**
- `isView3DPage(): boolean`, `openPartner(options): OtherWindow` (throws `the browser blocked the window`),
  `findPartner(): Promise<OtherWindow | null>`, `sendToPartner(event, payload)`,
  `onPartnerEvent(event, handler): () => void`, `partnerClient(): string | null`,
  `answerThroughPartner(answer): boolean`, `startWindows(): () => void`
- `Platform.can.view3dWindow: boolean`; `Platform.clientIds(): string[] | null` replaces `clientId()`

- [x] Failing tests: events arrive only from the partner and the own origin; a reloaded editor finds its window;
  closing is told once; blocked window throws; the client of the partner counts as own; an answer to a passed-on
  question goes back to the editor; renaming keeps the hash
- [x] Implement, tests pass, commit

### Task 2: Editor and 3D page

**Files:** create `app/src/web/View3DPage.tsx`; modify `WebApp.tsx`, `Editor.tsx`, `View3DWindow.tsx`, `App.tsx`,
`ui/commands.ts`, `errorText.ts`, `ui/webCommands.test.ts`, translations.

- [x] Failing tests: `view3d.detach` is offered in the browser; a blocked window leaves `detached` false
- [x] The shared state starts when the home is there; full screen button; closes with the editor
- [x] Tests, types, lint, i18n pass, commit

### Task 3: Documentation and real browsers

- [x] `ARCHITECTURE.md`, online version design, `CHANGELOG.md`
- [x] The frontend checks of `scripts/check.ps1` pass (no Rust code changed)
- [x] Real server and browser: open, select both ways, change, undo, reload of each window, close of each window,
  rename, `view_3d_image` with the editor used last
