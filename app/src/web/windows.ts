// The editor and its separate 3D window in the browser. Each page knows the other one (its
// partner) as a window object, so two tabs with the same home do not mix up.

import { VIEW3D_HASH } from "../layout/view3dNames";
import type { OtherWindow, WindowOptions } from "../platform/types";

/** Error of a window that the browser did not open (translated by errorText). */
export const BLOCKED = "the browser blocked the window";

/** A page with the name the server gave it, readable for its partner. */
type Page = Window & { mshClient?: string };
type PartnerMessage = { msh: string; payload?: unknown };
type Question = { event: string; payload: { requestId: number } };

const PLACE_KEY = "msh.view3dWindow";
/** An editor that was loaded again asks on this channel for its 3D window. */
const CHANNEL = "msh-windows";
/** How long a 3D window may take to answer; it may be busy with the models. */
const FIND_MS = 2000;
const WATCH_MS = 500;
/** The addresses differ for a moment while a renamed home gets its new one. */
const STRANGE_CHECKS = 6;

const opener = (globalThis.opener as Page | null | undefined) ?? null;

/** This page is the 3D window of an editor. Without its editor the address shows the editor. */
export const isView3DPage = globalThis.location?.hash === VIEW3D_HASH && opener !== null;

let partner: Page | null = isView3DPage ? opener : null;
const handlers = new Map<string, Set<(payload: never) => void>>();
/** Questions of the server that came through the editor */
const passedOn = new Set<number>();
let listening = false;
let search: Promise<void> | null = null;

function tell(event: string, payload: unknown): void {
  for (const handler of [...(handlers.get(event) ?? [])]) handler(payload as never);
}

function receive(e: MessageEvent): void {
  const message = e.data as PartnerMessage | null;
  if (e.origin !== window.location.origin || typeof message?.msh !== "string") return;
  // Only windows this page opened announce themselves here
  if (message.msh === "here" && !isView3DPage) partner = e.source as Page;
  if (e.source !== partner) return;
  if (message.msh === "question") {
    const { event, payload } = message.payload as Question;
    passedOn.add(payload.requestId);
    tell(event, payload);
  } else {
    tell(message.msh, message.payload);
  }
}

function listen(): void {
  if (listening) return;
  listening = true;
  window.addEventListener("message", receive);
  if (isView3DPage) {
    new BroadcastChannel(CHANNEL).onmessage = () => sendToPartner("here");
    sendToPartner("here");
  }
}

/** Sends an event to the 3D window or, from there, to the editor (if there is one). */
export function sendToPartner(event: string, payload?: unknown): void {
  if (!partner || partner.closed) return;
  partner.postMessage({ msh: event, payload } satisfies PartnerMessage, window.location.origin);
}

/** Hears an event of the partner; the result stops it. */
export function onPartnerEvent<T>(event: string, handler: (payload: T) => void): () => void {
  listen();
  const all = handlers.get(event) ?? new Set();
  handlers.set(event, all.add(handler));
  return () => void all.delete(handler);
}

/** Tells the partner how the server calls this page. */
export function setOwnClient(client: string): void {
  (globalThis as unknown as Page).mshClient = client;
}

/** How the server calls the page of the partner. */
export function partnerClient(): string | null {
  try {
    return (partner && !partner.closed && partner.mshClient) || null;
  } catch {
    // It shows a page of another site by now
    return null;
  }
}

function other(win: Page): OtherWindow {
  return {
    focus: async () => win.focus(),
    close: async () => win.close(),
    onClosed: (handler) => {
      const timer = setInterval(() => {
        if (!win.closed) return;
        clearInterval(timer);
        if (partner === win) partner = null;
        handler();
      }, WATCH_MS);
    },
  };
}

/** The partner; an editor that was just loaded waits a moment for the 3D window it had. */
export async function findPartner(): Promise<OtherWindow | null> {
  listen();
  if (!partner && !isView3DPage) {
    search ??= new Promise((resolve) => {
      const channel = new BroadcastChannel(CHANNEL);
      const done = () => {
        clearTimeout(timer);
        stop();
        channel.close();
        resolve();
      };
      const timer = setTimeout(done, FIND_MS);
      const stop = onPartnerEvent("here", done);
      channel.postMessage("editor");
    });
    await search;
  }
  return partner && !partner.closed ? other(partner) : null;
}

/** Where and how large the 3D window was last. */
function lastPlace(): Record<string, number> {
  try {
    const place = JSON.parse(localStorage.getItem(PLACE_KEY) ?? "{}") as Record<string, unknown>;
    const numbers = ["left", "top", "width", "height"].map((k) => [k, place[k]]);
    return Object.fromEntries(numbers.filter(([, v]) => Number.isFinite(v)));
  } catch {
    return {};
  }
}

/** Keeps the place of this 3D window for the next one. */
export function keepPlace(): void {
  if (document.fullscreenElement) return;
  const { screenX: left, screenY: top, innerWidth: width, innerHeight: height } = window;
  try {
    localStorage.setItem(PLACE_KEY, JSON.stringify({ left, top, width, height }));
  } catch {
    // Without storage it opens in the default size
  }
}

/** Opens the 3D window of this editor; fails if the browser does not allow it. */
export function openPartner({ url, width, height }: WindowOptions): OtherWindow {
  listen();
  const place = Object.entries({ width, height, ...lastPlace() });
  const features = ["popup", ...place.map(([k, v]) => `${k}=${Math.round(v)}`)].join(",");
  const address = window.location.pathname + url.slice(url.indexOf("#"));
  const win = window.open(address, "_blank", features) as Page | null;
  if (!win) throw BLOCKED;
  partner = win;
  search ??= Promise.resolve();
  return other(win);
}

/** Lets the 3D window answer a question of the server to this editor. */
export function askPartner(event: string, payload: Question["payload"]): void {
  sendToPartner("question", { event, payload } satisfies Question);
}

/**
 * Sends the answer to a question back the way it came: true if the editor passed it on, false
 * if the server asked this page.
 */
export function answerThroughPartner(answer: { requestId?: unknown }): boolean {
  if (!passedOn.delete(answer.requestId as number)) return false;
  sendToPartner("answer", answer);
  return true;
}

/** Closes this 3D window when its editor is closed or shows something else. */
export function closeWithEditor(): () => void {
  let strange = 0;
  const same = () => {
    try {
      return partner?.location.pathname === window.location.pathname;
    } catch {
      return false;
    }
  };
  const timer = setInterval(() => {
    strange = same() ? 0 : strange + 1;
    if (!partner || partner.closed || strange >= STRANGE_CHECKS) window.close();
  }, WATCH_MS);
  return () => clearInterval(timer);
}
