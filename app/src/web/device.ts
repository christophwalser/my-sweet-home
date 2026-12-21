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

export function onPhone(): boolean {
  return isPhone({
    shortSide: Math.min(window.screen.width, window.screen.height),
    finePointer: window.matchMedia("(any-pointer: fine)").matches,
  });
}
