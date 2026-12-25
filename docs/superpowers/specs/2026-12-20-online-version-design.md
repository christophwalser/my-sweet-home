# Online version (browser and home server) – design

Date: 2026-12-20 · Status: approved

Marks used below: **[user]** decided by the user, **[call]** decided by the designer, can be
changed. Findings about the code were read from the working tree at `b75efc9`; a Linux build
has not been tried yet.

## 1. Intent

The user owns one desktop PC and can only plan while sitting at it. The online version lets
them open a home on another device, change it there, and go through a project together with
other people away from the PC **[user]**.

It is an application for one person in the home network. No login, no user accounts
**[user]**. From outside the house the user connects through a VPN they already have
**[user]**, so the application is never reachable from the internet.

## 2. Goals

- **Laptop: the full editor** in a browser, operated with mouse or touchpad as today
  **[user]**. The user will buy a laptop of their own, so a VPN client can
  be installed. Until then it is tested in Chrome or Edge on the PC.
- **Phone: a viewer**, on Android with Chrome **[user]**. Move and zoom in the 2D plan and in the 3D view and look at
  the home. No editing: the display is not made for it.
- **The Rust part runs on the user's Proxmox server** **[user]**, in a Linux container of
  its own **[call]**.
- **Homes are copied by hand** **[user]**: upload a `.sh3d` to the server, download it again.
  The server has its own folder of homes; nothing is synchronized with the PC.
- **One code base.** The Windows app stays and uses the same user interface and the same core.
- **It can be installed as a web app** on the phone and the laptop **[user]**: an icon of its
  own and a window without the address bar (section 6.4). It is not a native Android app.
- **Claude can work on the homes of the server** through MCP over the network.

## 3. Non-goals

- Login, users, roles, access from the internet without the VPN.
- Synchronizing homes or libraries between the PC and the server, a network drive for the
  Windows app.
- iPhone and Safari: not tested, may work.
- Editing on a phone; an interface made for tablets. A tablet gets the viewer and can be
  switched to the full editor, which is not adapted to touch **[call]**.
- Working offline. The installed web app needs the server as well.
- A native Android app or an entry in an app store.
- Rendering 3D images, photos or videos on the server (it has no need for a graphics card).
- Comments, drawing on the plan or measuring in the viewer (possible later).
- Exports, printing, photos and videos in the browser: they stay with the Windows app
  **[user, 2026-12-23]**. (The separate 3D window was on this list until 2026-12-25, see
  `2026-12-25-web-3d-window-design.md`.) A home gets there with Download.
- Publishing the server as a product: no public release artifact, no support for other
  installations **[call]**. The code is part of the public repository like the rest.

## 4. Anti-goals (would make it a failure even if it works)

- Editing on the laptop feels slow. Close to real time is a core requirement of the project.
- Unsaved work is lost because a browser tab was closed, a laptop went to sleep or the
  connection broke.
- A download or upload silently overwrites the newer state of a home.
- The Windows app gets slower, loses features or needs the server.
- Two implementations of the same action that drift apart.

## 5. What exists today

| Part | Finding | Consequence |
|---|---|---|
| User interface | React in a WebView; calls the backend in about 25 functions, nearly all in `app/src/api.ts` | Can run in a browser once those calls go over the network |
| 3D, photos, videos, model conversion | All in the WebView (WebGL, WebCodecs) | Runs on the device of the user; the server needs no GPU |
| Dragging in the plan | The preview while dragging is drawn locally; one command is sent when the button is released (`PlanView.tsx`, `onPointerUp`) | Network delay is felt once per action, not during the drag |
| Updates | After a command only the changes are sent (`HomePatch`), numbered with `seq`; a window that does not match asks for the whole home | Fits a WebSocket. Reconnecting needs an addition: IDs and `seq` start again with each process, and a client silently drops an update with an older number (section 7.2) |
| Core crates | No dependency on Tauri | Usable in a server program as they are |
| Windows-only parts | Named pipe (`pipe.rs`, `msh-ipc`), library folders from `%APPDATA%` (`msh-catalog`, `catalog_settings.rs`), PowerShell query for the Store version, system fonts in exports | Section 8, stage 1; details in `docs/CROSS-PLATFORM.md`, sections 1 and 10 |
| Files | Native dialogs in 12 places return Windows paths; the backend reads and writes any path it is given | The largest change, section 7.3 |
| Documents | Kept per window label in `AppState` | Must become per home, section 7.2 |
| Cameras and level | Each window has its own, but the home stores one of each, and windows follow when the stored one changes. Saving stores the cameras and so moves every other 3D view | Must be separated, section 7.2 |
| Touch | The plan follows one pointer only, moves with the right or middle button (or the pan tool), has no pinch zoom; the layout is made for windows of about 900 × 600 and more | The phone needs its own layout, section 6.3 |

