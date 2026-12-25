import { afterEach, beforeEach, expect, test, vi } from "vitest";
import type { OpenedHome } from "../model";
import { Connection, type ConnectionState, type Hello, LOST, type Socket } from "./connection";

/** The server's side of one connection. */
class FakeSocket implements Socket {
  sent: { id: number; ping?: boolean; execute?: { command: string; params: unknown } }[] = [];
  closed = false;
  onmessage: Socket["onmessage"] = null;
  onclose: Socket["onclose"] = null;
  constructor(readonly home: string) {}
  send(text: string): void {
    this.sent.push(JSON.parse(text));
  }
  close(): void {
    this.closed = true;
  }
  receive(message: unknown): void {
    this.onmessage?.({ data: JSON.stringify(message) } as MessageEvent);
  }
  hello(hello: Partial<Hello> = {}): void {
    const state = { client: "c1", server: "s1", build: "b1", version: "1", home: this.home };
    this.receive({ hello: { ...state, id: 7, seq: 3, catalog: 0, ...hello } });
  }
  break(): void {
    this.onclose?.({} as CloseEvent);
  }
}

/** Lets promises that are done already go on. */
const settle = () => vi.advanceTimersByTimeAsync(0);
const latest = <T>(list: T[]) => list[list.length - 1];
const homeAt = (id: number, seq: number) => ({ id, seq }) as OpenedHome;

function setUp() {
  const sockets: FakeSocket[] = [];
  const states: ConnectionState[] = [];
  const events: [string, unknown][] = [];
  const hellos: Hello[] = [];
  const loads: { name: string; done: (home: OpenedHome) => void; fail: (e: unknown) => void }[] =
    [];
  let page: { id: number; seq: number } | null = null;
  const connection = new Connection("Haus", {
    open: (name) => {
      const socket = new FakeSocket(name);
      sockets.push(socket);
      return socket;
    },
    load: (name) => new Promise((done, fail) => loads.push({ name, done, fail })),
    state: () => page,
    onHello: (hello) => hellos.push(hello),
    onState: (state) => states.push(state),
    onEvent: (event, payload) => {
      events.push([event, payload]);
      if (event === "home-changed") page = payload as { id: number; seq: number };
    },
  });
  const last = () => sockets[sockets.length - 1];
  /** Connected with the whole home. */
  const online = async () => {
    last().hello();
    loads[loads.length - 1].done(homeAt(7, 3));
    await settle();
  };
  return { connection, sockets, states, events, hellos, loads, last, online };
}

beforeEach(() => void vi.useFakeTimers());
afterEach(() => void vi.useRealTimers());

test("the whole home is loaded at first", async () => {
  const s = setUp();
  expect(s.states).toEqual(["connecting"]);
  await s.online();
  expect(s.loads.map((l) => l.name)).toEqual(["Haus"]);
  expect(s.events).toEqual([["home-changed", homeAt(7, 3)]]);
  expect(s.states).toEqual(["connecting", "online"]);
  expect(s.hellos[0].client).toBe("c1");
});

test("a call gets its own answer", async () => {
  const s = setUp();
  await s.online();
  const a = s.connection.execute("wall_get", { id: "a" });
  const b = s.connection.execute("wall_get", { id: "b" });
  const [first, second] = s.last().sent;
  expect(first.execute).toEqual({ command: "wall_get", params: { id: "a" } });
  s.last().receive({ id: second.id, ok: "B" });
  s.last().receive({ id: first.id, error: "unknown wall 'a'" });
  await expect(b).resolves.toBe("B");
  await expect(a).rejects.toBe("unknown wall 'a'");
});

test("calls fail at once while the connection is lost", async () => {
  const s = setUp();
  await expect(s.connection.execute("edit_undo", {})).rejects.toBe(LOST);
  await s.online();
  s.last().break();
  await expect(s.connection.execute("edit_undo", {})).rejects.toBe(LOST);
  expect(s.sockets[0].sent).toEqual([]);
});

test("waiting calls fail when the connection breaks", async () => {
  const s = setUp();
  await s.online();
  const call = s.connection.execute("edit_undo", {});
  s.last().break();
  await expect(call).rejects.toBe(LOST);
  expect(s.states).toEqual(["connecting", "online", "lost"]);
});

test("it reconnects with growing pauses", async () => {
  const s = setUp();
  await s.online();
  for (const pause of [500, 1000, 2000, 5000, 5000]) {
    const before = s.sockets.length;
    s.last().break();
    await vi.advanceTimersByTimeAsync(pause - 1);
    expect(s.sockets.length).toBe(before);
    await vi.advanceTimersByTimeAsync(1);
    expect(s.sockets.length).toBe(before + 1);
  }
  // It says "lost" once, not with each attempt; after a success the pauses start again
  expect(s.states).toEqual(["connecting", "online", "lost"]);
  s.last().hello();
  expect(s.states).toEqual(["connecting", "online", "lost", "online"]);
  s.last().break();
  await vi.advanceTimersByTimeAsync(500);
  expect(s.sockets.length).toBe(7);
});

