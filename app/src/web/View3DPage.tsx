// The separate 3D window of an editor in the browser, with its own connection to the server.

import { useEffect } from "react";
import { t } from "../i18n";
import { useStore } from "../store";
import View3DWindow from "../View3DWindow";
import { startSession, useSession } from "./session";
import { closeWithEditor, keepPlace } from "./windows";

export default function View3DPage({ home }: { home: string }) {
  // After the effects of View3DWindow, which listens to the changes of the home by then
  useEffect(() => startSession(home, () => useStore.getState().opened, "editor"), [home]);

  useEffect(() => {
    window.addEventListener("pagehide", keepPlace);
    const stop = closeWithEditor();
    return () => {
      window.removeEventListener("pagehide", keepPlace);
      stop();
    };
  }, []);

  // The editor tells why the home is gone
  const gone = useSession((s) => s.gone !== null);
  useEffect(() => {
    if (gone) window.close();
  }, [gone]);

  const name = useSession((s) => s.home) ?? home;
  useEffect(() => {
    document.title = `${name} - ${t("3D view")}`;
  }, [name]);

  return <View3DWindow />;
}
