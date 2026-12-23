// @vitest-environment jsdom
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { setDocAddresses } from "../api";
import { platform } from "../platform";
import { makePiece } from "../testFixtures";
import { clearModelCache, createPieceObject } from "./models";

const OBJ = "mtllib a.mtl\nv 0 0 0\nv 1 0 0\nv 0 1 0\nusemtl wood\nf 1 2 3\n";
const MTL = "newmtl wood\nKd 1 0 0\nmap_Kd wood.jpg\n";

/** What the server answers for the end of an address: a text, a status, or null: no connection */
let answers: Record<string, string | number | null>;
let asked: string[];

const piece = () => {
  const p = makePiece({ id: "a" });
  p.attrs.model = "1/a.obj";
  return p;
};
const load = async (doc: number, ms = 0) => {
  let shown = false;
  createPieceObject(piece(), doc, 0, () => {
    shown = true;
  });
  await vi.advanceTimersByTimeAsync(ms);
  return () => shown;
};

beforeEach(() => {
  vi.useFakeTimers();
  vi.spyOn(platform, "can", "get").mockReturnValue({ ...platform.can, server: true });
  asked = [];
  vi.stubGlobal("fetch", async (url: string) => {
    const file = url.slice(url.lastIndexOf("/") + 1);
    asked.push(file);
    const answer = answers[file];
    if (answer === null) throw new TypeError("Failed to fetch");
    return typeof answer === "string"
      ? new Response(answer)
      : new Response(null, { status: answer });
  });
  setDocAddresses(1, { "1": "h1" });
  setDocAddresses(2, { "1": "h1" });
});
afterEach(() => {
  clearModelCache();
  vi.useRealTimers();
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
});

for (const [what, broken] of [
  ["without a connection", null],
  ["while the server starts", 502],
] as const) {
  test(`furniture that could not be loaded ${what} comes when the server is back`, async () => {
    answers = { "a.obj": broken };
    const shown = await load(1, 500);
    expect(shown()).toBe(false);
    answers = { "a.obj": OBJ, "a.mtl": MTL, "wood.jpg": "picture" };
    await vi.advanceTimersByTimeAsync(60_000);
    expect(shown()).toBe(true);
  });
}

test("materials and pictures are waited for, not left out", async () => {
  answers = { "a.obj": OBJ, "a.mtl": null, "wood.jpg": 502 };
  const shown = await load(1, 500);
  expect(shown()).toBe(false);
  answers["a.mtl"] = MTL;
  await vi.advanceTimersByTimeAsync(10_000);
  expect(shown()).toBe(false);
  answers["wood.jpg"] = "picture";
  await vi.advanceTimersByTimeAsync(60_000);
  expect(shown()).toBe(true);
});

test("after a long time without a server the next load asks again", async () => {
  answers = { "a.obj": null };
  await load(1, 200_000);
  const before = asked.length;
  await vi.advanceTimersByTimeAsync(200_000);
  expect(asked.length).toBe(before);
  answers = { "a.obj": OBJ, "a.mtl": MTL, "wood.jpg": "picture" };
  expect((await load(2, 100))()).toBe(true);
});

test("files that do not exist are not asked for again", async () => {
  answers = { "a.obj": OBJ, "a.mtl": 404 };
  expect((await load(1, 100))()).toBe(true);
  answers = { "a.obj": 404 };
  clearModelCache();
  asked = [];
  expect((await load(1, 60_000))()).toBe(false);
  await load(1, 60_000);
  expect(asked).toEqual(["a.obj"]);
});
