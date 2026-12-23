import * as THREE from "three";
import { afterEach, describe, expect, it, vi } from "vitest";
import { platform } from "../platform";
import { boxProjectedUvs, cachedTexture, texturePending } from "./textures";

/** UV of vertex `i` of a geometry. */
const uvAt = (g: THREE.BufferGeometry, i: number) => {
  const uv = g.getAttribute("uv");
  return [uv.getX(i), uv.getY(i)];
};

describe("boxProjectedUvs", () => {
  it("maps front faces to x and height in centimeters of the piece", () => {
    // A door leaf 1 × 2 model units, scaled to 80 × 200 cm
    const plane = new THREE.PlaneGeometry(1, 2);
    const g = boxProjectedUvs(plane, new THREE.Matrix4().makeScale(80, 100, 1));
    expect(g.getAttribute("uv").count).toBe(g.getAttribute("position").count);
    const pos = g.getAttribute("position");
    for (let i = 0; i < pos.count; i++) {
      const [u, v] = uvAt(g, i);
      expect(u).toBeCloseTo(pos.getX(i) * 80);
      expect(v).toBeCloseTo(pos.getY(i) * 100);
    }
  });

  it("uses depth and height on the sides and x and depth on top", () => {
    const box = new THREE.BoxGeometry(2, 4, 6);
    const g = boxProjectedUvs(box, new THREE.Matrix4());
    const pos = g.getAttribute("position");
    const normal = g.getAttribute("normal");
    for (let i = 0; i < pos.count; i++) {
      const [u, v] = uvAt(g, i);
      if (Math.abs(normal.getX(i)) > 0.5) {
        expect([u, v]).toEqual([pos.getZ(i), pos.getY(i)]);
      } else if (Math.abs(normal.getY(i)) > 0.5) {
        expect([u, v]).toEqual([pos.getX(i), pos.getZ(i)]);
      } else {
        expect([u, v]).toEqual([pos.getX(i), pos.getY(i)]);
      }
    }
  });

  it("leaves the shared geometry of the model unchanged", () => {
    const plane = new THREE.PlaneGeometry(1, 1);
    plane.deleteAttribute("uv");
    const g = boxProjectedUvs(plane, new THREE.Matrix4());
    expect(g).not.toBe(plane);
    expect(plane.getAttribute("uv")).toBeUndefined();
  });
});

describe("cachedTexture", () => {
  it("gives each call its own texture and marks it loading until the image is there", () => {
    const a = cachedTexture("http://localhost/missing-a.png");
    const b = cachedTexture("http://localhost/missing-a.png");
    expect(a).not.toBe(b);
    expect(texturePending(a)).toBe(true);
    expect(texturePending(new THREE.Texture())).toBe(false);
  });

  it("frees the placeholder's GPU memory when the image arrives", async () => {
    const image = { width: 64, height: 32 };
    const spy = vi
      .spyOn(THREE.ImageLoader.prototype, "loadAsync")
      .mockResolvedValue(image as unknown as HTMLImageElement);
    let loaded = false;
    const tex = cachedTexture("http://localhost/loaded-b.png", () => {
      loaded = true;
    });
    let disposed = false;
    tex.addEventListener("dispose", () => {
      disposed = true;
    });
    await vi.waitFor(() => expect(loaded).toBe(true));
    expect(disposed).toBe(true);
    expect(tex.image).toBe(image);
    await vi.waitFor(() => expect(texturePending(tex)).toBe(false));
    spy.mockRestore();
  });
});

describe("a picture that could not be loaded", () => {
  const pixels = { width: 4, height: 4 };
  const answer = (server: boolean, status: number | null) => {
    vi.useFakeTimers();
    vi.spyOn(platform, "can", "get").mockReturnValue({ ...platform.can, server });
    const load = vi
      .spyOn(THREE.ImageLoader.prototype, "loadAsync")
      .mockRejectedValueOnce(new Error("error event"))
      .mockResolvedValue(pixels as never);
    const fetched = vi.fn(async () => {
      if (status === null && fetched.mock.calls.length < 3) throw new TypeError("no connection");
      return new Response(null, { status: status ?? 200 });
    });
    vi.stubGlobal("fetch", fetched);
    return { load, fetched };
  };
  afterEach(() => {
    vi.useRealTimers();
    vi.unstubAllGlobals();
    vi.restoreAllMocks();
  });

  it("comes when the connection to the server is back", async () => {
    answer(true, null);
    const shown = vi.fn();
    const tex = cachedTexture("lost.jpg", shown);
    await vi.advanceTimersByTimeAsync(60_000);
    expect(shown).toHaveBeenCalled();
    expect(tex.image).toBe(pixels);
  });

  it("is not asked for again if it does not exist", async () => {
    const { load } = answer(true, 404);
    const tex = cachedTexture("none.jpg");
    await vi.advanceTimersByTimeAsync(60_000);
    expect(load).toHaveBeenCalledTimes(1);
    expect(texturePending(tex)).toBe(false);
  });

  it("is not asked for again in the desktop app", async () => {
    const { load, fetched } = answer(false, 200);
    cachedTexture("desktop.jpg");
    await vi.advanceTimersByTimeAsync(60_000);
    expect(load).toHaveBeenCalledTimes(1);
    expect(fetched).not.toHaveBeenCalled();
  });
});
