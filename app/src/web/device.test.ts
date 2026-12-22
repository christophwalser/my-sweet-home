import { expect, test } from "vitest";
import { isPhone } from "./device";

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
