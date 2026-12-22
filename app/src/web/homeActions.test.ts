import { afterEach, expect, test, vi } from "vitest";
import { formatDateTime } from "../i18n";
import { useAsk } from "../ui/ask";
import {
  conflictText,
  deleteHome,
  downloadHome,
  duplicateHome,
  formatSize,
  nameOfFile,
  saveHomeAs,
  stateText,
} from "./homeActions";
import type { ListedHome } from "./homes";

const home = (changes: Partial<ListedHome> = {}): ListedHome => ({
  name: "Haus",
  size: 18_400_000,
  modified: Date.UTC(2026, 11, 18, 12),
  unsaved: false,
  browsers: 0,
  ...changes,
});

test("the name of a home is the name of its file", () => {
  expect(nameOfFile("Haus.sh3d")).toBe("Haus");
  expect(nameOfFile("Haus.v2.SH3D")).toBe("Haus.v2");
  expect(nameOfFile("Haus.pdf")).toBeNull();
  expect(nameOfFile(".sh3d")).toBeNull();
});

test("sizes are short", () => {
  expect(formatSize(0)).toBe("0 KB");
  expect(formatSize(15_003)).toBe("15 KB");
  expect(formatSize(1_440_000)).toBe("1.4 MB");
  expect(formatSize(18_400_000)).toBe("18 MB");
});

test("a home that is open or not saved is told", () => {
  expect(stateText(home())).toBe("");
  expect(stateText(home({ browsers: 1 }))).toBe("The home is open in a browser.");
  expect(stateText(home({ browsers: 2, unsaved: true }))).toBe(
    "The home is open in 2 browsers. It has unsaved changes.",
  );
  expect(stateText(home({ unsaved: true }))).toBe("The home has unsaved changes.");
});

test("a conflict shows the date and the size of both files", () => {
  const file = { size: 2_500_000, lastModified: Date.UTC(2026, 11, 20, 8) };
  const text = conflictText(home({ browsers: 1 }), file);
  expect(text).toContain(`${formatDateTime(new Date(home().modified))}, 18 MB`);
  expect(text).toContain(`${formatDateTime(new Date(file.lastModified))}, 2.5 MB`);
  expect(text).toContain("The home is open in a browser.");
  expect(text).toContain("backup");
});

/** Answers the requests with the given texts of errors, in turn; null: it worked. */
function server(...errors: (string | null)[]) {
  const requests: { url: string; body: unknown }[] = [];
  vi.stubGlobal("fetch", async (url: string, init?: RequestInit) => {
    const body = init?.body ? JSON.parse(String(init.body)) : undefined;
    requests.push({ url, body });
    const code = errors.shift() ?? null;
    if (code) return Response.json({ code, error: `a home of this name ${code}` }, { status: 409 });
    return Response.json({ name: (body as { to?: string })?.to ?? "Haus" });
  });
  return requests;
}

/** The question that is open, once there is one. */
async function question() {
  await vi.waitFor(() => expect(useAsk.getState().open).not.toBeNull());
  const { open } = useAsk.getState();
  if (!open) throw new Error("no question");
  return open;
}

afterEach(() => vi.unstubAllGlobals());

test("saving as a name that is taken asks before it replaces that home", async () => {
  const requests = server("exists", null);
  const saved = saveHomeAs("Haus", "b1");
  const name = await question();
  expect(name.input?.value).toBe("Haus");
  name.answer({ id: "ok", text: "Haus B" });
  const taken = await question();
  expect(taken.title).toBe('Replace "Haus B"?');
  taken.answer({ id: "ok", text: "" });
  expect(await saved).toBe("Haus B");
  expect(requests.map((r) => r.body)).toEqual([
    { client: "b1", to: "Haus B", conflict: "fail" },
    { client: "b1", to: "Haus B", conflict: "replace" },
  ]);
});

test("not replacing asks for the name again", async () => {
  const requests = server("exists");
  const saved = saveHomeAs("Haus", "b1");
  (await question()).answer({ id: "ok", text: "Haus B" });
  (await question()).answer(null);
  const again = await question();
  expect(again.input?.value).toBe("Haus B");
  again.answer(null);
  expect(await saved).toBeNull();
  expect(requests).toHaveLength(1);
});

/** A server whose homes are the given ones now, whatever the page showed before. */
function serverWith(...now: ListedHome[]) {
  const changes: string[] = [];
  vi.stubGlobal("fetch", async (url: string, init?: RequestInit) => {
    if (url === "/api/homes" && !init) return Response.json(now);
    changes.push(`${init?.method} ${url}`);
    return Response.json({ name: "Haus" });
  });
  return changes;
}

test("a download that is cancelled saves nothing", async () => {
  const changes = serverWith(home({ unsaved: true }));
  const done = downloadHome("Haus");
  (await question()).answer(null);
  expect(await done).toBeNull();
  expect(changes).toEqual([]);
});

test("a copy asks about changes made after the list was loaded", async () => {
  const changes = serverWith(home({ unsaved: true }));
  const done = duplicateHome("Haus");
  (await question()).answer({ id: "save", text: "" });
  expect(await done).toBe("Haus");
  expect(changes).toEqual(["POST /api/homes/Haus/save", "POST /api/homes/Haus/duplicate"]);
});

test("deleting tells who has the home open now", async () => {
  const changes = serverWith(home({ browsers: 1, unsaved: true }));
  const done = deleteHome(home());
  const asked = await question();
  expect(asked.message).toContain("The home is open in a browser. It has unsaved changes.");
  asked.answer(null);
  expect(await done).toBeNull();
  expect(changes).toEqual([]);
});
