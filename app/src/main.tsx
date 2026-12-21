import React, { lazy, Suspense } from "react";
import ReactDOM from "react-dom/client";
import { platform } from "./platform";

// The browser loads the list of homes without the editor
const Root = lazy(() =>
  platform.kind === "web" ? import("./web/WebApp") : import("./DesktopApp"),
);

ReactDOM.createRoot(document.getElementById("root") as HTMLElement).render(
  <React.StrictMode>
    <Suspense>
      <Root />
    </Suspense>
  </React.StrictMode>,
);
