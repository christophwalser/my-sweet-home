// The editor with a home of the server.

import { useEffect } from "react";
import App from "../App";
import { errorText } from "../errorText";
import { t } from "../i18n";
import { useStore } from "../store";
import { LOST } from "./connection";
import { onServerEvent, useSession } from "./session";
import { useHomeOfServer } from "./useHomeOfServer";

export default function Editor({ home }: { home: string }) {
  // After the effects of App, which listens to the changes of the home by then
  useHomeOfServer(home, "editor");
  useEffect(
    () =>
      onServerEvent("home-replaced", () =>
        useStore
          .getState()
          .setNotice(
            t("The home was replaced. The previous one is in the backup folder of the server."),
          ),
      ),
    [],
  );

  // The message about a change that could not be sent is over with the connection back
  const online = useSession((s) => s.connection === "online");
  useEffect(() => {
    if (online && useStore.getState().error === errorText(LOST)) useStore.getState().clearError();
  }, [online]);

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
