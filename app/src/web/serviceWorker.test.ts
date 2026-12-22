import { expect, test, vi } from "vitest";
import source from "../../public/sw.js?raw";

type Handler = (event: Record<string, unknown>) => void;

/** Runs the worker (public/sw.js) with an imitated browser around it. */
async function worker(network: (url: string) => Promise<Response>) {
  const handlers = new Map<string, Handler>();
  const kept = new Map<string, Map<string, Response>>([["old", new Map()]]);
  const open = async (name: string) => {
    const files = kept.get(name) ?? new Map<string, Response>();
    kept.set(name, files);
    return {
      add: async (request: Request) => {
        files.set(new URL(request.url).pathname, await network(request.url));
      },
    };
  };
  const caches = {
    open,
    keys: async () => [...kept.keys()],
    delete: async (name: string) => kept.delete(name),
    match: async (path: string) => [...kept.values()].flatMap((f) => f.get(path) ?? [])[0],
  };
  const self = {
    addEventListener: (type: string, handler: Handler) => handlers.set(type, handler),
    skipWaiting: vi.fn(),
    clients: { claim: vi.fn() },
  };
  const fetch = (request: { url: string }) => network(request.url);
  const AtHome = class extends Request {
    constructor(path: string, init?: RequestInit) {
      super(new URL(path, "https://home.test"), init);
    }
  };
  new Function("self", "caches", "fetch", "Request", source)(self, caches, fetch, AtHome);

  /** Sends an event; the answer, or undefined if the worker leaves the request alone. */
  const send = async (type: string, event: Record<string, unknown> = {}) => {
    let answer: unknown;
    const take = (promise: unknown) => {
      answer = promise;
    };
    handlers.get(type)?.({ ...event, waitUntil: take, respondWith: take });
    return (await answer) as Response | undefined;
  };
  await send("install");
  await send("activate");
  return { kept, get: (mode: string, url: string) => send("fetch", { request: { mode, url } }) };
}

const up = async (url: string) => new Response(`from the server: ${new URL(url).pathname}`);
const page = "https://home.test/home/Haus";

test("a page that loads is passed through", async () => {
  const { get } = await worker(up);
  expect(await (await get("navigate", page))?.text()).toBe("from the server: /home/Haus");
});

test("without the server the offline page is shown", async () => {
  const network = vi.fn(up);
  const { get } = await worker(network);
  network.mockRejectedValue(new TypeError("Failed to fetch"));
  expect(await (await get("navigate", page))?.text()).toBe("from the server: /offline.html");
});

test("a proxy that does not reach the server gives the offline page too", async () => {
  const network = vi.fn(up);
  const { get } = await worker(network);
  network.mockResolvedValue(new Response("Bad Gateway", { status: 502 }));
  expect(await (await get("navigate", page))?.text()).toBe("from the server: /offline.html");
});

test("other requests are left alone", async () => {
  const { get } = await worker(up);
  expect(await get("cors", "https://home.test/api/homes")).toBeUndefined();
  expect(await get("no-cors", "https://home.test/res/lib/0-1/x")).toBeUndefined();
});

test("a download never becomes the offline page", async () => {
  const { get } = await worker(up);
  expect(await get("navigate", "https://home.test/api/homes/Haus/file")).toBeUndefined();
});

test("nothing but the offline page is kept", async () => {
  const { get, kept } = await worker(up);
  await get("navigate", page);
  expect([...kept.keys()]).toHaveLength(1);
  expect([...kept.values()].flatMap((files) => [...files.keys()])).toEqual(["/offline.html"]);
});
