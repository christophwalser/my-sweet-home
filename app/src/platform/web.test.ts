import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { startSession, useSession } from "../web/session";
import { web } from "./web";

/** The connection as the server sees it. */
class FakeSocket {
  static last: FakeSocket;
  sent: string[] = [];
  onmessage: ((e: { data: string }) => void) | null = null;
  onclose: (() => void) | null = null;
  constructor(readonly url: string) {
    FakeSocket.last = this;
  }
  send(text: string): void {
    this.sent.push(text);
  }
  close(): void {}
  receive(message: unknown): void {
    this.onmessage?.({ data: JSON.stringify(message) });
  }
}

let end = () => {};
beforeEach(() => {
  vi.stubGlobal("window", { ...globalThis, addEventListener() {}, removeEventListener() {} });
  vi.stubGlobal("location", { origin: "https://homes.test" });
  Object.assign(window, { location });
  vi.stubGlobal("document", { hidden: false, addEventListener() {}, removeEventListener() {} });
  vi.stubGlobal("WebSocket", FakeSocket);
});
afterEach(() => {
  end();
  vi.unstubAllGlobals();
});

async function connected(): Promise<void> {
  end = startSession("Haus", () => ({ id: 7, seq: 3 }), "editor");
  // The page has this state of the home already after the first connection
  const hello = { client: "c", server: "s", build: "b", version: "1", home: "Haus", catalog: 0 };
  vi.stubGlobal("fetch", async () => new Response(JSON.stringify({ id: 7, seq: 3 })));
  FakeSocket.last.receive({ hello: { ...hello, id: 7, seq: 3 } });
  await vi.waitFor(() => expect(useSession.getState().connection).toBe("online"));
}

test("the answer to a question goes to the server", async () => {
  await connected();
  const answer = { requestId: 4, data: "data:image/png;base64,AAAA", error: null };
  const done = web.invoke("capture_result", answer);
  await vi.waitFor(() => expect(FakeSocket.last.sent).toHaveLength(1));
  const sent = JSON.parse(FakeSocket.last.sent[0]);
  expect(sent.answer).toEqual(answer);
  FakeSocket.last.receive({ id: sent.id, ok: null });
  await done;
});

test("an answer that is lost with the connection is no error", async () => {
  await connected();
  FakeSocket.last.onclose?.();
  expect(useSession.getState().connection).toBe("lost");
  await web.invoke("capture_result", { requestId: 4, data: null, error: "x" });
});

test("the page knows whether it may edit", () => {
  end = startSession("Haus", () => null, "viewer");
  expect(web.role()).toBe("viewer");
});
