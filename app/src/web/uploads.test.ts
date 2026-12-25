// @vitest-environment jsdom
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { chooseFiles, readFile, storeFiles, useUploads } from "./uploads";

const FOLDER = "0123456789abcdef0123456789abcdef";
let requests: string[] = [];

/** The server; `fail` names a file it refuses. */
function server(fail?: string) {
  vi.stubGlobal("fetch", async (url: string) => {
    requests.push(url);
    expect(useUploads.getState().running).toBe(1);
    const name = decodeURIComponent(url.split("/").pop()?.split("?")[0] ?? "");
    if (name === fail) return new Response("", { status: 413 });
    return Response.json({ path: `tmp/${FOLDER}/${name}` }, { status: 201 });
  });
}

/** The user chooses these files in the next dialog, or cancels it; returns the dialog. */
function choose(files: File[] | null) {
  const dialog: { accept?: string; multiple?: boolean } = {};
  vi.spyOn(HTMLInputElement.prototype, "click").mockImplementation(function (
    this: HTMLInputElement,
  ) {
    dialog.accept = this.accept;
    dialog.multiple = this.multiple;
    if (files) Object.defineProperty(this, "files", { value: files });
    queueMicrotask(() => this.dispatchEvent(new Event(files ? "change" : "cancel")));
  });
  return dialog;
}

const file = (name: string, text = name) => new File([text], name);
const textOf = async (path: string) => new TextDecoder().decode(await readFile(path));
const models = { filters: [{ name: "Models", extensions: ["obj", "glb"] }] };

beforeEach(() => {
  requests = [];
  server();
});
afterEach(() => {
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
  expect(useUploads.getState().running).toBe(0);
  expect(document.querySelector("input")).toBeNull();
});

test("a model goes to the server with the files that belong to it", async () => {
  const dialog = choose([file("Stuhl ä.mtl"), file("Stuhl ä.OBJ"), file("wood.png")]);
  const paths = await chooseFiles({ ...models, related: ["mtl", "png"] }, false);
  expect(dialog).toEqual({ accept: ".obj,.glb,.mtl,.png", multiple: true });
  // The model comes first, the others into its folder
  expect(paths.map((p) => p.split("/")[2])).toEqual(["Stuhl ä.OBJ", "Stuhl ä.mtl", "wood.png"]);
  expect(requests).toEqual([
    "/api/uploads/Stuhl%20%C3%A4.OBJ",
    `/api/uploads/Stuhl%20%C3%A4.mtl?with=${FOLDER}`,
    `/api/uploads/wood.png?with=${FOLDER}`,
  ]);
  // The page can read them, also by the paths models use on Windows
  expect(await textOf(`tmp/${FOLDER}\\Wood.PNG`)).toBe("wood.png");
});

test("one file is asked for where nothing belongs to it", async () => {
  const dialog = choose([file("a.obj")]);
  expect(await chooseFiles(models, false)).toHaveLength(1);
  expect(dialog.multiple).toBe(false);
});

test("a cancelled dialog changes nothing", async () => {
  choose(null);
  expect(await chooseFiles(models, true)).toEqual([]);
  expect(requests).toEqual([]);
});

test("a dialog the browser would not show is an error", async () => {
  vi.stubGlobal("navigator", { userActivation: { isActive: false } });
  await expect(chooseFiles(models, true)).rejects.toThrow("needs a click");
});

test("a file only the page needs is not sent", async () => {
  choose([file("plan.pdf", "first")]);
  const [first] = await chooseFiles({ local: true }, false);
  choose([file("plan.pdf", "second")]);
  const [second] = await chooseFiles({ local: true }, false);
  expect(requests).toEqual([]);
  expect(await textOf(first)).toBe("first");
  expect(await textOf(second)).toBe("second");
  expect(first.split("/").pop()).toBe("plan.pdf");
});

test("a refused file ends the import", async () => {
  server("b.png");
  const files = ["a.png", "b.png", "c.png"].map((name) => ({ name, data: file(name) }));
  await expect(storeFiles(files)).rejects.toThrow("the file is too large for the server");
  expect(requests).toHaveLength(2);
});

test("other files are not readable", async () => {
  await expect(readFile("tmp/x/unknown.png")).rejects.toThrow("cannot read");
});
