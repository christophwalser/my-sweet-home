// @vitest-environment jsdom
import { act, createElement } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { useUi } from "../ui/uiStore";
import NotesField from "./NotesField";

let root: Root;
const saved = vi.fn();

beforeEach(() => {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  saved.mockClear();
  root = createRoot(document.body.appendChild(document.createElement("div")));
});
afterEach(async () => {
  await act(async () => root.unmount());
  document.body.replaceChildren();
});

const show = (id: string, value: string) =>
  act(async () =>
    root.render(
      createElement(NotesField, { key: id, id, value, onCommit: (n: string) => saved(id, n) }),
    ),
  );
const area = () => document.querySelector("textarea") as HTMLTextAreaElement;
const type = (text: string) =>
  act(async () => {
    area().focus();
    const set = Object.getOwnPropertyDescriptor(HTMLTextAreaElement.prototype, "value")?.set;
    set?.call(area(), text);
    area().dispatchEvent(new Event("input", { bubbles: true }));
  });

test("typed notes are committed once when the field is left", async () => {
  await show("a", "");
  await type("https://a.example/x");
  expect(saved).not.toHaveBeenCalled();
  expect(document.querySelector("a")?.href).toBe("https://a.example/x");
  await act(async () => area().blur());
  await show("b", "");
  expect(saved.mock.calls).toEqual([["a", "https://a.example/x"]]);
});

test("choosing another piece at once keeps the notes on the first one", async () => {
  await show("a", "old");
  await type("new");
  await show("b", "other");
  expect(saved.mock.calls).toEqual([["a", "new"]]);
  expect(area().value).toBe("other");
});

test("Escape takes the typed text back, a change from outside shows", async () => {
  await show("a", "old");
  await type("new");
  await act(async () => {
    area().dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true }));
  });
  expect(area().value).toBe("old");
  await show("a", "undone");
  expect(area().value).toBe("undone");
  expect(saved).not.toHaveBeenCalled();
});

test("the context menu puts the cursor into the field", async () => {
  await show("a", "");
  await act(async () => useUi.getState().setEditingNotes("a"));
  expect(document.activeElement).toBe(area());
  expect(useUi.getState().editingNotes).toBeNull();
});