## 6. What the user sees

### 6.1 Start page

The address of the server opens the list of homes: name, date of the last change, size,
and a mark for unsaved changes. Actions per home: open, download, rename, duplicate,
delete (asks first). Above the list: new home, upload. On a phone only open is offered.

```
 My Sweet Home                              [ New home ]  [ Upload ]
 ------------------------------------------------------------------
  Haus Variante B        today 14:32      18 MB   ● unsaved      ⋯
  Haus Variante A        18 Dec 2026      17 MB                  ⋯
  UG1                    12 Dec 2026       6 MB                  ⋯
```

- **Upload of a name that exists** asks: replace, keep both (adds a number), cancel. It shows
  the date and size of both files. Replacing keeps the previous file as one backup copy.
- **Replacing, renaming or deleting a home that is open or has unsaved changes** says so
  first. The unsaved state goes to the backup copy as well. Browsers that have the home open
  show what happened to it.
- **Download** gives the saved state. If there are unsaved changes it asks whether to save
  first.

### 6.2 Laptop: the full editor

The editor as it is today, with these differences:

- Open shows the list of homes of the server. Save writes to the server, Save as asks for a
  name. Download is an entry of its own in the File menu.
- Imports (furniture models, textures, background images, libraries) use the file picker of
  the browser; the file is uploaded. Dropping files works as today.
- A new window is a new browser tab, or a window of its own in the installed web app.
- `Ctrl+N` and `Ctrl+W` belong to the browser in a tab. They get other keys there, and the
  menus show the keys that work. **[call]** Which ones is left to the builder.
- The size of the user interface is the zoom of the browser; the entry in the View menu is
  hidden.
- Closing a tab does not ask anything, because nothing gets lost (section 7.2).

### 6.3 Phone: the viewer

```
 +---------------------------+
 | ‹  Haus Variante B        |
 |---------------------------|
 |                           |
 |                           |
 |      plan  or  3D         |
 |                           |
 |                           |
 |---------------------------|
 |  UG   EG   OG   DG        |
 |   [ 2D ]  [ 3D ]  [ Walk ]|
 +---------------------------+
```

- **2D:** one finger moves, two fingers zoom, double tap fits the home. A tap puts the person of
  the virtual visit there, on the shown level, and a handle turns it **[user]**.
- **3D:** one finger turns around the home, two fingers zoom and move. A
  stick for the right thumb moves the view over the ground, which is hard with two fingers
  **[user]**. Nothing can be selected **[user]**.
- **Walk:** the view of a visitor; dragging looks around, an on-screen stick moves. It starts
  where the person stands on the plan, so nobody has to walk through the whole home
  **[user]**. Things look equally large with the phone held upright and across: the field of
  view counts along the longer side **[user]**.
- Levels are chosen at the bottom. Level, view and position belong to this phone only.
- If the home is being edited in another browser at the same time, the phone shows the
  changes as they happen. So the laptop can be used to edit while somebody follows on the
  phone.
- Portrait and landscape both work. Lower 3D quality by default (the existing quality
  setting "low", shadows off). **[call]**
- The same address serves both. The page chooses when it opens: a small screen, or a device
  without mouse or touchpad, gets the viewer, everything else the editor. A laptop with a
  touchscreen therefore gets the editor. The size of the screen counts, not that of the
  window, so a narrow window on the laptop does not turn into the viewer. A link below the list
  of homes switches between the two, and the choice is remembered on the device. **[call]**
