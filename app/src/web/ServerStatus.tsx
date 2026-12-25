// What the editor tells about its server; nothing in the desktop app.

import { t } from "../i18n";
import { platform } from "../platform";
import { useSession } from "./session";
import { useUploads } from "./uploads";

const lostText = () => t("Connection lost – reconnecting…");

/** In the status bar: the connection is lost, or the page is older than the server. */
export function ServerStatus() {
  // A home that is gone has its own message
  const lost = useSession((s) => s.connection === "lost" && s.gone === null);
  const outdated = useSession((s) => s.outdated);
  if (!platform.can.server) return null;
  if (lost) {
    return (
      <span className="server-status lost" role="alert">
        {lostText()}
      </span>
    );
  }
  if (!outdated) return null;
  return (
    <span className="server-status" role="status">
      {t("A new version is available.")}
      <button
        type="button"
        className="link-button"
        title={t("Nothing is lost: the server keeps the state of the home")}
        onClick={() => window.location.reload()}
      >
        {t("Reload")}
      </button>
    </span>
  );
}

/** Above everything while files for an import go to the server. */
export function UploadHint() {
  const running = useUploads((s) => s.running > 0);
  return running ? (
    <div className="upload-hint" role="status">
      {t("Uploading…")}
    </div>
  ) : null;
}

/** In place of the plan while the home is not there yet. */
export function ServerHint() {
  const lost = useSession((s) => s.connection === "lost");
  const gone = useSession((s) => s.gone !== null);
  if (gone) return null;
  return (
    <div className="plan-loading" role="status">
      {lost ? lostText() : t("Loading…")}
    </div>
  );
}
