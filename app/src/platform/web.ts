// The browser: commands and changes go through the connection to the server, everything else
// is a request or not possible here.

import { VIEW3D_PREFIX } from "../layout/view3dNames";
import { homes, stageModel } from "../web/homes";
import { answerQuestion, execute, onServerEvent, useSession } from "../web/session";
import { chooseFiles, readFile, storeFiles } from "../web/uploads";
import {
  answerThroughPartner,
  findPartner,
  isView3DPage,
  onPartnerEvent,
  openPartner,
  partnerClient,
  sendToPartner,
} from "../web/windows";
import type { Platform } from "./types";

type Args = Record<string, unknown>;

/** What the backend of the desktop app does and the browser does in another way. */
const CALLS: Record<string, (args: Args) => unknown> = {
  execute: ({ command, params }) => execute(String(command), params as Args),
  current_home: () => {
    const { home } = useSession.getState();
    return home === null ? null : homes.load(home);
  },
  catalog_load: ({ lang }) => homes.catalog(String(lang)),
  model_stage: ({ path }) => stageModel(String(path)),
  read_file: ({ path }) => readFile(String(path)),
  app_info: async () => ({ name: "My Sweet Home", version: (await homes.health()).version }),
  // Without a connection nobody waits for the answer any more
  capture_result: (answer) =>
    answerThroughPartner(answer) || answerQuestion(answer).catch(() => {}),
  // The server opens the home of the address and keeps copies of unsaved homes
  startup_file: () => null,
  startup_recovery: () => null,
  recovery_list: () => [],
  set_autosave_interval: () => null,
};

/** Events come from the server and from the other window of the pair. */
const listen: Platform["listen"] = async (event, handler) => {
  const stops = [onServerEvent(event, handler), onPartnerEvent(event, handler)];
  return () => {
    for (const stop of stops) stop();
  };
};

const missing = (what: string) => Promise.reject(`'${what}' is not available here`);

export const web: Platform = {
  kind: "web",
  can: {
    files: false,
    imports: true,
    windows: false,
    view3dWindow: true,
    zoom: false,
    server: true,
  },
  windowLabel: isView3DPage ? `${VIEW3D_PREFIX}main` : "main",
  clientIds: () =>
    [useSession.getState().client, partnerClient()].filter((client) => client !== null),
  role: () => useSession.getState().role,
  invoke: async <T>(command: string, args: Args | Uint8Array = {}) => {
    const call = CALLS[command] ?? (() => missing(command));
    return (await call(args as Args)) as T;
  },
  resourceBase: "/res",
  listen,
  listenAll: listen,
  emitTo: async (_label, event, payload) => sendToPartner(event, payload),
  setTitle: (title) => {
    document.title = title;
  },
  setZoom: () => {},
  bringToFront: async () => window.focus(),
  closeWindow: async () => window.close(),
  closeAllWindows: async () => window.close(),
  // Nothing is lost: the server keeps unsaved changes
  onCloseRequested: async () => () => {},
  // The editor and its 3D window know each other only
  openWindow: (_label, options) => openPartner(options),
  findWindow: findPartner,
  openFile: async (options) => (await chooseFiles(options, false))[0] ?? null,
  openFiles: (options) => chooseFiles(options, true),
  saveFile: () => missing("saveFile"),
  storeFiles,
};
