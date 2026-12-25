import { type MouseEvent, type ReactNode, useLayoutEffect, useState } from "react";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { History, Minus, Moon, Square, Sun, X } from "lucide-react";
import { Info } from "./Details";
import { isTauriRuntime } from "@/lib/utils";
import { useCyphesStore } from "@/store/useCyphesStore";

const THEME_KEY = "why.node.appearance";
function Appearance() {
  const [dark, setDark] = useState(() => {
    try {
      return localStorage.getItem(THEME_KEY) === "dark";
    } catch {
      return false;
    }
  });
  useLayoutEffect(() => {
    document.documentElement.dataset.theme = dark ? "dark" : "light";
    document.querySelector('meta[name="theme-color"]')?.setAttribute("content", dark ? "#101112" : "#ffffff");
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
  network: ReactNode;
  activity: ReactNode;
  link: "starting" | "online" | "offline";
}

export function TitleBar({ network, activity, link }: TitleBarProps) {
  const nodeStatus = useCyphesStore((state) => state.nodeStatus);
  const isNativeApp = isTauriRuntime();
  const usesNativeMacControls = isNativeApp && /Macintosh|Mac OS X/.test(window.navigator.userAgent);
  const status = !isNativeApp ? "preview" : nodeStatus === "online" ? link : nodeStatus;
  const label = { online: "Online", offline: "Offline", starting: "Connecting", error: "Connection error", preview: "Preview" }[
    status
  ];

  async function windowAction(action: "minimize" | "maximize" | "close") {
    if (!isTauriRuntime()) return;
    const window = getCurrentWindow();
    if (action === "minimize") await window.minimize();
    if (action === "maximize") await window.toggleMaximize();
    if (action === "close") await window.close();
  }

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
      {isNativeApp && !usesNativeMacControls && (
        <div className="window-controls">
          <button
            aria-label="Minimize"
            className="icon"
            onClick={() => void windowAction("minimize")}
            type="button"
          >
            <Minus size={14} />
          </button>
          <button
            aria-label="Maximize"
            className="icon"
            onClick={() => void windowAction("maximize")}
            type="button"
          >
            <Square size={12} />
          </button>
          <button
            aria-label="Close"
            className="icon"
            onClick={() => void windowAction("close")}
            type="button"
          >
            <X size={14} />
          </button>
        </div>
      )}
    </header>
  );
}
