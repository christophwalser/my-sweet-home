# Online Version, Stage 4: Imports and Libraries – Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Models, textures, background images and libraries can be imported and edited in the browser as in the Windows app.

**Architecture:** The dialogs stay as they are and keep working with paths. In the browser a path is relative to the data folder of the server (`tmp/<id>/chair.obj`, `libraries/furniture/My furniture.sh3f`); the hub turns it into a real one before the command runs, by the kind the schema of the command names (`x-msh-path`). The platform module uploads what the user chooses. Commands that do not need the home run beside the open homes.

**Tech Stack:** Rust 2024, axum 0.8, React, TypeScript, Vitest. No new dependencies.

**Spec:** `docs/superpowers/specs/2026-12-20-online-version-design.md`, sections 3, 6.2, 7.4, 7.5 and 8.

## Global Constraints

- The Windows app behaves as before.
- Everything but the chat is English; UI texts through `t()` with entries in de, fr and it.
- Browsers never learn or name a path outside `tmp/` and the known libraries.
- No library files (`.sh3f`, `.sh3t`) and no homes in the repository.

## Review Focus

- A path from a browser that leaves its folder (`tmp/../homes/x.sh3d`, absolute, link): refused.
- A long download or import: other homes and the ping go on. (task 2)
- A model with its materials and textures: all files chosen together end up side by side. (tasks 3, 4)
- The connection is lost or the disk is full during an upload: a clear message, nothing half imported. (task 3)
- A library changed in one browser: all others show it, and pictures under the old address are not mixed up.

### Task 1: Temporary files, history and access (`msh-catalog`, `msh-core`)

- [ ] `folders::temp_dir() -> PathBuf`: `tmp` below the data folder if one is set, else that of the system. Used by the history of libraries, `online_download` and unpacked archives. (`/tmp` of the container is memory.)
- [ ] The history of libraries keeps at most 1 GB, always at least the last step. Test: `the_history_of_large_libraries_is_shorter`.
- [ ] `library_import` puts the file in place in one step (copy, then rename).
- [ ] `access.rs`: `furniture_import`, `texture_import`, `library_*`, `online_*` are `Editor`; `pub fn refused(command, params) -> bool` is true for `online_*` with `source: "feed"`. Test in `tests/remote.rs`.

### Task 2: Beside the homes (`msh-host`)

- [ ] `Host::run`: on a shared host, commands that do not use the home (`needs_no_home(name)`) run on an empty document without the lock of the homes; those that change libraries one after another. Tests: a slow one does not hold up `wall_add`; a home that is not open is still refused; `catalog-changed` is sent.

### Task 3: Paths, uploads, preview (`msh-server`)

- [ ] `CommandSpec::paths() -> Vec<(&str, &str)>` (name, kind). `Hub::execute` replaces `library` and `input` paths, refuses `output`. Tests for every way out of the folder.
- [ ] `PUT /api/uploads/{name}?with={id}` → `{"path": "tmp/<id>/<name>"}`; without `with` a new folder. Not compressed, limit as for homes, a broken upload leaves no file.
- [ ] `POST /api/stage {path}` → the staged model, served at `/res/stage/{id}/…`.
- [ ] `Folders::clean` leaves the history of libraries alone; the start of the server deletes it.

### Task 4: The browser (`app/src`)

- [ ] `Platform.can.imports` (both), `can.files` stays for what writes files. `storeFiles(files: { name: string; data: Blob }[]): Promise<string[]>` replaces `tempFile`: all files side by side in a new temporary folder.
- [ ] `platform/web.ts`: `openFile(s)` with an `<input type="file">`; `OpenFileOptions.related` lets the user choose the files that belong to a model together, `local` skips the upload for files only the page reads. `read_file` gives the chosen files back.
- [ ] "Uploading…" while an upload runs (`web/uploads.ts`, shown by `ServerStatus` and above dialogs).
- [ ] Commands, catalog, properties, preferences: `imports` instead of `files`; no feeds without `files`.
- [ ] Tests: `web/uploads.test.ts`, `platform/web.test.ts`, menus in `ui/webCommands.test.ts`.

### Task 5: Documents and checks

- [ ] `CHANGELOG.md`, help (en, de), `docs/ARCHITECTURE.md`, `deploy/server/SETUP.md`, results in the spec.
- [ ] Edge against a real server: every way of importing, two browsers, limits. `scripts/check.ps1`, `scripts/check-linux.ps1`.
- [ ] Review of the whole branch, fixes, local commits. No push without the user's word.