- A viewer may only run commands from a short list of reading ones; the server refuses all
  others, so a touch can never alter anything. `CommandSpec::modifies` is not enough for this:
  undo, opening, saving and all changes of libraries are registered with `false`. Each command
  gets an explicit mark, and a command without it is refused.

### 6.4 Installed as a web app

- The browser offers the installation: Chrome on the phone, Chrome or Edge on the laptop. The
  app then has its own name and icon and opens the list of homes in a window without the
  address bar. Editor or viewer is chosen as in section 6.3.
- It is the same page as in the browser, so there is nothing to update on the devices: a new
  version on the server is loaded the next time the app is opened.
- Because there are no buttons of the browser, everything must be reachable inside the page:
  back to the list of homes, and reloading after an update or a lost connection.
- If the server cannot be reached, the app shows a page of its own that says so, reminds of the
  VPN and offers to try again. This page is the only thing kept on the device for use without
  the server. **[call]**
- Installing needs a certificate the device trusts; the one of the user's domain is
  (section 7.5).

## 7. How it works

### 7.1 Parts

```
 Laptop browser (editor)  \                       Proxmox: Linux container
 Phone browser (viewer)    >-- HTTPS / WebSocket -- msh-server
 Claude (MCP over HTTP)   /                          ├─ user interface (static files)
                                                     ├─ msh-host: open homes, autosave
 Windows app (Tauri) ------ in the same process ---- ├─ msh-core and the other crates
                                                     └─ data folder
```

- **`msh-host`** (new crate): what `app/src-tauri` does today without needing Tauri: open
  documents, running commands and sending updates, autosave and recovery, libraries and
  resources, staged models, requests to the window (captures). It talks to windows through a
  small interface ("send this event to this window"). The Tauri app and the server both use it.
- **`msh-server`** (new crate): HTTP and WebSocket around `msh-host`, plus the list of homes,
  upload and download.
- **User interface:** one `platform` module with two implementations, Tauri and web, for
  calls, events, windows, file choice and file output. Everything outside it stops importing
  `@tauri-apps/*`. The same build serves both; which one is used is decided at the start.

### 7.2 Open homes

- On the server a document belongs to **a home, not to a window**. The address of a home
  contains its name, so a reload or a bookmark returns to it. Two browsers with the same home
  share one state and one undo history.
- **Selection, level, view mode and camera position stay per browser.** Saving stores the
  camera position of the browser that saves, as today, but no longer moves the 3D view of the
  others. Changes of the camera or the level made by a command are followed by the browser
  that ran it; those made through MCP are followed by the editors, not by viewers. **[call]**
- **Saving stays an explicit action**, as in the Windows app. Unsaved changes stay on the
  server: in memory, and as a recovery copy after at most one minute and when the last
  browser leaves. Opening the home again continues with the unsaved state, also after a
  restart of the server. "Discard changes" in the File menu returns to the saved state.
  **[call]**
- A home no browser has open is removed from memory after 30 minutes. **[call]** Its unsaved
  changes are kept in the recovery copy; its undo history is gone, as after a restart of the
  app.
- A lost connection is shown in the status bar. Editing is blocked until it is back, and the
  browser reconnects by itself. Each start of the server has its own ID: on every reconnect
  the browser compares it and the number of the state, and loads the whole home if either
  differs. So a tab that survives a restart of the server never shows an old state.
- `home_new` and `home_open` replace the document they run on. On the server they are not
  available as commands; creating and choosing a home are functions of the server.

### 7.3 Files

- All data lies in one folder of the server: `homes/`, `libraries/`, `settings/`,
  `recovery/`, `backup/`, `tmp/`. Preferences of the interface (language, theme, layout) stay
  in each browser, as today.
- **The browser never sends a path of the server's file system.** It sends the name of a home
  or of a library, or the ID of an uploaded file. The server translates them and checks that
  the result lies in the right folder (also through `..` and links).
- Path parameters get a type of their own in the core that appears in the JSON schema (today
  they look like any other text there). The server translates exactly these. A test goes
  through all commands and fails if one uses a plain path.
