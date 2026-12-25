/** Sides below this many pixels show nothing useful, e.g. those of a minimized 3D view. */
const TOO_SMALL = 100;

/** Size of an image of the 3D view that has `width` × `height` pixels on the screen. */
export function captureSize(width: number, height: number): { width: number; height: number } {
  return width < TOO_SMALL || height < TOO_SMALL ? { width: 1200, height: 800 } : { width, height };
}