test("asking to retry connects at once", async () => {
  const s = setUp();
  await s.online();
  s.last().break();
  s.connection.retry();
  expect(s.sockets.length).toBe(2);
  // The planned attempt does not come on top
  await vi.advanceTimersByTimeAsync(600);
  expect(s.sockets.length).toBe(2);
});

test("the same state after reconnecting loads nothing", async () => {
  const s = setUp();
  await s.online();
  s.last().break();
  await vi.advanceTimersByTimeAsync(500);
  s.last().hello({ client: "c2" });
  expect(s.loads.length).toBe(1);
  expect(latest(s.states)).toBe("online");
});

test.each([
  ["another server", { server: "s2" }],
  ["another home", { id: 8 }],
  ["another state", { seq: 4 }],
])("%s after reconnecting loads the whole home", async (_name, hello) => {
  const s = setUp();
  await s.online();
  s.last().break();
  await vi.advanceTimersByTimeAsync(500);
  s.last().hello(hello);
  expect(s.loads.length).toBe(2);
  expect(latest(s.states)).toBe("lost");
  s.loads[1].done(homeAt(9, 1));
  await settle();
  expect(latest(s.events)).toEqual(["home-changed", homeAt(9, 1)]);
  expect(latest(s.states)).toBe("online");
});

test("an update during loading is not lost", async () => {
  const s = setUp();
  s.last().hello();
  s.last().receive({ event: "home-changed", payload: { id: 7, seq: 4, base: 3 } });
  expect(s.events).toEqual([]);
  s.loads[0].done(homeAt(7, 3));
  await settle();
  expect(s.events.map(([, p]) => (p as { seq: number }).seq)).toEqual([3, 4]);
});

test("what an old connection still loads is ignored", async () => {
  const s = setUp();
  s.last().hello();
  s.last().break();
  await vi.advanceTimersByTimeAsync(500);
  s.loads[0].done(homeAt(7, 3));
  await settle();
  expect(s.events).toEqual([]);
  expect(s.states).toEqual(["connecting", "lost"]);
});

test("a home that cannot be loaded is tried again", async () => {
  const s = setUp();
  s.last().hello();
  s.loads[0].fail(new Error("no answer"));
  await vi.advanceTimersByTimeAsync(500);
  expect(s.sockets[0].closed).toBe(true);
  expect(s.sockets.length).toBe(2);
});

test("a server that does not say hello is tried again", async () => {
  const s = setUp();
  await vi.advanceTimersByTimeAsync(21_000);
  expect(s.sockets[0].closed).toBe(true);
  expect(s.sockets.length).toBe(2);
});

test("an unanswered ping ends the connection", async () => {
  const s = setUp();
  await s.online();
  await vi.advanceTimersByTimeAsync(30_000);
  const ping = s.last().sent[0];
  expect(ping.ping).toBe(true);
  s.last().receive({ id: ping.id, ok: null });
  await vi.advanceTimersByTimeAsync(10_000);
  expect(latest(s.states)).toBe("online");
  // Coming back to the page asks at once
  s.connection.retry();
  expect(s.last().sent.length).toBe(2);
  await vi.advanceTimersByTimeAsync(9_100);
  expect(latest(s.states)).toBe("lost");
  expect(s.sockets[0].closed).toBe(true);
});

test("a renamed home reconnects under its new name", async () => {
  const s = setUp();
  await s.online();
  s.connection.rename("Neu");
  s.last().break();
  await vi.advanceTimersByTimeAsync(500);
  expect(s.last().home).toBe("Neu");
});

test("a closed connection stays closed", async () => {
  const s = setUp();
  await s.online();
  s.connection.close();
  s.last().break();
  s.connection.retry();
  await vi.advanceTimersByTimeAsync(60_000);
  expect(s.sockets.length).toBe(1);
  expect(s.sockets[0].closed).toBe(true);
  await expect(s.connection.execute("edit_undo", {})).rejects.toBe(LOST);
});

test("libraries that changed meanwhile are loaded again", async () => {
  const s = setUp();
  await s.online();
  const catalogs = () => s.events.filter(([event]) => event === "catalog-changed").length;
  const again = async (hello: Partial<Hello>) => {
    s.last().break();
    await vi.advanceTimersByTimeAsync(500);
    s.last().hello(hello);
    await settle();
  };
  await again({});
  expect(catalogs()).toBe(0);
  await again({ catalog: 1 });
  expect(catalogs()).toBe(1);
  await again({ catalog: 1 });
  expect(catalogs()).toBe(1);
});
