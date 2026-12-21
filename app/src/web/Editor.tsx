// The editor with a home of the server.

import { useEffect } from "react";
import App from "../App";
import { useStore } from "../store";
import { startSession } from "./session";

export default function Editor({ home }: { home: string }) {
  // After the effects of App, which listens to the changes of the home by then
  useEffect(() => startSession(home, () => useStore.getState().opened), [home]);
  return <App />;
}
