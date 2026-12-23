# Online version, stage 3: viewer for the phone – implementation plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** On a phone the address of a home shows a viewer: plan, 3D view and virtual visit by touch, without any way to change the home.

**Architecture:** The viewer is a second page beside the editor (`app/src/viewer`), loaded on its own, with the same store, plan drawing and 3D view. It connects with the role `viewer` that the server knows since stage 2. To make the first load through the VPN short, the server tells which pictures of a home are equal (loaded once) and offers a second address with smaller pictures.

**Tech Stack:** React, zustand, three.js, Vitest; Rust, axum, the crate `image` (already used by `msh-core`).

**Spec:** `docs/superpowers/specs/2026-12-20-online-version-design.md`, sections 6.3, 6.4, 7.2 and the results of stage 0 (section 13). The prototype on the local branch `prototype/online-version` (`app/src/proto`) was tried and accepted by the user; its behavior is the reference, its code is a starting point.

## Findings

- The reference home has about 57 MB of files. 50 MB are pictures, and 24 MB of these are copies of the same picture: each model brings its own copy of the common textures. 16 pictures larger than 1024 pixels make up 18 MB. The models are 5 MB when compressed, which the server does already.
- A home that nobody has open leaves the memory of the server after 30 minutes. A phone that comes back after that gets it with a new `id`, and level, camera and visit start again. The editor on a laptop that slept has the same problem.

## Global Constraints

- A viewer only runs commands marked `Access::Viewer`; it can change nothing.
- Nothing can be selected in the viewer. Level, view and position belong to the device.
- 2D: one finger moves, two zoom, double tap fits, a tap puts the person on the shown level, a handle turns it. 3D: one finger turns, two zoom and move, a stick for the right thumb moves over the ground. Walk: dragging looks around, a stick walks, starting where the person stands.
- Field of view of the visit along the longer side. 3D quality "low", no shadows, without changing the preferences of the editor on the same device.
- A small screen, or a device without mouse or touchpad, gets the viewer. A link switches, the choice is remembered on the device.
- UI strings in English through `t()`, with German, French and Italian texts.
- The Windows app and the editor in the browser look and work as before.
- No private data in the repository; the reference home is named only by its numbers.

## Review Focus

- A finger is lost (call, notification, `pointercancel`) while the stick is pushed or the plan is moved: nothing keeps moving.
- The home is changed, replaced, renamed or deleted by the editor while the phone shows it.
- The phone sleeps for longer than the server keeps the home, or the server is updated meanwhile: the page comes back at the same place.
- A picture that cannot be read, is turned by its EXIF data, is transparent, or is huge: shown as before, and several at once do not fill the memory of the server.
- Homes without levels, without a stored visitor, or empty.

---

### Task 1: Equal pictures are loaded once

**Files:** modify `crates/msh-host/src/addresses.rs`, `document.rs`; `app/src/model.ts`, `homePatch.ts`, `store.ts`, `api.ts`, `view3d/models.ts`; tests in `crates/msh-host/tests/shared.rs`, `app/src/api.test.ts`, `app/src/homePatch.test.ts`.

**Interfaces – produces:**
- `HomeView::copies` and `HomePatch::copies: Option<BTreeMap<String, String>>`: name of a picture → name of the first equal one, sent when `resources` is sent.
- `setDocAddresses(id, groups, copies)`; `docResourceUrl` uses the first of equal pictures; `firstCopyUrl(url: string): string` does the same for addresses that a model file leads to.

- [ ] Test (Rust): two models with the same picture and different ones: `copies` maps the second to the first by name; an equal `.mtl` or `.obj` is not in it; after the first model is removed the map follows. Fails: no field `copies`.
- [ ] Implement: pictures are recognized by their first bytes (PNG, JPEG), compared by SHA-256 of the data.
- [ ] Test (TS): `docResourceUrl(1, "3/wood.jpg")` gives the address of `1/wood.jpg`; `firstCopyUrl` maps `/res/doc/h…/3/wood.jpg`, also with encoded characters, and leaves other addresses alone; without `copies` (desktop) nothing changes; a patch without `copies` keeps the ones before.
- [ ] Implement; `models.ts` sets `THREE.DefaultLoadingManager.setURLModifier(firstCopyUrl)`.
- [ ] Commit.

### Task 2: Smaller pictures for the phone

**Files:** create `crates/msh-server/src/pictures.rs`; modify `crates/msh-server/src/web.rs`, `Cargo.toml` (workspace dependency `image`), `app/src/platform/web.ts`, `app/src/api.ts`.

**Interfaces – produces:**
- `pictures::small(data: &[u8]) -> Option<Small>` with `Small { data: Vec<u8>, content_type: &'static str }`; `None`: send the original.
- Route `/small/{kind}/{key}/{*entry}`: as `/res/…`, with small pictures, same cache headers.
- `useSmallPictures()` in `platform/web.ts`; `docResourceUrl(id, entry, full = false)`.

