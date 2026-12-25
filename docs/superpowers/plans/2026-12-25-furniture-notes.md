# Furniture Notes Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Free-text notes with clickable links on placed furniture.

**Architecture:** The notes are the piece property `mySweetHome.notes`, set by `furniture_update`. The
frontend reads the property, edits it in its own field and draws a mark in the plan of the editor only.

**Tech Stack:** Rust (msh-core), React/TypeScript, `tauri-plugin-opener`.

**Spec:** docs/superpowers/specs/2026-12-25-furniture-notes-design.md

## Global Constraints

- English in code and docs, UI strings through `t()`, German in `de.json`.
- Links: `http` and `https` only.

## Review Focus

- Text typed, then another piece clicked at once: the note is kept, on the first piece, as one undo step.
- Line breaks, quotes, umlauts and pasted control characters survive saving and opening.
- An address followed by punctuation or in parentheses opens without them.
- Notes of only blanks count as none: no mark.
- A very long address does not widen the properties.

### Task 1: Command

**Files:** `crates/msh-core/src/commands/{furniture,home}.rs`; tests in `crates/msh-core/tests/cmd_furniture.rs`

**Produces:** `pub const NOTES_PROPERTY: &str = "mySweetHome.notes"`, parameter `notes: Option<String>`

- [ ] Failing tests: set, undo/redo, save and reopen, clear; kept by `furniture_replace` and `edit_duplicate`;
      refused for a stair; returned by `home_describe`
- [ ] Implement, run `cargo test -p msh-core --test cmd_furniture`, commit

### Task 2: Field with links

**Files:** `app/src/notes.ts` (+ test), `app/src/panels/NotesField.tsx` (+ test), `PropertiesPanel.tsx`, `App.css`,
`app/src-tauri` (plugin and capability)

**Produces:** `notesOf(piece: Piece): string`, `noteLinks(text: string): { url: string; label: string }[]`

- [ ] Failing tests for `noteLinks` and for the commit of the field on blur and unmount
- [ ] Implement, run Vitest, commit

### Task 3: Mark and context menu

**Files:** `app/src/plan2d/noteMark.ts` (+ test), `drawPlan.ts` (option `notes`), `PlanView.tsx`, `uiStore.ts`

**Produces:** `noteMarkAt(piece: Piece, size: number): Pt | null` (plan coordinates of the mark's center)

- [ ] Failing test for `noteMarkAt`; implement; the menu entry shows the properties and focuses the field
- [ ] Translations, guide (en, de), `docs/ARCHITECTURE.md`, `CHANGELOG.md`; `scripts/check.ps1`; try it in the app
