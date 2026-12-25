import { useEffect } from "react";
import { errorText } from "../errorText";
import { t } from "../i18n";
import type { Role } from "../platform/types";
import { useStore } from "../store";
import { tell } from "../ui/ask";
import { startSession, useSession } from "./session";

/**
 * Opens a home of the server for a page and keeps the connection. The page listens to the
 * changes of the home already, and shows questions (`AskDialog`).
 */
export function useHomeOfServer(home: string, role: Role): void {
  useEffect(() => startSession(home, () => useStore.getState().opened, role), [home, role]);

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
}
