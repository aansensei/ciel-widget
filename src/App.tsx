import { useCallback, useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import {
  AlertCircle,
  CalendarClock,
  Folder,
  Maximize2,
  Minimize2,
  Pin,
  PinOff,
  Settings,
  Shuffle,
} from "lucide-react";
import { CielLogo, CrystalDefs, HeroScene } from "./components/CrystalArt";
import { SettingsView } from "./components/SettingsView";
import { QUOTA_PROVIDERS, type AppSnapshot, type ThemeMode } from "./types";

const DAY_NAMES = [
  "Chủ Nhật",
  "Thứ Hai",
  "Thứ Ba",
  "Thứ Tư",
  "Thứ Năm",
  "Thứ Sáu",
  "Thứ Bảy",
];

function formatClock(now: Date): string {
  const day = DAY_NAMES[now.getDay()];
  const hh = String(now.getHours()).padStart(2, "0");
  const mm = String(now.getMinutes()).padStart(2, "0");
  return `${day} ${hh}:${mm}`;
}

export function App() {
  const [snapshot, setSnapshot] = useState<AppSnapshot | null>(null);
  const [view, setView] = useState<"home" | "settings">("home");
  const [clock, setClock] = useState(() => formatClock(new Date()));
  const [hotkeyFeedback, setHotkeyFeedback] = useState<{
    kind: "ok" | "error";
    text: string;
  } | null>(null);

  useEffect(() => {
    const timer = window.setInterval(() => {
      setClock(formatClock(new Date()));
    }, 15000);
    return () => window.clearInterval(timer);
  }, []);

  useEffect(() => {
    let active = true;
    invoke<AppSnapshot>("get_app_state")
      .then((initial) => {
        if (!active) return;
        setSnapshot(initial);
        requestAnimationFrame(() => {
          requestAnimationFrame(() => {
            void invoke("ready_to_show");
          });
        });
      })
      .catch(() => {
        if (active) {
          void invoke("ready_to_show");
        }
      });

    const unlistenState = listen<AppSnapshot>("ciel://state-changed", (ev) => {
      setSnapshot(ev.payload);
    });
    const unlistenSettings = listen("ciel://open-settings", () => {
      setView("settings");
      setHotkeyFeedback(null);
    });

    return () => {
      active = false;
      void unlistenState.then((fn) => fn());
      void unlistenSettings.then((fn) => fn());
    };
  }, []);

  const handleTogglePin = useCallback(async () => {
    try {
      await invoke<boolean>("toggle_pin");
    } catch {
      // State event stays authoritative
    }
  }, []);

  const handleToggleCollapse = useCallback(async () => {
    try {
      const next = await invoke<boolean>("toggle_collapse");
      if (next) {
        setView("home");
      }
    } catch {
      // State event stays authoritative
    }
  }, []);

  const handleThemeChange = useCallback(async (theme: ThemeMode) => {
    try {
      await invoke<ThemeMode>("set_theme", { theme });
    } catch {
      // State event stays authoritative
    }
  }, []);

  const handleToggleAutostart = useCallback(async () => {
    if (!snapshot) return;
    try {
      await invoke<boolean>("set_autostart", { enabled: !snapshot.autostart });
    } catch {
      // State event stays authoritative
    }
  }, [snapshot]);

  const handleSaveHotkey = useCallback(async (hotkey: string) => {
    setHotkeyFeedback(null);
    try {
      const saved = await invoke<string>("set_hotkey", { hotkeyStr: hotkey });
      setHotkeyFeedback({ kind: "ok", text: `Đã lưu phím tắt: ${saved}` });
    } catch (err) {
      setHotkeyFeedback({ kind: "error", text: String(err) });
    }
  }, []);

  const handleHide = useCallback(async () => {
    await invoke("hide_window");
  }, []);

  useEffect(() => {
    function onKeyDown(e: KeyboardEvent) {
      if (e.key === "Escape") {
        if (view === "settings") {
          setView("home");
        } else {
          void handleHide();
        }
        return;
      }
      if (
        e.key === "Enter" &&
        view === "home" &&
        snapshot &&
        !snapshot.collapsed &&
        document.activeElement === document.body
      ) {
        setView("settings");
      }
    }
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [view, snapshot, handleHide]);

  if (!snapshot) {
    return null;
  }

  if (snapshot.collapsed) {
    return (
      <>
        <CrystalDefs />
        <div className="pill-shell" data-theme={snapshot.theme}>
          <div className="pill" data-tauri-drag-region>
            <CielLogo size={24} />
            <div className="pill-text" data-tauri-drag-region>
              <span>Ciel</span>
              <small>Chưa có hạn</small>
            </div>
            <button
              type="button"
              className="pill-btn"
              aria-label="Mở rộng"
              onClick={handleToggleCollapse}
            >
              <Maximize2 size={14} strokeWidth={1.85} />
            </button>
          </div>
        </div>
      </>
    );
  }

  if (view === "settings") {
    return (
      <>
        <CrystalDefs />
        <SettingsView
          snapshot={snapshot}
          onBack={() => setView("home")}
          onThemeChange={handleThemeChange}
          onTogglePin={handleTogglePin}
          onToggleAutostart={handleToggleAutostart}
          onSaveHotkey={handleSaveHotkey}
          onHide={handleHide}
          hotkeyFeedback={hotkeyFeedback}
        />
      </>
    );
  }

  return (
    <>
      <CrystalDefs />
      <main className="widget" data-theme={snapshot.theme}>
        <header className="hero" data-tauri-drag-region>
          <HeroScene />
          <div className="bar" data-tauri-drag-region>
            <div className="bar-brand">
              <CielLogo size={20} />
              <b>Ciel</b>
            </div>
            <time>{clock}</time>
            <button
              type="button"
              className="icon-btn"
              aria-label="Cài đặt"
              title="Cài đặt"
              onClick={() => {
                setHotkeyFeedback(null);
                setView("settings");
              }}
            >
              <Settings size={15} strokeWidth={1.75} />
            </button>
            <button
              type="button"
              className={`icon-btn ${snapshot.pinned ? "is-active" : ""}`}
              aria-label={snapshot.pinned ? "Bỏ ghim" : "Ghim trên cùng"}
              title={snapshot.pinned ? "Bỏ ghim" : "Ghim trên cùng"}
              aria-pressed={snapshot.pinned}
              onClick={handleTogglePin}
            >
              {snapshot.pinned ? (
                <PinOff size={15} strokeWidth={1.75} />
              ) : (
                <Pin size={15} strokeWidth={1.75} />
              )}
            </button>
            <button
              type="button"
              className="icon-btn"
              aria-label="Thu gọn"
              title="Thu gọn"
              onClick={handleToggleCollapse}
            >
              <Minimize2 size={15} strokeWidth={1.75} />
            </button>
          </div>

          <div className="now">
            <div className="count">
              <strong>Sẵn sàng</strong>
            </div>
            <h1>Chưa có hạn sắp tới</h1>
            <p className="sub">Phím tắt {snapshot.hotkey}</p>
          </div>
        </header>

        <div className="acts">
          <button
            type="button"
            className="go"
            onClick={() => {
              setHotkeyFeedback(null);
              setView("settings");
            }}
          >
            Cài đặt
            <kbd>Enter</kbd>
          </button>
          <button
            type="button"
            className="alt"
            aria-label="Đổi việc khác"
            title="Có ở pha 5"
            disabled
          >
            <Shuffle size={15} strokeWidth={1.75} />
          </button>
        </div>

        <div className="list">
          {snapshot.hotkeyError && (
            <div className="notice" role="alert">
              <AlertCircle size={14} strokeWidth={1.85} />
              <span>{snapshot.hotkeyError}</span>
            </div>
          )}

          <section>
            <h2 className="section-title">Sau đó</h2>
            <div className="row is-muted">
              <span className="date" aria-hidden="true">
                <CalendarClock size={15} strokeWidth={1.75} />
              </span>
              <div className="t">
                <p>Chưa kết nối Canvas</p>
                <small>Sẽ thêm ở pha 2</small>
              </div>
              <span className="when">trống</span>
            </div>
          </section>

          <section>
            <h2 className="section-title">Đang dở</h2>
            <div className="row is-muted">
              <span className="date" aria-hidden="true">
                <Folder size={15} strokeWidth={1.75} />
              </span>
              <div className="t">
                <p>Chưa có việc đang dở</p>
                <small>Kéo thư mục vào ở pha 4</small>
              </div>
              <span className="when">trống</span>
            </div>
          </section>
        </div>

        <div className="quota">
          <h2 className="section-title">Quota còn lại</h2>
          {QUOTA_PROVIDERS.map(({ provider, label }) => (
            <div className="q" key={provider}>
              <span>{label}</span>
              <span className="seg" aria-hidden="true">
                {Array.from({ length: 16 }, (_, i) => (
                  <i key={i} />
                ))}
              </span>
              <span className="q-val">chưa có</span>
            </div>
          ))}
        </div>
      </main>
    </>
  );
}

export default App;
