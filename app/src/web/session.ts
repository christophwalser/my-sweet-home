// The home that this page has open on the server.

import { create } from "zustand";
import type { Role } from "../platform/types";
import { Connection, type ConnectionState, LOST } from "./connection";
import { homeAddress, homes } from "./homes";
import { setOwnClient } from "./windows";

type Session = {
  /** Name of the home, null on the list of homes */
  home: string | null;
  /** This browser as the server calls it: updates tell who made them */
  client: string | null;
  role: Role;
  connection: ConnectionState;
  /** Version of the server */
  version: string | null;
  /** The server has a newer user interface than this page */
  outdated: boolean;
  /** Why the home cannot be shown any more ("deleted", or a code of ServerError) */
  gone: { reason: string; error?: string } | null;
};

const NONE: Session = {
  home: null,
  client: null,
  role: "editor",
  connection: "connecting",
  version: null,
  outdated: false,
  gone: null,
};

export const useSession = create<Session>(() => NONE);

let connection: Connection | null = null;
const listeners = new Map<string, Set<(payload: never) => void>>();

/** Hears an event of the server; the result stops it. */
export function onServerEvent<T>(event: string, handler: (payload: T) => void): () => void {
  const handlers = listeners.get(event) ?? new Set();
  listeners.set(event, handlers.add(handler));
  return () => void handlers.delete(handler);
}

function receive(event: string, payload: unknown): void {
  if (event === "home-moved") {
    const { name } = payload as { name: string };
    connection?.rename(name);
    useSession.setState({ home: name });
    window.history.replaceState(null, "", homeAddress(name) + window.location.hash);
  } else if (event === "home-gone") {
    connection?.close();
    useSession.setState({ gone: payload as Session["gone"], connection: "lost" });
  }
  for (const handler of [...(listeners.get(event) ?? [])]) handler(payload as never);
}

/** Runs a command on the open home. */
export function execute(command: string, params: Record<string, unknown>): Promise<unknown> {
  return connection?.execute(command, params) ?? Promise.reject(LOST);
}

/** Answers a question of the server, e.g. for an image of the 3D view. */
export async function answerQuestion(answer: Record<string, unknown>): Promise<void> {
  await connection?.answer(answer);
}

function openSocket(home: string, role: Role): WebSocket {
  const server = window.location.origin.replace(/^http/, "ws");
  return new WebSocket(`${server}/ws?role=${role}&home=${encodeURIComponent(home)}`);
}

/**
 * Opens a home and keeps the connection to it until the result is called. `state`: the state of
 * the home that the page has.
 */
export function startSession(
  home: string,
  state: () => { id: number; seq?: number } | null,
  role: Role = "editor",
): () => void {
  useSession.setState({ ...NONE, home, role });
  let build: string | null = null;
  const started = new Connection(home, {
    open: (name) => openSocket(name, role),
    load: homes.load,
    state,
    onHello: (hello) => {
      build ??= hello.build;
      const outdated = build !== hello.build;
      setOwnClient(hello.client);
      useSession.setState({ client: hello.client, version: hello.version, outdated });
    },
    onState: (connection) => useSession.setState({ connection }),
    onEvent: receive,
  });
  connection = started;
  // A phone or laptop that slept, or a network that is back
  const retry = () => {
    if (!document.hidden) started.retry();
  };
  window.addEventListener("online", retry);
  document.addEventListener("visibilitychange", retry);
  return () => {
    window.removeEventListener("online", retry);
    document.removeEventListener("visibilitychange", retry);
    started.close();
    if (connection === started) connection = null;
  };
}
