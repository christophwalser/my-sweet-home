// The pages of the server: the list of homes, or the editor with the home of the address.

import { lazy } from "react";
import { homeOfAddress } from "./homes";
import StartPage from "./StartPage";

// Makes the page installable as an app; browsers allow it on secure pages only
if ("serviceWorker" in navigator) {
  navigator.serviceWorker.register("/sw.js").catch((e) => console.warn("no service worker", e));
}

const Editor = lazy(() => import("./Editor"));

export default function WebApp() {
  const home = homeOfAddress(window.location.pathname);
  return home === null ? <StartPage /> : <Editor home={home} />;
}
