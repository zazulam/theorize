import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import "./ui/theme.css";
import "./app/app.css";
import "./views/all";
import { App } from "./app/App";

// macOS draws its window buttons over the title bar; elsewhere the window has its own frame.
document.documentElement.dataset.platform = /Mac/.test(navigator.userAgent) ? "mac" : "other";

createRoot(document.getElementById("root")!).render(
  <StrictMode>
    <App />
  </StrictMode>,
);