- [ ] Tests (Rust): a 2048 × 1024 JPEG becomes 1024 × 512; a picture with transparency stays PNG and transparent; an opaque PNG becomes a JPEG if that is smaller; a picture turned by EXIF comes out turned; a small JPEG, broken data and other files give `None`; the route answers with the small picture and `immutable`, `/res` with the original.
- [ ] Implement: longest side 1024, JPEG quality 80, color profile kept, limits of the decoder on, at most two pictures at a time (semaphore).
- [ ] Commit.

### Task 3: The view survives a home that is loaded anew

**Files:** modify `app/src/model.ts` (`OpenedHome.view?: number`), `store.ts`, `viewFollow.ts`, `view3d/View3D.tsx`, `plan2d/PlanView.tsx`; tests `viewFollow.test.ts`, `store.test.ts` if there is one, else `viewFollow.test.ts`.

**Interfaces – produces:** `viewOf(prev, next, onServer): number` in `viewFollow.ts`: the number of the view; the same as before for the desktop only with the same `id`, on a server for every state of the page (a page shows one home). `View3D` and the plans place the view anew only when `opened.view` changes.

- [ ] Tests: desktop, new `id` → new view, level of the home; server, new `id` → view, level, mode and `follow` as before; a level that is gone → the level of the home.
- [ ] Implement, commit.

### Task 4: Touch in the 3D view and the virtual visit

**Files:** create `app/src/viewer/{touch.ts,touch.test.ts,Stick.tsx,viewerStore.ts}`; modify `app/src/view3d/{View3D.tsx,camera.ts,visitor.ts}` with tests in `scene.test.ts`, `visitor.test.ts`.

**Interfaces – produces:** `View3D({ viewer?: boolean })`; `useViewer: { person: CameraPose | null }`; `VisitorControls.setWalk(forward, side)`, `.longSide`; `longSideFov(fov, aspect)`; `touch.ts`: `moveView`, `stickVector`, `handlePoint`, `yawTowards`, `personUnder`, `groundMove` (as in the prototype, with its tests).

- [ ] Bring the tests of the prototype, see them fail, bring the code. In addition: the walk ends when the visitor is disabled while the stick is pushed (test).
- [ ] `View3D viewer`: no selection, no dialogs and menus, quality "low" and no shadows, parallel projection, section and hidden roofs without reading or changing the settings of the editor.
- [ ] Commit.

### Task 5: The plan by touch

**Files:** create `app/src/viewer/ViewerPlan.tsx`, `app/src/plan2d/planColors.ts` (`LIGHT`, `DARK`, moved from `PlanView.tsx`), `app/src/viewer/personOnPlan.ts` with test.

**Interfaces – produces:** `<ViewerPlan />`; `putPerson(home, levelId, at, before): CameraPose` and `startPerson(home): CameraPose` (stored visitor, else the middle of the home on its lowest level).

- [ ] Tests: put on a level: eye height above its floor, direction kept; no levels; start without a stored visitor and in an empty home.
- [ ] Implement after the prototype; background images in full size (`docResourceUrl(…, true)`).
- [ ] Commit.

### Task 6: The page of the viewer

**Files:** create `app/src/viewer/{ViewerApp.tsx,viewer.css}`, `app/src/web/{Viewer.tsx,useHomeOfServer.ts}`; modify `web/{WebApp,Editor,StartPage,ServerStatus}.tsx`, `web/session.ts`, `web/device.ts` with test, `i18n/{de,fr,it}.json`.

**Interfaces – produces:** `startSession(home, state, role: "editor" | "viewer" = "editor")`; `useHomeOfServer(home, role)`: session, messages and the way back when the home is gone, shared by both pages; `showsViewer(device, chosen)`, `chosenPage()`, `choosePage(page)` in `device.ts`.

- [ ] Tests: the remembered choice wins over the device, an unknown stored value does not; without a choice as before.
- [ ] Page: a bar with the way back to the list and the name; plan or 3D; levels; Plan / 3D view / Virtual visit. Held across with little height, bar and buttons share one row. Lost connection and new version are told as in the editor. The list of homes offers the other page at its end.
- [ ] Commit.

### Task 7: Documents and checks of the whole stage

- [ ] `CHANGELOG.md`, help (`app/src/help/guide.{en,de}.md`), `docs/ARCHITECTURE.md` 4.1b, `deploy/server/SETUP.md` (phone), spec: section 6.3 as built and section 16 "Results of stage 3".
- [ ] In Edge with a touch screen imitated (upright and across), reference home, server package: every gesture, change in an editor seen on the phone, sleep with an unloaded home, server restart, home deleted; transferred bytes and requests of the first and second load before and after.
- [ ] `scripts/check.ps1`, `scripts/check-linux.ps1`, editor and Windows app: a short tour.
- [ ] Review of the whole branch by a fresh reviewer, fixes with a failing test first.
