// Files of this device for the imports: they go to a temporary folder of the server, and the
// commands get their paths there. The page keeps the chosen files, so that it can read them
// itself.

import { create } from "zustand";
import type { OpenFileOptions } from "../platform/types";
import { uploadFile } from "./homes";

export type NamedFile = { name: string; data: Blob };

/** Number of uploads that run; the page tells while there are any. */
export const useUploads = create<{ running: number }>(() => ({ running: 0 }));

/** The files of this device by the paths the rest of the program knows, in lower case. */
const chosen = new Map<string, Blob>();
let localFiles = 0;

/** Sends files into one new folder of the server; returns their paths there. */
export async function storeFiles(files: NamedFile[]): Promise<string[]> {
  const count = (by: number) => useUploads.setState((s) => ({ running: s.running + by }));
  const paths: string[] = [];
  count(1);
  try {
    for (const { name, data } of files) {
      const path = await uploadFile(name, data, paths[0]?.split("/")[1]);
      // Data made by the page is not needed again
      if (data instanceof File) chosen.set(path.toLowerCase(), data);
      paths.push(path);
    }
  } finally {
    count(-1);
  }
  return paths;
}

/** The content of a chosen file. */
export async function readFile(path: string): Promise<ArrayBuffer> {
  const file = chosen.get(path.replace(/\\/g, "/").toLowerCase());
  if (!file) throw new Error(`cannot read ${path}`);
  return file.arrayBuffer();
}

const extension = (name: string) => name.split(".").pop()?.toLowerCase() ?? "";

/** Shows the file dialog of the browser. */
function ask(accept: string[], multiple: boolean): Promise<File[]> {
  // The browser shows it only shortly after a click, and else says nothing
  if (navigator.userActivation?.isActive === false) {
    return Promise.reject(new Error("the file dialog needs a click"));
  }
  return new Promise((resolve) => {
    const input = document.createElement("input");
    input.type = "file";
    input.multiple = multiple;
    input.accept = accept.map((e) => `.${e}`).join(",");
    input.hidden = true;
    const answer = () => {
      input.remove();
      resolve([...(input.files ?? [])]);
    };
    input.addEventListener("change", answer);
    input.addEventListener("cancel", answer);
    // In the page, so that it is not cleaned up while the dialog is open
    document.body.append(input);
    input.click();
  });
}

/**
 * Lets the user choose files. Returns the paths of those that were asked for first, then the
 * paths of the files that belong to them.
 */
export async function chooseFiles(options: OpenFileOptions, multiple: boolean): Promise<string[]> {
  const wanted = (options.filters ?? []).flatMap((f) => f.extensions);
  const related = options.related ?? [];
  const files = await ask([...wanted, ...related], multiple || related.length > 0);
  // The dialog of the browser can also show all files
  const isMain = (f: File) => wanted.length === 0 || wanted.includes(extension(f.name));
  const main = files.filter(isMain);
  if (options.local) {
    return main.map((f) => {
      const path = `local/${++localFiles}/${f.name}`;
      chosen.set(path.toLowerCase(), f);
      return path;
    });
  }
  if (files.length === 0) return [];
  const ordered = [...main, ...files.filter((f) => !isMain(f))];
  return storeFiles(ordered.map((f) => ({ name: f.name, data: f })));
}
