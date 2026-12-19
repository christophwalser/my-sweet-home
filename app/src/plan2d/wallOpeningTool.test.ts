import { describe, expect, it } from "vitest";
import { makeHome, makePiece, makeWall } from "../testFixtures";
import { WALL_OPENING_PROPERTY } from "./stair";
import { DEFAULT_WALL_OPENING_SIZE, wallOpeningParams, wallOpeningSizeOf } from "./wallOpeningTool";

const home = makeHome({ walls: [makeWall("w", [0, 0], [400, 0], { thickness: 20 })] });
const size = { width: 90, elevation: 120, height: 60 };

describe("wallOpeningParams", () => {
  it("places the opening where the wall is clicked", () => {
    expect(wallOpeningParams(home, null, [200, 5], size)).toEqual({
      wall_id: "w",
      offset: 200,
      ...size,
    });
  });

  it("keeps the opening inside the wall near its end", () => {
    expect(wallOpeningParams(home, null, [30, 5], size)?.offset).toBe(45);
    expect(wallOpeningParams(home, null, [395, -5], size)?.offset).toBe(355);
  });

  it("finds no wall far from the click", () => {
    expect(wallOpeningParams(home, null, [200, 100], size)).toBeNull();
  });
});

describe("wallOpeningSizeOf", () => {
  it("takes the size of a selected wall opening", () => {
    const opening = makePiece(
      { id: "o", width: 50, elevation: 80, height: 40 },
      { kind: "DoorOrWindow", properties: [{ name: WALL_OPENING_PROPERTY, value: "{}" }] },
    );
    expect(wallOpeningSizeOf(opening)).toEqual({ width: 50, elevation: 80, height: 40 });
  });

  it("ignores other pieces", () => {
    expect(wallOpeningSizeOf(makePiece({ id: "d" }, { kind: "DoorOrWindow" }))).toBeNull();
    expect(wallOpeningSizeOf(undefined)).toBeNull();
  });

  it("starts with an opening of 90 × 60 cm at 120 cm", () => {
    expect(DEFAULT_WALL_OPENING_SIZE).toEqual(size);
  });
});
