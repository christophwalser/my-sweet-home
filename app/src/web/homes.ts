// The homes on the server, over HTTP (routes in crates/msh-server/src/web.rs).

import type { CatalogData, StagedModel } from "../api";
import type { OpenedHome } from "../model";
import { LOST } from "./connection";

/** A home in the folder of the server. */
export type ListedHome = {
  name: string;
  size: number;
  /** Milliseconds since 1970 */
  modified: number;
  /** Has changes that were not saved */
  unsaved: boolean;
  /** Number of browsers that have it open */
  browsers: number;
};

/** What to do when a home of the new name exists; "keep": the new one gets a number. */
export type Conflict = "fail" | "replace" | "keep";

/**
 * Codes: "name", "missing", "exists", "unreadable" and "io" of the server; "size": the file is
 * too large for the proxy; "http": another answer; "lost": no answer.
 */
export class ServerError extends Error {
  constructor(
    readonly code: string,
    message: string,
  ) {
    super(message);
  }
}

async function request(url: string, init?: RequestInit): Promise<Response> {
  const response = await fetch(url, init).catch(() => {
    throw new ServerError("lost", LOST);
  });
  if (response.ok) return response;
  const answer = (await response.json().catch(() => null)) as {
    code?: string;
    error?: string;
  } | null;
  if (answer?.code) throw new ServerError(answer.code, answer.error ?? answer.code);
  if (response.status === 413)
    throw new ServerError("size", "the file is too large for the server");
  throw new ServerError("http", `the server answered ${response.status}`);
}

const get = async <T>(url: string) => (await (await request(url)).json()) as T;

async function postJson(url: string, body: Record<string, unknown>): Promise<unknown> {
  const headers = { "content-type": "application/json" };
  const response = await request(url, { method: "POST", headers, body: JSON.stringify(body) });
  return response.json();
}

/** Sends a change; resolves with the name of the home after it. */
async function post(url: string, body: Record<string, unknown> = {}): Promise<string> {
  return ((await postJson(url, body)) as { name: string }).name;
}

const at = (home: string, what = "") => `/api/homes/${encodeURIComponent(home)}${what}`;

export const homes = {
  list: () => get<ListedHome[]>("/api/homes"),
  create: (name: string, wallHeight: number) => post("/api/homes", { name, wallHeight }),
  load: (home: string) => get<OpenedHome>(at(home)),
  /** Address of the file as it was saved last */
  fileUrl: (home: string) => at(home, "/file"),
  upload: async (file: Blob, name: string, conflict: Conflict) => {
    const url = at(name, `/file?conflict=${conflict}`);
    const response = await request(url, { method: "PUT", body: file });
    return ((await response.json()) as { name: string }).name;
  },
  rename: (home: string, to: string) => post(at(home, "/rename"), { to }),
  duplicate: (home: string) => post(at(home, "/duplicate")),
  save: (home: string) => post(at(home, "/save")),
  /** Goes back to the file as it was saved last */
  discard: (home: string) => post(at(home, "/discard")),
  saveAs: (home: string, client: string, to: string, conflict: Conflict) =>
    post(at(home, "/save-as"), { client, to, conflict }),
  remove: async (home: string) => {
    await request(at(home), { method: "DELETE" });
  },
  catalog: (lang: string) => get<CatalogData>(`/api/catalog?lang=${encodeURIComponent(lang)}`),
  health: () => get<{ version: string; build: string }>("/api/health"),
};

/** Sends a file for an import, into the folder `folder` of the server if given; its path there. */
export async function uploadFile(name: string, data: Blob, folder?: string): Promise<string> {
  const url = `/api/uploads/${encodeURIComponent(name)}${folder ? `?with=${folder}` : ""}`;
  const response = await request(url, { method: "PUT", body: data });
  return ((await response.json()) as { path: string }).path;
}

/** Collects an uploaded model for the preview of its import. */
export async function stageModel(path: string): Promise<StagedModel> {
  return (await postJson("/api/stage", { path })) as StagedModel;
}

/** Address of the page of a home. */
export function homeAddress(name: string): string {
  return `/home/${encodeURIComponent(name)}`;
}

/** The home of the page at this address, or null for the list of homes. */
export function homeOfAddress(pathname: string): string | null {
  const name = pathname.match(/^\/home\/([^/]+)$/)?.[1];
  try {
    return name ? decodeURIComponent(name) : null;
  } catch {
    return null;
  }
}
