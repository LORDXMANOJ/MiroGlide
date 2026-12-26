/**
 * The full-screen desktop. One page, two windows (src-tauri/src/desk):
 * `desk.html` is the wallpaper with the icons, `desk.html#bar` the bar and its panels.
 * In the browser preview both are shown on top of each other.
 */
import React from "react";
import ReactDOM from "react-dom/client";
import "glisse/styles.css";
import "../styles/tokens.css";
import "../styles/base.css";
import "../components/components.css";
import "../shell/shell.css";
import "../sections/apps/apps.css";
import "./desk.css";
import { isTauri } from "../lib/ipc";
import { PhoneProvider } from "../lib/phone";
import { SettingsProvider, useSettings } from "../lib/settings";
import { Bar } from "./Bar";
import { DeskScreen } from "./DeskScreen";

const bar = window.location.hash === "#bar";
document.documentElement.dataset.theme = "dark";
document.documentElement.classList.add(bar ? "is-bar" : "is-desk");
// Nothing here may be dragged or searched like a web page.
document.addEventListener("contextmenu", (e) => e.preventDefault());

function Parts() {
  const { ready } = useSettings();
  if (!ready) return null;
  return (
    <>
      {!bar && <DeskScreen />}
      {(bar || !isTauri) && <Bar />}
    </>
  );
}

ReactDOM.createRoot(document.getElementById("root") as HTMLElement).render(
  <React.StrictMode>
    <SettingsProvider>
      <PhoneProvider>
        <Parts />
      </PhoneProvider>
    </SettingsProvider>
  </React.StrictMode>,
);