- Addresses of online catalogs may today also be local files or file shares. On the server
  only `http(s)` addresses are allowed.
- The general functions for reading and writing any file (`read_file`, `save_file`,
  `file_exists`, …) do not exist on the server.
- Uploads and exports go to `tmp/` under a random ID and are deleted after a day.
- Saving writes to a temporary file and then replaces the old one, so an interrupted save
  cannot damage a home.

### 7.4 Libraries

- The user copies their own libraries (about 220 MB) and, if wanted, the default catalog of
  their Sweet Home 3D installation once into `libraries/`, or imports them in the library
  editor. Nothing is added to the repository or a build (decision D3).
- Files chosen or dropped in the browser go to a temporary folder of the server first; the
  commands know them by their path below the data folder. They are deleted after a day.
- The free online sources (Sweet Home 3D, ambientCG, Poly Haven) are asked by the server, which
  needs the internet for that. Own catalog servers (feeds) stay with the Windows app: the server
  does not fetch addresses a browser names. **[call]**
- Imports, downloads and changes of libraries do not hold up the open homes.
- Furniture imported on the laptop goes to the libraries of the server. It does not appear on
  the PC; a home carries the models it uses, so a downloaded home is complete.
- Resources get addresses that change with their content, so browsers can keep them for long.
  This matters most for a phone on the VPN.

### 7.5 Network and security

- HTTPS is needed: browsers offer the video encoder, copying to the clipboard and some other
  functions only on secure pages. The server runs plain HTTP behind the nginx the user already
  has for their internal pages, under a name in their own domain and with its certificate
  **[user]**. So nothing has to be installed on the devices. The server accepts connections
  only from nginx, and nginx serves the name only to the home network and the VPN. Without
  HTTPS the viewer and editing must still work; only the functions mentioned and the
  installation as a web app (section 6.4) are missing. A missing function says so.
- The server answers only for its configured host names and accepts changes and WebSockets
  only from its own pages (checks of `Host` and `Origin`). Without a login this is what stops a
  foreign web page open in the same browser from sending commands.
- Everybody in the home network and the VPN can open and change the homes. This follows
  from having no login.
- The process runs without administrator rights in an unprivileged container and can write
  only to the data folder.

### 7.6 MCP over the network

- The server offers the tools of `msh mcp` over HTTP (with the exceptions below), from the same
  registry, plus listing and creating homes. Each call names the home it is for; there is nothing
  to choose first (changed in stage 5).
- Files of the PC are uploaded first, then imported by the path the server answers with (changed in
  stage 5: stage 4 made it possible). No tool writes files elsewhere, so there are no exports.
- Claude may create homes and save them. It cannot delete, rename or replace them. **[call]**
- Changes appear live in the browsers that show the home.
- The image of the 3D view needs a browser with the full editor and this home open. Otherwise the
  tool answers with a clear message. Photos and videos stay with the Windows app **[user]**.

### 7.7 Operation

- Debian container, one program and one data folder, started by systemd. **[call]**
- One script on the PC builds, copies and restarts, so that Claude can update the server when the
  user says so **[user]**. Before replacing the program it makes sure open homes are written to
  their recovery copies. If the new version does not answer afterwards, the one before comes back.
- The script reaches the container through SSH with a key of its own that can do nothing but
  hand over and install a package. The Proxmox host is not involved. **[call]**
- Backup is the normal Proxmox backup of the container.
- The editor shows the version of the server. After an update open tabs ask to reload.

## 8. Stages

Each stage is usable or gives a clear answer on its own.

| # | Stage | Result |
|---|---|---|
| 0 | **Prototype, thrown away** | Opens one home from the server, moves walls and furniture, shows 3D on the laptop and the phone, and can be installed on both. Measurements, see below. Then: go on, change the plan or stop |
| 1 | **Portable core** | The core, the CLI and the tests run on Linux in CI; folders, named pipe and fonts no longer assume Windows; `msh-host` is split off and the Windows app uses it. No visible change |
| 2 | **Server and editor** | Start page, open, edit, save, upload, download, catalog, reconnecting, recovery, installation as a web app. The laptop is usable for planning |
| 3 | **Viewer for the phone** | Section 6.3, also in the installed web app |
| 4 | **Imports and libraries** | Models, textures, background images and libraries from the device, the free online sources, the library editor |
| 5 | **MCP over the network** | Section 7.6 |

