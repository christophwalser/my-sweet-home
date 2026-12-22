// The viewer for phones: plan, 3D view and virtual visit of a home on the server. Looking only;
// level, view and position belong to this device.

import { useEffect } from "react";
import { HOME_CHANGED_EVENT, setResourceBase } from "../api";
import ErrorBoundary from "../ErrorBoundary";
import type { HomeUpdate } from "../homePatch";
import { followLanguage, t } from "../i18n";
import { applyUpdate, useStore } from "../store";
import AskDialog from "../ui/AskDialog";
import Icon from "../ui/Icon";
import { initTheme } from "../ui/uiStore";
import View3D from "../view3d/View3D";
import { ServerHint, ServerStatus } from "../web/ServerStatus";
import { onServerEvent, useSession } from "../web/session";
import { useHomeOfServer } from "../web/useHomeOfServer";
import { startPerson } from "./personOnPlan";
import { fingersOfTheirOwn } from "./touch";
import ViewerPlan from "./ViewerPlan";
import { comeBack, keepMode, keepPlace, type Mode, useViewer } from "./viewerStore";
import "../App.css";
import "./viewer.css";

// A small screen does not show more, and the way through a VPN is slow
setResourceBase("/small");

export default function ViewerApp({ home }: { home: string }) {
  const opened = useStore((s) => s.opened);
  const selectedLevel = useStore((s) => s.selectedLevel);
  const name = useSession((s) => s.home) ?? home;
  const mode = useViewer((s) => s.mode);
  const { selectLevel } = useStore.getState();

  useEffect(() => {
    const stops = [
      initTheme(),
      followLanguage(),
      keepMode(),
      onServerEvent<HomeUpdate>(HOME_CHANGED_EVENT, applyUpdate),
      // Where the visit stopped: shown in the plan, and the next visit starts there
      useStore.subscribe((s, before) => {
        if (s.visitorPose && s.visitorPose !== before.visitorPose) {
          useViewer.setState({ person: { ...s.visitorPose } });
        }
      }),
    ];
    return () => {
      for (const stop of stops) stop();
    };
  }, []);
  useEffect(() => {
    if (!useStore.getState().opened) comeBack(home);
    const leave = () => {
      if (document.hidden) keepPlace(useSession.getState().home ?? home);
    };
    // Before the page goes; a hidden page may end without another word
    document.addEventListener("visibilitychange", leave);
    return () => document.removeEventListener("visibilitychange", leave);
  }, [home]);
  useHomeOfServer(home, "viewer");

  useEffect(() => {
    document.title = name;
  }, [name]);

  const person = useViewer((s) => s.person);
  useEffect(() => {
    if (opened && !person) useViewer.setState({ person: startPerson(opened) });
  }, [opened, person]);

  const levels = [...(opened?.home.levels ?? [])].sort(
    (a, b) =>
      a.attrs.elevation - b.attrs.elevation ||
      (a.attrs.elevation_index ?? 0) - (b.attrs.elevation_index ?? 0),
  );
  const modes: [Mode, string][] = [
    ["plan", t("Plan")],
    ["aerial", t("3D view")],
    ["observer", t("Virtual visit")],
  ];

  return (
    <div className={`viewer viewer-${mode}`} {...fingersOfTheirOwn}>
      <header>
        <a href="/" aria-label={t("Back to the list of homes")}>
          <Icon name="chevleft" size={22} />
        </a>
        <h1>{name}</h1>
      </header>
      <main>
        {/* The 3D view stays loaded behind the plan: switching back takes no time */}
        <section className="view3d" style={{ visibility: mode === "plan" ? "hidden" : "visible" }}>
          <ErrorBoundary name={t("3D view")} resetKey={opened}>
            <View3D viewer />
          </ErrorBoundary>
        </section>
        {mode === "plan" && (
          <ErrorBoundary name={t("Plan")} resetKey={opened}>
            <ViewerPlan />
          </ErrorBoundary>
        )}
        <div className="viewer-messages">
          {opened && <ServerStatus />}
          {opened && mode === "plan" && (
            <p>{t("Tap: put the person there · drag the dot: turn it")}</p>
          )}
        </div>
        {!opened && <ServerHint />}
      </main>
      <nav>
        {levels.length > 1 && (
          <div className="viewer-levels">
            {levels.map((l) => (
              <button
                key={l.attrs.id}
                type="button"
                aria-pressed={l.attrs.id === selectedLevel}
                onClick={() => selectLevel(l.attrs.id)}
              >
                {l.attrs.name}
              </button>
            ))}
          </div>
        )}
        <div className="viewer-modes">
          {modes.map(([id, label]) => (
            <button
              key={id}
              type="button"
              aria-pressed={id === mode}
              onClick={() => useViewer.setState({ mode: id })}
            >
              {label}
            </button>
          ))}
        </div>
      </nav>
      <AskDialog />
    </div>
  );
}
