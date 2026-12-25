/** Options of a window opened by the program. */
export type WindowOptions = {
  url: string;
  title: string;
  width: number;
  height: number;
  minWidth: number;
  minHeight: number;
};

/** Another window of the program. */
export type OtherWindow = {
  focus(): Promise<void>;
  close(): Promise<void>;
  onClosed(handler: () => void): void;
};

export type FileFilter = { name: string; extensions: string[] };
export type OpenFileOptions = {
  multiple?: boolean;
  directory?: boolean;
  title?: string;
  filters?: FileFilter[];
  /**
   * Extensions of files that belong to the chosen one, like the textures of a model. The desktop
   * app finds them next to it; in the browser the user chooses them together.
   */
  related?: string[];
  /** Only the page reads the file: the browser does not send it to the server */
  local?: boolean;
};
export type SaveFileOptions = { defaultPath?: string; filters?: FileFilter[] };

/**
 * What differs between the desktop app and the browser. The rest of the frontend knows neither
 * Tauri nor the server.
 */
/** What a window may do: a viewer only looks, the server refuses everything else. */
export type Role = "editor" | "viewer";

export interface Platform {
  kind: "desktop" | "web";
  /** What the program can do here; the interface leaves out what needs more. */
  can: {
    /** Choose files and folders of the machine that runs the core, and write there */
    files: boolean;
    /** Import models, pictures and libraries, and edit the libraries */
    imports: boolean;
    /** Open several windows that know each other */
    windows: boolean;
    /** Show the 3D view in a window of its own */
    view3dWindow: boolean;
    /** Scale the whole window */
    zoom: boolean;
    /** Work with the homes of a server instead of files */
    server: boolean;
  };
  /** Label of this window ("main", "home-2", "view3d-main"). */
  readonly windowLabel: string;
  /**
   * Names of this window and of the one that belongs to it in `by` of the updates; null: every
   * update counts as its own.
   */
  clientIds(): string[] | null;
  role(): Role;
  /** Calls the backend. */
  invoke<T>(
    command: string,
    args?: Record<string, unknown> | Uint8Array,
    options?: { headers: Record<string, string> },
  ): Promise<T>;
  /** Start of the addresses of models and pictures. */
  resourceBase: string;
  /** Events for this window; the result stops listening. */
  listen<T>(event: string, handler: (payload: T) => void): Promise<() => void>;
  /** Events for all windows. */
  listenAll<T>(event: string, handler: (payload: T) => void): Promise<() => void>;
  emitTo(label: string, event: string, payload: unknown): Promise<void>;
  setTitle(title: string): void;
  setZoom(factor: number): void;
  /** Shows this window in front of the others. */
  bringToFront(): Promise<void>;
  closeWindow(): Promise<void>;
  closeAllWindows(): Promise<void>;
  /** `mayClose` is asked before this window closes. */
  onCloseRequested(mayClose: () => Promise<boolean>): Promise<() => void>;
  openWindow(label: string, options: WindowOptions): OtherWindow;
  findWindow(label: string): Promise<OtherWindow | null>;
  /** Asks for one file or folder; null: cancelled. Fails if the file cannot be sent. */
  openFile(options: OpenFileOptions): Promise<string | null>;
  openFiles(options: OpenFileOptions): Promise<string[]>;
  /** Asks where to save; null: cancelled. */
  saveFile(options: SaveFileOptions): Promise<string | null>;
  /** Writes the files into one new temporary folder; returns their paths. */
  storeFiles(files: { name: string; data: Blob }[]): Promise<string[]>;
}
