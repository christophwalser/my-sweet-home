// The homes on the server: open, upload, download, rename, duplicate, delete.

import { useCallback, useEffect, useRef, useState } from "react";
import { errorText } from "../errorText";
import { followLanguage, formatDateTime, t } from "../i18n";
import ContextMenu, { type MenuItem } from "../plan2d/ContextMenu";
import AskDialog from "../ui/AskDialog";
import Icon from "../ui/Icon";
import { initTheme } from "../ui/uiStore";
import { choosePage, viewerHere } from "./device";
import {
  deleteHome,
  downloadHome,
  duplicateHome,
  formatSize,
  newHome,
  renameHome,
  uploadHome,
} from "./homeActions";
import { homeAddress, homes, type ListedHome } from "./homes";
import "../App.css";
import "./start.css";

/** Pause before asking again a server that did not answer */
const RETRY_MS = 5000;

export default function StartPage() {
  const [list, setList] = useState<ListedHome[] | null>(null);
  const [lost, setLost] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState<string | null>(null);
  const [menu, setMenu] = useState<{ x: number; y: number; home: ListedHome } | null>(null);
  const [dropping, setDropping] = useState(false);
  const picker = useRef<HTMLInputElement>(null);
  const [viewer, setViewer] = useState(viewerHere);

  const read = useCallback(async () => {
    try {
      const found = await homes.list();
      setList(found.sort((a, b) => b.modified - a.modified));
      setLost(null);
    } catch (e) {
      setLost(errorText(e));
    }
  }, []);

  useEffect(() => {
    document.title = "My Sweet Home";
    const stops = [initTheme(), followLanguage()];
    void read();
    // Homes may have changed while another tab was used
    const seen = () => {
      if (!document.hidden) void read();
    };
    window.addEventListener("focus", seen);
    document.addEventListener("visibilitychange", seen);
    return () => {
      window.removeEventListener("focus", seen);
      document.removeEventListener("visibilitychange", seen);
      for (const stop of stops) stop();
    };
  }, [read]);

  useEffect(() => {
    if (!lost) return;
    const timer = setInterval(() => void read(), RETRY_MS);
    return () => clearInterval(timer);
  }, [lost, read]);

  /** Runs an action, shows its error and reads the list again. */
  const act = async (action: () => Promise<string | null>, doing: string | null = null) => {
    setError(null);
    setBusy(doing);
    let done: string | null = null;
    try {
      done = await action();
    } catch (e) {
      setError(errorText(e));
    }
    setBusy(null);
    await read();
    return done;
  };

  const create = async () => {
    const name = await act(newHome);
    if (name !== null) window.location.assign(homeAddress(name));
  };

  const upload = async (files: File[]) => {
    for (const file of files) {
      const doing = t("Uploading {file}…", { file: file.name });
      if ((await act(() => uploadHome(file), doing)) === null) return;
    }
  };

  const entries = (home: ListedHome): MenuItem[] => [
    { label: t("Open"), action: () => window.location.assign(homeAddress(home.name)) },
    { separator: true },
    { label: t("Rename…"), action: () => void act(() => renameHome(home)) },
    { label: t("Duplicate"), action: () => void act(() => duplicateHome(home.name)) },
    { label: t("Download"), action: () => void act(() => downloadHome(home.name)) },
    { separator: true },
    { label: t("Delete…"), danger: true, action: () => void act(() => deleteHome(home)) },
  ];

  const hasFiles = (e: React.DragEvent) => !viewer && e.dataTransfer.types.includes("Files");

  return (
    // biome-ignore lint/a11y/noStaticElementInteractions: files can be dropped anywhere
    <div
      className={`start${dropping ? " dropping" : ""}`}
      onDragOver={(e) => {
        if (!hasFiles(e)) return;
        e.preventDefault();
        setDropping(true);
      }}
      onDragLeave={(e) => {
        if (!e.currentTarget.contains(e.relatedTarget as Node | null)) setDropping(false);
      }}
      onDrop={(e) => {
        if (!hasFiles(e)) return;
        e.preventDefault();
        setDropping(false);
        void upload([...e.dataTransfer.files]);
      }}
    >
      <div className="start-page">
        <header className="start-header">
          <h1>My Sweet Home</h1>
          {!viewer && (
            <>
              <button type="button" className="primary" onClick={() => void create()}>
                <Icon name="new" size={16} />
                {t("New home…")}
              </button>
              <button type="button" onClick={() => picker.current?.click()}>
                <Icon name="export" size={16} />
                {t("Upload…")}
              </button>
              <input
                ref={picker}
                type="file"
                accept=".sh3d"
                multiple
                hidden
                onChange={(e) => {
                  const files = [...(e.currentTarget.files ?? [])];
                  // The same file can be chosen again
                  e.currentTarget.value = "";
                  void upload(files);
                }}
              />
            </>
          )}
        </header>

        {error && (
          <p className="start-message error" role="alert">
            <span>{error}</span>
            <button
              type="button"
              className="error-close"
              onClick={() => setError(null)}
              title={t("Dismiss")}
              aria-label={t("Dismiss")}
            >
              <Icon name="close" size={16} />
            </button>
          </p>
        )}
        {lost && (
          <p className="start-message" role="status">
            {lost}
          </p>
        )}
        {busy && (
          <p className="start-message" role="status">
            {busy}
          </p>
        )}

        {list && list.length === 0 && (
          <div className="start-empty">
            <p>{t("There are no homes on the server yet.")}</p>
            {!viewer && (
              <p className="muted">
                {t("Create one, or drop a file (.sh3d) from your computer here.")}
              </p>
            )}
          </div>
        )}
        {list && list.length > 0 && (
          <ul className="start-list" aria-label={t("Homes")}>
            {list.map((home) => (
              <li key={home.name}>
                <a href={homeAddress(home.name)}>{home.name}</a>
                {home.unsaved && <span className="start-unsaved">{t("unsaved changes")}</span>}
                <span className="start-date">{formatDateTime(new Date(home.modified))}</span>
                <span className="start-size">{formatSize(home.size)}</span>
                {!viewer && (
                  <button
                    type="button"
                    className="start-more"
                    aria-haspopup="menu"
                    title={t("More")}
                    aria-label={t('More for "{name}"', { name: home.name })}
                    onClick={(e) => {
                      const { right, bottom } = e.currentTarget.getBoundingClientRect();
                      setMenu({ x: right, y: bottom + 2, home });
                    }}
                  >
                    <Icon name="more" size={18} />
                  </button>
                )}
              </li>
            ))}
          </ul>
        )}
        <p className="start-page-choice">
          <button
            type="button"
            className="link-button"
            onClick={() => {
              choosePage(viewer ? "editor" : "viewer");
              setViewer(!viewer);
            }}
          >
            {viewer
              ? t("Open homes in the editor on this device")
              : t("Only view homes on this device")}
          </button>
        </p>
      </div>
      {menu && (
        <ContextMenu
          x={menu.x}
          y={menu.y}
          fixed
          onClose={() => setMenu(null)}
          items={entries(menu.home)}
        />
      )}
      <AskDialog />
    </div>
  );
}
