import { Component, StrictMode, type ErrorInfo, type ReactNode } from "react";
import { createRoot } from "react-dom/client";
import { invoke } from "@tauri-apps/api/core";
import "./index.css";
import { App } from "./App";

function logToHost(msg: string) {
  try {
    if ("__TAURI_INTERNALS__" in window) {
      void invoke("log_frontend", { msg });
    }
  } catch {
    // ignore
  }
}

window.addEventListener("error", (e) => {
  logToHost(`window.error: ${e.message} at ${e.filename}:${e.lineno}`);
});
window.addEventListener("unhandledrejection", (e) => {
  logToHost(`unhandledrejection: ${String(e.reason)}`);
});

class ErrorBoundary extends Component<
  { children: ReactNode },
  { error: Error | null }
> {
  state: { error: Error | null } = { error: null };
  static getDerivedStateFromError(error: Error) {
    return { error };
  }
  componentDidCatch(error: Error, info: ErrorInfo) {
    logToHost(`React ErrorBoundary: ${error.message}\n${info.componentStack}`);
  }
  render() {
    if (this.state.error) {
      return (
        <div className="h-full p-8 bg-[#212121] text-[#ecece9] font-mono text-xs whitespace-pre-wrap">
          Erreur UI : {this.state.error.message}
          {"\n"}
          {this.state.error.stack}
        </div>
      );
    }
    return this.props.children;
  }
}

logToHost("main.tsx booting");
createRoot(document.getElementById("root")!).render(
  <StrictMode>
    <ErrorBoundary>
      <App />
    </ErrorBoundary>
  </StrictMode>
);
