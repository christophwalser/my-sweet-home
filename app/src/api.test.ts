import { expect, test } from "vitest";
import {
  docResourceUrl,
  firstCopyUrl,
  libResourceUrl,
  setDocAddresses,
  setLibraryVersions,
  setResourceBase,
} from "./api";
import { platform } from "./platform";

const base = platform.resourceBase;

test("resources of a home use the address of their content", () => {
  setDocAddresses(3, { "1": "h0123", "a b.png": "h4567" });
  expect(docResourceUrl(3, "1/chair #2.obj")).toBe(`${base}/doc/h0123/1/chair%20%232.obj`);
  expect(docResourceUrl(3, "a b.png")).toBe(`${base}/doc/h4567/a%20b.png`);
  // Not in the home: the number leads to the libraries
  expect(docResourceUrl(3, "2/table.obj")).toBe(`${base}/doc/3/2/table.obj`);
  expect(docResourceUrl(4, "1/chair.obj")).toBe(`${base}/doc/4/1/chair.obj`);
  setDocAddresses(3, undefined);
  expect(docResourceUrl(3, "1/chair.obj")).toBe(`${base}/doc/3/1/chair.obj`);
});

test("equal pictures have one address", () => {
  const groups = { "1": "h1", "2": "h2", "3": "h3" };
  setDocAddresses(3, groups, { "2/oak & ash.png": "1/a b.png" });
  const first = `${base}/doc/h1/1/a%20b.png`;
  expect(docResourceUrl(3, "2/oak & ash.png")).toBe(first);
  expect(docResourceUrl(3, "1/a b.png")).toBe(first);
  // The same picture named by a model file
  expect(firstCopyUrl(`${base}/doc/h2/2/oak%20%26%20ash.png`)).toBe(first);
  expect(firstCopyUrl(`${base}/doc/h2/2/oak & ash.png`)).toBe(first);
  for (const other of [
    `${base}/doc/h2/2/other.png`,
    `${base}/doc/h9/2/oak%20%26%20ash.png`,
    `${base}/lib/0/2/oak%20%26%20ash.png`,
    `${base}/doc/h2/2/100%.png`,
    "blob:abc",
  ]) {
    expect(firstCopyUrl(other)).toBe(other);
  }
  // The desktop app has neither
  setDocAddresses(3, undefined);
  expect(firstCopyUrl(`${base}/doc/3/2/a.png`)).toBe(`${base}/doc/3/2/a.png`);
});

test("resources of a library carry its version", () => {
  setLibraryVersions([{ index: 0, version: "abc" }, { index: 1 }]);
  expect(libResourceUrl(0, "1.png")).toBe(`${base}/lib/0-abc/1.png`);
  expect(libResourceUrl(1, "1.png")).toBe(`${base}/lib/1/1.png`);
});

test("the viewer asks for small pictures, but for the plan in full size", () => {
  setDocAddresses(3, { "1": "h1", "2": "h2" }, { "2/a.png": "1/a.png" });
  setResourceBase("/small");
  expect(docResourceUrl(3, "1/a.png")).toBe("/small/doc/h1/1/a.png");
  expect(firstCopyUrl("/small/doc/h2/2/a.png")).toBe("/small/doc/h1/1/a.png");
  expect(libResourceUrl(1, "1.png")).toBe("/small/lib/1/1.png");
  expect(docResourceUrl(3, "2/a.png", true)).toBe(`${base}/doc/h1/1/a.png`);
  setResourceBase(base);
});
