import { expect, test } from "vitest";
import { DEFAULT_PREFERENCES } from "../preferences";
import { makePiece } from "../testFixtures";
import { noteMarkAt } from "./noteMark";

const at = (attrs: Parameters<typeof makePiece>[0], size = 10) =>
  noteMarkAt(makePiece({ x: 200, y: 100, width: 60, depth: 80, ...attrs }), size);

test("the mark lies inside the top right corner", () => {
  // The corner is 50 cm from the middle, the mark 8 cm further in
  const p = at({});
  expect(p?.[0]).toBeCloseTo(200 + 30 * 0.84);
  expect(p?.[1]).toBeCloseTo(100 - 40 * 0.84);
});

test("a turned piece has it at the top right too", () => {
  const p = at({ angle: Math.PI / 2 });
  expect(p?.[0]).toBeCloseTo(200 + 40 * 0.84);
  expect(p?.[1]).toBeCloseTo(100 - 30 * 0.84);
});

test("a piece smaller than the mark has none, a thin one keeps it near its middle", () => {
  expect(at({ width: 5, depth: 8 })).toBeNull();
  expect(at({ width: 12, depth: 0 })).toEqual([200, 100]);
});

test("marks are off until the user turns them on", () => {
  expect(DEFAULT_PREFERENCES.noteMarks).toBe(false);
});
