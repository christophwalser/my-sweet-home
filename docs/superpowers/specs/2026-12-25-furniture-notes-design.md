# Notes on placed furniture

Approved by the user on 2026-12-25 (in the chat: free text, not a list of candidates).

## Intent

Collect what was found for a planned piece (links to products of shops and DIY stores, prices, thoughts)
at the piece itself and decide later what to buy.

## Behavior

- The properties of a piece have a field "Notes" with several lines below "Description". The description
  stays as it is; it often comes from the catalog.
- Web addresses in the notes are listed below the field and open in the normal browser. Only `http` and
  `https`.
- A preference ("Note marks in the plan", General, off by default; asked for by the user after trying it)
  gives pieces with notes a small mark in the plan of the editor. Prints and exports do not show it.
- "Edit notes" in the context menu of a piece goes to the field, also when the properties are hidden.
- Notes stay when the piece is moved, copied or replaced; undo works as for every change.
- `furniture_update` sets `notes` ("" removes them), `home_describe` returns them: CLI and MCP have both.

## Non-goals

Stairs, roofs, floor openings, reference objects and groups; the viewer for phones; a structured list with
price and favorite; notes in the furniture list and in exports.

## Approaches

1. **Chosen: free text in a piece property of our own** (`mySweetHome.notes`), like the other values Sweet
   Home 3D does not know. It keeps the property when it saves the file, but does not show it.
2. A list of candidates with link, price, shop and favorite: better to compare, more typing and much more
   to build.
3. Using the description: visible in Sweet Home 3D, but mixed with catalog texts and lost by "replace".

## Calls of the builder

- Commands refuse notes for stairs, roofs and floor openings, since nothing would show them.
- Characters XML cannot hold are removed, so that a pasted text never makes a file unreadable.
- The desktop app opens links with `tauri-plugin-opener`, limited to `http` and `https`.
