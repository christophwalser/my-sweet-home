import { expect, test } from "vitest";
import { formatDateTime } from "../i18n";
import { conflictText, formatSize, nameOfFile, stateText } from "./homeActions";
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
  expect(formatSize(1_250_000_000)).toBe("1,250 MB".replace(",", ""));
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
