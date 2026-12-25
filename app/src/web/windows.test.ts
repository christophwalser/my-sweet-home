import { afterEach, beforeEach, expect, test, vi } from "vitest";

const ORIGIN = "https://homes.test";
const OPTIONS = { url: "index.html#view3d", title: "", minWidth: 1, minHeight: 1 };
const SIZE = { ...OPTIONS, width: 960, height: 680 };

/** Another window as a page sees it. */
const fakeWindow = (pathname = "/home/Haus") => ({
  closed: false,
  location: { pathname },
  postMessage: vi.fn(),
  focus: vi.fn(),
  close: vi.fn(),
});

/** What the channel between all pages carries. */
let asked: (() => void)[] = [];
class FakeChannel {
  set onmessage(handler: () => void) {
    asked.push(handler);
  }
  postMessage(): void {
    for (const handler of asked) handler();
  }
  close(): void {}
}

/** Loads the module as the editor, or as the 3D window of `opener`. */
async function page(opener: object | null = null, hash = opener ? "#view3d" : "") {
  vi.resetModules();
  let hear = (_: unknown) => {};
  const location = { origin: ORIGIN, pathname: "/home/Haus", hash };
  const own = {
    location,
    open: vi.fn(),
    close: vi.fn(),
    addEventListener: (_: string, handler: typeof hear) => {
      hear = handler;
    },
  };
  vi.stubGlobal("location", location);
  vi.stubGlobal("opener", opener);
  vi.stubGlobal("window", own);
  const windows = await import("./windows");
  const message = (source: unknown, msh: string, payload?: unknown, origin = ORIGIN) =>
    hear({ source, origin, data: { msh, payload } });
  return { windows, own, message };
}

beforeEach(() => {
  asked = [];
  vi.useFakeTimers();
  vi.stubGlobal("BroadcastChannel", FakeChannel);
  const stored = new Map<string, string>();
  vi.stubGlobal("localStorage", {
    getItem: (k: string) => stored.get(k) ?? null,
    setItem: (k: string, v: string) => stored.set(k, v),
  });
});
afterEach(() => {
  vi.useRealTimers();
  vi.unstubAllGlobals();
});

test("the 3D window opens at the address of the home", async () => {
  const { windows, own } = await page();
  const win = fakeWindow();
  own.open.mockReturnValue(win);
  windows.openPartner(SIZE);
  expect(own.open).toHaveBeenCalledWith(
    "/home/Haus#view3d",
    "_blank",
    "popup,width=960,height=680",
  );
  windows.sendToPartner("ui-state", { a: 1 });
  expect(win.postMessage).toHaveBeenCalledWith({ msh: "ui-state", payload: { a: 1 } }, ORIGIN);
});

test("it opens again where it was", async () => {
  const { windows, own } = await page();
  localStorage.setItem(
    "msh.view3dWindow",
    JSON.stringify({ left: -1200, top: 5, width: 800.4, height: 600, x: "bad" }),
  );
  own.open.mockReturnValue(fakeWindow());
  windows.openPartner(SIZE);
  expect(own.open.mock.calls[0][2]).toBe("popup,width=800,height=600,left=-1200,top=5");
});

test("a blocked window is an error", async () => {
  const { windows, own } = await page();
  own.open.mockReturnValue(null);
  expect(() => windows.openPartner(SIZE)).toThrow(windows.BLOCKED);
});

test("only the partner of the own origin is heard", async () => {
  const editor = fakeWindow();
  const { windows, message } = await page(editor);
  const heard = vi.fn();
  windows.onPartnerEvent("ui-state", heard);
  message(fakeWindow(), "ui-state", 1);
  message(editor, "ui-state", 2, "https://other.test");
  expect(heard).not.toHaveBeenCalled();
  message(editor, "ui-state", 3);
  expect(heard).toHaveBeenCalledExactlyOnceWith(3);
});

test("a 3D window answers the editor that was loaded again", async () => {
  const editor = fakeWindow();
  const { windows } = await page(editor);
  windows.onPartnerEvent("x", () => {});
  editor.postMessage.mockClear();
  new FakeChannel().postMessage();
  expect(editor.postMessage).toHaveBeenCalledWith({ msh: "here", payload: undefined }, ORIGIN);
});

test("an editor that was loaded again finds its 3D window", async () => {
  const { windows, message } = await page();
  const win = fakeWindow();
  asked.push(() => message(win, "here"));
  const found = await windows.findPartner();
  await found?.focus();
  expect(win.focus).toHaveBeenCalled();
});

test("an editor without a 3D window looks for it once only", async () => {
  const { windows } = await page();
  const first = windows.findPartner();
  await vi.advanceTimersByTimeAsync(2000);
  expect(await first).toBeNull();
  // Without another pause: the browser opens windows right after a click only
  expect(await windows.findPartner()).toBeNull();
});

test("the end of the 3D window is told once", async () => {
  const { windows, own } = await page();
  const win = fakeWindow();
  own.open.mockReturnValue(win);
  const closed = vi.fn();
  windows.openPartner(SIZE).onClosed(closed);
  vi.advanceTimersByTime(5000);
  expect(closed).not.toHaveBeenCalled();
  win.closed = true;
  vi.advanceTimersByTime(5000);
  expect(closed).toHaveBeenCalledOnce();
  expect(await windows.findPartner()).toBeNull();
});

test("the partner's name at the server is known", async () => {
  const editor = Object.assign(fakeWindow(), { mshClient: "e" });
  const { windows } = await page(editor);
  expect(windows.partnerClient()).toBe("e");
  editor.closed = true;
  expect(windows.partnerClient()).toBeNull();
});

test("an answer goes back the way the question came", async () => {
  const editor = fakeWindow();
  const { windows, message } = await page(editor);
  const heard = vi.fn();
  windows.onPartnerEvent("capture-3d", heard);
  message(editor, "question", { event: "capture-3d", payload: { requestId: 4 } });
  expect(heard).toHaveBeenCalledWith({ requestId: 4 });
  const answer = { requestId: 4, data: "png" };
  expect(windows.answerThroughPartner({ requestId: 5 })).toBe(false);
  expect(windows.answerThroughPartner(answer)).toBe(true);
  expect(editor.postMessage).toHaveBeenLastCalledWith({ msh: "answer", payload: answer }, ORIGIN);
  expect(windows.answerThroughPartner(answer)).toBe(false);
});

test("the 3D window closes with its editor", async () => {
  const editor = fakeWindow();
  const { windows, own } = await page(editor);
  windows.closeWithEditor();
  vi.advanceTimersByTime(10_000);
  expect(own.close).not.toHaveBeenCalled();
  editor.closed = true;
  vi.advanceTimersByTime(500);
  expect(own.close).toHaveBeenCalled();
});

test("it closes when the editor shows another page, but not while a new name arrives", async () => {
  const editor = fakeWindow();
  const { windows, own } = await page(editor);
  windows.closeWithEditor();
  editor.location.pathname = "/home/Neu";
  vi.advanceTimersByTime(1500);
  own.location.pathname = "/home/Neu";
  vi.advanceTimersByTime(10_000);
  expect(own.close).not.toHaveBeenCalled();
  editor.location.pathname = "/";
  vi.advanceTimersByTime(5000);
  expect(own.close).toHaveBeenCalled();
});

test("the address without an editor is no 3D window", async () => {
  expect((await page(null, "#view3d")).windows.isView3DPage).toBe(false);
  expect((await page(fakeWindow(), "")).windows.isView3DPage).toBe(false);
  expect((await page(fakeWindow())).windows.isView3DPage).toBe(true);
});