**Measurements of stage 0.** The reference is the largest home the user really works on; they
name the file when the stage starts. First the Windows app is measured with it
(`scripts/perf.ps1 -Release -HomeFile <file>`). The known values come from an example home with
49 walls and 132 pieces: about 7 ms until an edit reaches the window, 12 to 30 ms until the
window is done with it.

| Measured | Target **[call]** | If missed |
|---|---|---|
| Edit on the laptop, home Wi-Fi: from releasing the mouse until the plan shows it | 50 ms | Stop and redesign: the browser would have to show the result before the server answers |
| The same through the VPN | 150 ms | Go on; editing away from home is slower |
| Phone: 3D view loads without running out of memory, then moves | 30 images per second | Smaller textures and models for the viewer become part of stage 3 |
| Phone through the VPN: home shown the first time / again | 20 s / 5 s | As above |
| Phone: installing as a web app | Opens without the address bar, at home and through the VPN | Stay with the shortcut |

## 9. Testing

- Existing tests of the commands run on Windows and Linux.
- `msh-server` gets tests for: path checks, upload and download, conflicts of names, two
  clients on one home, reconnecting with an old `seq`, a browser that stays open during a restart, recovery, viewers that
  try to change something (including undo and libraries), saving without moving other views, foreign `Origin` and `Host`.
- The web implementation of `platform` is tested against a running server in a real browser:
  open, edit, save, download, and reading the file with the original Sweet Home 3D reader
  (`scripts/compat-check.ps1`).
- The choice between viewer and editor gets unit tests (phone, tablet, laptop with and without
  touchscreen, narrow window, remembered choice). Installing, starting without a connection
  and loading a new version are checked by hand on the phone and the PC.
- `scripts/perf.ps1` before and after stage 1: the Windows app must not get slower.

## 10. Approaches

1. **Server with the shared user interface** – chosen by the user. The core runs on the
   server, the browser shows the existing interface. Trades: every change goes over the
   network once; files need a new way in and out. Gains: one code base, all devices see the
   same state, Claude can reach it, weak devices do not need to run the core.
2. **Everything in the browser** (core compiled to WebAssembly, the server only stores
   files). No delay at all and it would work offline. Against it: the core reads and writes
   files and the network directly in many places, two devices would not see the same state,
   MCP would have nothing to talk to, and phones would carry all the work.
3. **Streaming the Windows app** (a Windows machine on Proxmox, shown by remote desktop). No
   change to the code. Against it: needs a Windows license and a graphics card in the server
   for usable 3D, and the interface is not usable on a phone.

## 11. Risks

| Risk | Answer |
|---|---|
| Editing feels slow over Wi-Fi or VPN | Measured in stage 0, before anything else is built |
| Large homes are too much for the phone's memory | Measured in stage 0; smaller textures for the viewer if needed |
| The name is reachable from the internet because nginx also serves public pages | nginx allows only the home network and the VPN for this name; checked in stage 0 from the phone without Wi-Fi and VPN |
| Splitting off `msh-host` breaks the Windows app | Stage 1 changes nothing visible and is checked with the existing tests, `check.ps1` and `perf.ps1` |
| Two versions of a home, one on the PC and one on the server | Accepted by the user; the start page shows dates, an upload never replaces without asking |

## 12. Left to the builder

Web framework and message format, the layout of the modules, the replacement keys for
`Ctrl+N` and `Ctrl+W`, the way the Linux program is built (CI
or a container on the PC), the look of the start page and the viewer within the existing
design. `docs/ARCHITECTURE.md` gets the changed decision D4: the desktop app stays Windows
only, the server runs on Linux (x86-64).

## 13. Results of stage 0

Measured on 2026-12-20 with the reference home (121 walls, 40 rooms, 291 pieces, 53 MB) on the
home server behind the reverse proxy.

