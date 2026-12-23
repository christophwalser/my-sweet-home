/** Screens of phones have a short side below this many CSS pixels. */
const SMALL_SCREEN = 600;

/**
 * Whether a device gets the pages of phones. `shortSide` is 0 while the browser does not know
 * the screen yet (a page that loads in the background).
 */
export function isPhone(d: { shortSide: number; finePointer: boolean }): boolean {
  const small = d.shortSide > 0 && d.shortSide < SMALL_SCREEN;
  return small || !d.finePointer;
}

/** The page a home is shown on: the whole program, or for looking only (phones). */
export type Page = "editor" | "viewer";

/** The page of a device; `chosen`: the one its user wants instead. */
export function showsViewer(
  device: { shortSide: number; finePointer: boolean },
  chosen: Page | null,
): boolean {
  return chosen ? chosen === "viewer" : isPhone(device);
}

const PAGE_KEY = "msh.page";

export function chosenPage(): Page | null {
  try {
    const page = localStorage.getItem(PAGE_KEY);
    return page === "editor" || page === "viewer" ? page : null;
  } catch {
    return null;
  }
}

export function choosePage(page: Page): void {
  try {
    localStorage.setItem(PAGE_KEY, page);
  } catch {
    // Nothing is kept here: the page of the device
  }
}

/** Whether this browser gets the viewer. */
export function viewerHere(): boolean {
  const device = {
    shortSide: Math.min(window.screen.width, window.screen.height),
    finePointer: window.matchMedia("(any-pointer: fine)").matches,
  };
  return showsViewer(device, chosenPage());
}
