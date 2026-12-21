// The editor with a home of the server.

import { useEffect } from "react";
import App from "../App";
import { errorText } from "../errorText";
import { t } from "../i18n";
import { useStore } from "../store";
import { tell } from "../ui/ask";
import { LOST } from "./connection";
import { onServerEvent, startSession, useSession } from "./session";

export default function Editor({ home }: { home: string }) {
  // After the effects of App, which listens to the changes of the home by then
  useEffect(() => {
    const stops = [
      startSession(home, () => useStore.getState().opened),
      onServerEvent("home-replaced", () =>
        useStore
          .getState()
          .setNotice(
            t("The home was replaced. The previous one is in the backup folder of the server."),
          ),
      ),
    ];
    return () => {
      for (const stop of stops) stop();
    };
  }, [home]);

  // The message about a change that could not be sent is over with the connection back
  const online = useSession((s) => s.connection === "online");
  useEffect(() => {
    if (online && useStore.getState().error === errorText(LOST)) useStore.getState().clearError();
  }, [online]);

  // A home that is deleted or cannot be opened: back to the list
  const gone = useSession((s) => s.gone);
  useEffect(() => {
    if (!gone) return;
    const name = useSession.getState().home ?? home;
    const text =
      gone.reason === "deleted"
        ? t('"{name}" was deleted. It is in the backup folder of the server.', { name })
        : errorText(gone.error ?? gone.reason);
    void tell(t("The home cannot be shown"), text).then(() => window.location.assign("/"));
  }, [gone, home]);

  // A file dropped beside a place for files would replace the page
  useEffect(() => {
    const ignore = (e: DragEvent) => {
      if (e.defaultPrevented || !e.dataTransfer?.types.includes("Files")) return;
      e.preventDefault();
      e.dataTransfer.dropEffect = "none";
    };
    window.addEventListener("dragover", ignore);
    window.addEventListener("drop", ignore);
    return () => {
      window.removeEventListener("dragover", ignore);
      window.removeEventListener("drop", ignore);
    };
  }, []);

  return <App />;
}
