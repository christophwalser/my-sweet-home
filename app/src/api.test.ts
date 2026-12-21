import { expect, test } from "vitest";
import { docResourceUrl, libResourceUrl, setDocAddresses, setLibraryVersions } from "./api";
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

test("resources of a library carry its version", () => {
  setLibraryVersions([{ index: 0, version: "abc" }, { index: 1 }]);
  expect(libResourceUrl(0, "1.png")).toBe(`${base}/lib/0-abc/1.png`);
  expect(libResourceUrl(1, "1.png")).toBe(`${base}/lib/1/1.png`);
});
