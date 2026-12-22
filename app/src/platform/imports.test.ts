import { expect, test } from "vitest";

/** The source of every file of the frontend, by its path ("../api.ts"). */
const sources = import.meta.glob<string>("../**/*.{ts,tsx}", {
  query: "?raw",
  import: "default",
  eager: true,
});

test("only the platform module knows Tauri", () => {
  // Paths of the platform module itself start with "./"
  const files = Object.entries(sources).filter(([path]) => path.startsWith("../"));
  expect(files.length).toBeGreaterThan(100);
  const knowing = files.filter(([, text]) => text.includes("@tauri-apps/")).map(([path]) => path);
  expect(knowing).toEqual([]);
});
