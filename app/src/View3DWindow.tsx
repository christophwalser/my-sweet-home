// Root of the separate 3D window: only the 3D view of the home open in the main window.

import { useEffect, useState } from "react";
import { api } from "./api";
import ErrorBoundary from "./ErrorBoundary";
import { listenView3DActions, syncUiState } from "./layout/view3dWindow";
import { applyHome, subscribeToHomeChanges, useStore } from "./store";
import AskDialog from "./ui/AskDialog";
import { enableDialogDragging } from "./ui/dialogDragging";
import { type DialogName, initTheme, useUi } from "./ui/uiStore";
import View3D from "./view3d/View3D";
import { isViewAction, runViewAction } from "./view3d/view3dBridge";
import { ServerStatus } from "./web/ServerStatus";
import "./App.css";
import { followLanguage, t } from "./i18n";
import { platform } from "./platform";
import { followPreferences } from "./preferences";

/** Fills the screen with the page; the desktop app can maximize its window. */
function FullScreenButton() {
  const [full, setFull] = useState(false);
  useEffect(() => {
    const follow = () => setFull(document.fullscreenElement !== null);
    document.addEventListener("fullscreenchange", follow);
    return () => document.removeEventListener("fullscreenchange", follow);
  }, []);
  const toggle = () =>
    full ? document.exitFullscreen() : document.documentElement.requestFullscreen();
  return (
    <button type="button" onClick={() => void toggle().catch(() => {})}>
      {full ? t("Exit full screen") : t("Full screen")}
    </button>
  );
}

export default function View3DWindow() {
  const opened = useStore((s) => s.opened);
  const viewMode = useStore((s) => s.viewMode);
  const selectedLevel = useStore((s) => s.selectedLevel);
  const { setViewMode, selectLevel } = useStore.getState();

  // Theme, movable dialogs and the actions of the main window's menus
  useEffect(() => {
    const stopTheme = initTheme();
    const stopPreferences = followPreferences();
    const stopLanguage = followLanguage();
    const stopDragging = enableDialogDragging();
    const stopActions = listenView3DActions((action) => {
      const ui = useUi.getState();
      if (action === "shadows") ui.setShadows(!ui.shadows);
      else if (action === "roofs") ui.setRoofs(!ui.roofs);
      else if (isViewAction(action)) runViewAction(action);
      else ui.openDialog(action as DialogName);
    });
    return () => {
      stopTheme();
      stopPreferences();
      stopLanguage();
      stopDragging();
      stopActions();
    };
  }, []);

  useEffect(() => {
    const unsubscribe = subscribeToHomeChanges();
    api
      .currentHome()
      .then((current) => {
        if (current) applyHome(current);
      })
      .catch(() => {});
    return () => {
      void unsubscribe.then((off) => off());
    };
  }, []);

  // Take over the level and view mode of the main window. Not before the home is there: it brings
  // its own ones, and the main window would follow them.
  const loaded = opened !== null;
  useEffect(() => (loaded ? syncUiState(true) : undefined), [loaded]);

  const levels = [...(opened?.home.levels ?? [])].sort(
    (a, b) =>
      a.attrs.elevation - b.attrs.elevation ||
      (a.attrs.elevation_index ?? 0) - (b.attrs.elevation_index ?? 0),
  );

  return (
    <div className="view3d-window">
      <header className="toolbar">
        <fieldset className="segmented" aria-label={t("3D view")}>
          <button
            type="button"
            className={viewMode === "aerial" ? "active" : ""}
            onClick={() => setViewMode("aerial")}
          >
            {t("Aerial view")}
          </button>
          <button
            type="button"
            className={viewMode === "observer" ? "active" : ""}
            onClick={() => setViewMode("observer")}
          >
            {t("Virtual visit")}
          </button>
        </fieldset>
        {levels.length > 1 && (
          <label className="tool-option">
            {t("Level")}
            <select
              value={selectedLevel ?? ""}
              onChange={(e) => selectLevel(e.currentTarget.value)}
            >
              {levels.map((l) => (
                <option key={l.attrs.id} value={l.attrs.id}>
                  {l.attrs.name}
                </option>
              ))}
            </select>
          </label>
        )}
        <span className="spacer" />
        <ServerStatus />
        {!opened && (
          <span className="muted">{platform.can.server ? t("Loading…") : t("No home open")}</span>
        )}
        {platform.can.server && <FullScreenButton />}
      </header>
      <section className="view3d">
        <ErrorBoundary name={t("3D view")} resetKey={opened}>
          <View3D />
        </ErrorBoundary>
      </section>
      <AskDialog />
    </div>
  );
}