| Measured | Target | Value | Verdict |
|---|---|---|---|
| Edit until the plan shows it, PC in the home network | 50 ms | 13 to 21 ms, with the next frame at most about 37 ms | Reached |
| The same on a laptop in the home Wi-Fi | 50 ms | about 44 ms, **computed** (PC, plus the slower round trip of the phone in the Wi-Fi, 10 instead of 4 ms) | Reached, by a small margin |
| The same through the VPN | 150 ms | 43 to about 150 ms, **computed** from round trips of 9 to 118 ms | Reached, at the limit on a slow connection |
| Phone: 3D view | 30 images per second | 97 to 118 (low quality), 72 (high); 20 in one run through the VPN | Reached; the slow run is not explained |
| Phone: home shown again | 5 s through the VPN | 3.9 s Wi-Fi; 4.6, 5.0 and 12.6 s VPN | Reached except in the same slow run |
| Phone: home shown the first time through the VPN | 20 s | **Not measured**: the browser still had the files. 59.5 MB in 546 requests, so 20 s need at least 25 Mbit/s | Open |
| Phone: installing as a web app | Without address bar | Not tried yet | Open |

- **Compared with the Windows app** (debug core, same home and PC): the 3D view is complete
  343 ms after moving a wall in the browser and 409 ms in the Windows app, 68 and 86 ms after
  moving a piece. The windows had different sizes, so this only says that the browser is not
  slower. Nearly all of this time is drawing the 3D view, not the network.
- **By hand** the user finds moving walls and furniture on the PC smooth.
- The phone never lost the 3D view for lack of memory.
- The core runs on Linux. Tried again on 2026-12-21 with all tests: one test expects a Windows
  path, and **PNG and PDF exports leave out all texts** without a message, because the font
  library looks for Arial. Stage 1 fixes both.
- Without Wi-Fi and VPN the phone does not reach the page (checked by the user).
- The phone viewer of section 6.3 was tried in the prototype; the wishes of the user from that
  are part of the section now.

**Recommendation: go on with stage 1.** For stage 3, the first load through the VPN is the one
risk left: smaller textures and models for the viewer, or loading the visible level first.

## 14. Results of stage 1

Done on 2026-12-21. Everything except the desktop app builds and passes its tests on Linux; the
open homes and all that goes with them are in `msh-host`, which does not know Tauri. The Windows
app is a shell around it and looks and works as before: it finds the same libraries, categories
and recovery copies as the version before.

Speed of the Windows app before > after, release builds, in ms from the start of an edit
(medians; reference home 3 runs each, example home 15 runs each, alternating):

| Edit | Reference home: shown | 3D view drawn | Example home: shown | 3D view drawn |
|---|---|---|---|---|
| Move a wall | 402 > 404 | 376 > 373 | 74 > 73 | 48 > 47 |
| Color a wall side | 400 > 394 | 368 > 366 | 56 > 56 | 34 > 35 |
| Move a piece of furniture | 88 > 82 | 75 > 69 | 44 > 46 | 27 > 30 |
| Resize a piece of furniture | 101 > 89 | 70 > 70 | 44 > 45 | 29 > 30 |
| Color a floor | 236 > 243 | 211 > 214 | 45 > 47 | 29 > 29 |
| Undo | 234 > 230 | 206 > 205 | 42 > 41 | 27 > 28 |
| Redo | 230 > 230 | 204 > 201 | 42 > 41 | 27 > 28 |

The core itself needs 2 to 7 ms as before. Only moving a piece in the small example home was
slower in all three series (about 3 ms until the 3D view is drawn). The time is lost in the
window while drawing, with the same frontend and the same data; the cause was not found, and
the larger reference home does not show it.

## 15. Results of stage 2

Done on 2026-12-21: server, start page, full editor in the browser, installable page, package and
update. Not in the browser yet, and therefore not offered there: imports, library editor, exports,
printing, photos, videos and the separate 3D window (stage 4), the phone viewer (stage 3).

Tried with the Linux package in a container, in Edge, with a copy of the reference home:

- Two browsers with the same home get each other's changes. After a restart of the server with
  unsaved changes both come back by themselves, still unsaved. When the server is silent the
  editor says so after at most 40 s and comes back when it answers again.
