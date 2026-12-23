// The pages of the server: the list of homes, or the home of the address in the editor or, on
// phones, in the viewer.

import { lazy, useState } from "react";
import { viewerHere } from "./device";
import { homeOfAddress } from "./homes";
import StartPage from "./StartPage";

// Makes the page installable as an app; browsers allow it on secure pages only
if ("serviceWorker" in navigator) {
  navigator.serviceWorker.register("/sw.js").catch((e) => console.warn("no service worker", e));
}

// Each device loads only its own page
const Editor = lazy(() => import("./Editor"));
const Viewer = lazy(() => import("../viewer/ViewerApp"));

export default function WebApp() {
  const home = homeOfAddress(window.location.pathname);
  const [viewer] = useState(viewerHere);
  if (home === null) return <StartPage />;
  return viewer ? <Viewer home={home} /> : <Editor home={home} />;
}
