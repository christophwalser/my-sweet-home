# 3D view in its own window in the browser version

Approved by the user on 2026-12-25. Replaces the decision of 2026-12-23 that the separate 3D window
stays with the Windows app; exports, printing, photos and videos still do.

## Intent

Edit the plan on one screen and see the result large in 3D on another one, as in the desktop app.

## Behavior

- The same button on the 3D view and the same menu entry as in the desktop app open it. The plan takes
  the free space; "Show here" or closing the window brings the view back.
- Selection, level, kind of view and position of the visitor are shared in both directions. Changes of
  the home and camera moves by commands show in both windows, whichever of the two made them.
- Closing the editor, or leaving its home, closes the 3D window. It survives a reload of the editor and
  its own reload.
- Images of the 3D view for Claude (`view_3d_image`) work while the view is separate.
- A blocked window leaves the 3D view in its place and shows a message.
- The 3D window has a button for full screen and opens again in its last size and, as far as the browser
  allows, at its last place.

## Non-goals

Placing the window on another screen by itself (Chromium only, asks for a permission), several 3D
windows, the viewer for phones, photos and videos.

## Approaches

1. **Chosen: a browser window with its own connection to the server.** Uses the existing 3D window. Loads
   the home once more.
2. A window drawn by the editor page: no second load, but gone after a reload and slow while the editor is
   covered.
3. Picture-in-picture: always in front, not in every browser, not for a whole screen.

## Calls of the builder

- The windows talk with `postMessage` through `window.opener`, so two tabs with the same home never mix up.
  A `BroadcastChannel` is used only by a reloaded editor to find its 3D window.
- The server stays as it is. It counts the 3D window as one more browser of the home.
- `#view3d` without an opener (a restored session, a copied address) shows the editor.
