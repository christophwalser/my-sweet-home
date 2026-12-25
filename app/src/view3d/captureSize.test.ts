import { expect, test } from "vitest";
import { captureSize } from "./captureSize";

test("an image has the size of the 3D view", () => {
  expect(captureSize(1044, 359)).toEqual({ width: 1044, height: 359 });
});

test("a minimized 3D view still gives an image", () => {
  expect(captureSize(1044, 0)).toEqual({ width: 1200, height: 800 });
  expect(captureSize(0, 0)).toEqual({ width: 1200, height: 800 });
});
