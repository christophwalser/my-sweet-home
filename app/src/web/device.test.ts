import { afterEach, expect, test, vi } from "vitest";
import { choosePage, chosenPage, isPhone, showsViewer } from "./device";

test("small and touch-only screens are phones", () => {
  // A phone upright and across: the short side is the same
  expect(isPhone({ shortSide: 412, finePointer: false })).toBe(true);
  expect(isPhone({ shortSide: 412, finePointer: true })).toBe(true);
  // A tablet without a mouse
  expect(isPhone({ shortSide: 800, finePointer: false })).toBe(true);
  // A laptop, also one with a touchscreen
  expect(isPhone({ shortSide: 900, finePointer: true })).toBe(false);
});

test("the pointer decides while the size of the screen is not known", () => {
  expect(isPhone({ shortSide: 0, finePointer: true })).toBe(false);
  expect(isPhone({ shortSide: 0, finePointer: false })).toBe(true);
});

const phone = { shortSide: 412, finePointer: false };
const laptop = { shortSide: 900, finePointer: true };

test("phones get the viewer, laptops the editor, unless the other one was chosen", () => {
  expect(showsViewer(phone, null)).toBe(true);
  expect(showsViewer(laptop, null)).toBe(false);
  expect(showsViewer(phone, "editor")).toBe(false);
  expect(showsViewer(laptop, "viewer")).toBe(true);
});

afterEach(() => vi.unstubAllGlobals());

test("the choice is remembered on the device", () => {
  const kept = new Map<string, string>();
  vi.stubGlobal("localStorage", {
    getItem: (key: string) => kept.get(key) ?? null,
    setItem: (key: string, value: string) => kept.set(key, value),
  });
  expect(chosenPage()).toBeNull();
  choosePage("viewer");
  expect(chosenPage()).toBe("viewer");
  choosePage("editor");
  expect(chosenPage()).toBe("editor");
  for (const key of kept.keys()) kept.set(key, "something else");
  expect(chosenPage()).toBeNull();
});

test("a browser that keeps nothing shows the page of the device", () => {
  const refuse = () => {
    throw new Error("refused");
  };
  vi.stubGlobal("localStorage", { getItem: refuse, setItem: refuse });
  choosePage("editor");
  expect(chosenPage()).toBeNull();
});
