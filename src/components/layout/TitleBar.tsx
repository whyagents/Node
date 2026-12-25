import { type MouseEvent, type ReactNode, useLayoutEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { History, Moon, Sun } from "lucide-react";
import { Info } from "./Details";
import { isTauriRuntime } from "@/lib/utils";
import { useCyphesStore } from "@/store/useCyphesStore";

// Dark unless this computer chose light. index.html reads the same key before the first paint.
const THEME_KEY = "why.node.appearance";
function Appearance() {
  const [dark, setDark] = useState(() => {
    try {
      return localStorage.getItem(THEME_KEY) !== "light";
    } catch {
      return true;
    }
  });
  useLayoutEffect(() => {
    document.documentElement.dataset.theme = dark ? "dark" : "light";
    document.querySelector('meta[name="theme-color"]')?.setAttribute("content", dark ? "#101112" : "#ffffff");
    // The window's own colour, which shows at the edges while resizing and when the app opens.
    if (isTauriRuntime()) invoke("set_look", { light: !dark }).catch(() => {});
  }, [dark]);

  return (
    <button
      type="button"
      className="icon"
      title={dark ? "Use light mode" : "Use dark mode"}
      aria-pressed={dark}
      aria-label="Dark mode"
      onClick={() => {
        setDark(!dark);
        try {
          localStorage.setItem(THEME_KEY, dark ? "light" : "dark");
        } catch {
          /* Keep this session usable if storage is unavailable. */
        }
      }}
    >
      {dark ? <Sun size={19} /> : <Moon size={19} />}
    </button>
  );
}

interface TitleBarProps {
  balance: ReactNode;
  network: ReactNode;
  activity: ReactNode;
  link: "starting" | "online" | "offline";
}

// The logo and the controls sit on the main view itself. Their strip moves the window.
export function TitleBar({ balance, network, activity, link }: TitleBarProps) {
  const nodeStatus = useCyphesStore((state) => state.nodeStatus);
  const isNativeApp = isTauriRuntime();
  const status = !isNativeApp ? "preview" : nodeStatus === "online" ? link : nodeStatus;
  const label = { online: "Online", offline: "Offline", starting: "Connecting", error: "Connection error", preview: "Preview" }[
    status
  ];

  function startWindowDrag(event: MouseEvent<HTMLElement>) {
    if (!isTauriRuntime() || event.button !== 0) return;
    if ((event.target as HTMLElement).closest("button,dialog")) return;
    void getCurrentWindow().startDragging();
  }

  return (
    <header className="titlebar" data-tauri-drag-region onMouseDown={startWindowDrag}>
      <span className="wordmark" aria-label="WHY Node" data-tauri-drag-region>
        WHY<span>.</span>
      </span>
      <div className="tools">
        {balance}
        <Info
          label={"Connection · " + label}
          className={"connection " + status}
          trigger={
            <>
              <i />
              {label}
            </>
          }
        >
          {network}
        </Info>
        <span className="divider" />
        <Info label="Recent activity" className="icon" trigger={<History size={21} />}>
          {activity}
        </Info>
        <Appearance />
      </div>
    </header>
  );
}