- The home saved on the server is read by the original Sweet Home 3D with the same content.
- Edge regards the page as installable. Without the server it shows the page that says so.
- Installation, update and going back from a version that does not run, with systemd and the
  restricted key. An update takes 3 s, building the package about 2 minutes.

Speed with the server on the same PC, in ms from the start of an edit (medians of 10):

| Edit, reference home | Browser: plan drawn | 3D view drawn | Windows app: plan drawn | 3D view drawn |
|---|---|---|---|---|
| Move a wall | 20 | 395 | 19 | 383 |
| Color a wall side | 10 | 359 | 10 | 384 |
| Move a piece of furniture | 22 | 72 | 27 | 72 |
| Resize a piece of furniture | 19 | 71 | 29 | 70 |
| Color a floor | 13 | 211 | 21 | 229 |
| Undo | 12 | 210 | 13 | 214 |
| Redo | 10 | 212 | 12 | 235 |

The browser is not slower than the Windows app; the network adds its round trip. The Windows app
is as fast as after stage 1.

## 16. Results of stage 3

Done on 2026-12-22: the viewer of section 6.3. The visit starts in the middle of the ground floor
until somebody puts the person elsewhere or the home has a stored visitor. Guides are not drawn on
its plan. Pictures are at most 1024 pixels large in the viewer; the floor plan behind the walls
keeps its full size.

Tried in Edge with an imitated phone (touch, 412 × 830 and across) and a copy of the reference
home; afterwards the user tried it on the real phone, without problems:

- Plan, 3D view and visit by touch; a finger that is taken away by a call or by switching the view
  does not leave the stick pushed.
- An edit made elsewhere shows on the phone, and neither its camera nor its level moves the view of
  the phone. The server refuses edits of a viewer.
- After a restart of the server the viewer comes back with the same level, view and position. A
  renamed home keeps running, a deleted one leads back to the list.
- A page that is loaded again shows the same level, view and person. Files that do not arrive while
  the connection is away are asked for again for about a minute. The picture comes back after the
  phone took the graphics card away.

| Reference home, all loaded | Before (stage 0) | Viewer |
|---|---|---|
| First time | 59.5 MB in 546 requests | 9.8 MB in 478 requests |
| Again | | 0.1 MB, the rest comes from the browser |
| First time at 20 Mbit/s and 40 ms (limited by Edge) | | home shown after 1.1 s, complete after 7.7 s |

The figures before are from the real phone, the others from Edge. The editor gains from the shared
addresses too: 24 MB of equal pictures are no longer loaded twice, it loads 33 MB.

## 17. Results of stage 4

Done on 2026-12-23: imports and libraries in the browser (sections 6.2 and 7.4). Exports, printing,
photos, videos and the separate 3D window stay with the Windows app.

Tried in Edge with two browsers on one home:

- A library, an OBJ model with material and texture, a VRML model, a texture dropped onto the
  catalog and a background image. The other browser shows them without loading the page again.
- The free online sources are listed, own catalog servers are not. Downloading an item was not
  tried, only its way from the temporary folder into the library (tests).
- Without a connection an import ends with a message and changes nothing.

Textures in folders of their own (`textures/wood.png`) arrive without the folder; the import now
looks right next to the model as well. This also helps the Windows app.

## 18. Results of stage 5

Done on 2026-12-25: MCP at `/mcp` of the server (section 7.6), without sessions. No service, container
or program is added; it is part of `msh-server`.

Tried with Claude Code 2.1.346 against a server with an empty data folder:

- It built a small house from one request, with walls, rooms, a door, a window, a bed and a model it uploaded from the
  PC first, looked at the plan and saved. No tool reported an error. The original Sweet Home 3D reads the
  file with the same content.
- A command of 90 seconds behind nginx arrives. Without the early start of the answer Claude Code
  would give up after 60 seconds.
- An open editor shows each change and follows Claude's camera; a viewer shows the changes and stays
  where it is. The image of the 3D view arrives after about 2 seconds, also from a tab in the
  background or with the 3D view minimized.
- Claude Code asks for the protocol of 2026-07-28 first, gets 400 and goes on with that of 2025-11-25.
