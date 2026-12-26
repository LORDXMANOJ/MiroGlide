import React from "react";
import ReactDOM from "react-dom/client";
import "glisse/styles.css";
import "./styles/tokens.css";
import "./styles/base.css";
import "./components/components.css";
import "./shell/shell.css";
import App from "./App";

// Dark glass is the default look; glisse reads data-theme for its controls.
document.documentElement.dataset.theme = "dark";

ReactDOM.createRoot(document.getElementById("root") as HTMLElement).render(
  <React.StrictMode>
    <App />
  </React.StrictMode>,
);
