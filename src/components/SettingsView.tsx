import { FormEvent, useEffect, useState } from "react";
import { ArrowLeft, EyeOff, Moon, RefreshCw, Sun, Trash2 } from "lucide-react";
import type { AppSnapshot, DeadlinesView, ThemeMode } from "../types";

interface SettingsViewProps {
  snapshot: AppSnapshot;
  deadlines: DeadlinesView;
  onBack: () => void;
  onThemeChange: (theme: ThemeMode) => void;
  onTogglePin: () => void;
  onToggleAutostart: () => void;
  onSaveHotkey: (hotkey: string) => Promise<void>;
  onSaveCanvasUrl: (url: string) => Promise<void>;
  onClearCanvasUrl: () => Promise<void>;
  onRefreshDeadlines: () => Promise<void>;
  onHide: () => void;
  hotkeyFeedback: { kind: "ok" | "error"; text: string } | null;
  canvasFeedback: { kind: "ok" | "error"; text: string } | null;
}

function formatFetchedAt(ts: number | null): string {
  if (!ts) return "chưa tải";
  const d = new Date(ts * 1000);
  const hh = String(d.getHours()).padStart(2, "0");
  const mm = String(d.getMinutes()).padStart(2, "0");
  const dd = String(d.getDate()).padStart(2, "0");
  const mo = String(d.getMonth() + 1).padStart(2, "0");
  return `${hh}:${mm} ${dd}/${mo}`;
}

export function SettingsView({
  snapshot,
  deadlines,
  onBack,
  onThemeChange,
  onTogglePin,
  onToggleAutostart,
  onSaveHotkey,
  onSaveCanvasUrl,
  onClearCanvasUrl,
  onRefreshDeadlines,
  onHide,
  hotkeyFeedback,
  canvasFeedback,
}: SettingsViewProps) {
  const [hotkeyInput, setHotkeyInput] = useState(snapshot.hotkey);
  const [canvasInput, setCanvasInput] = useState("");
  const [savingHotkey, setSavingHotkey] = useState(false);
  const [savingCanvas, setSavingCanvas] = useState(false);
  const [refreshing, setRefreshing] = useState(false);

  useEffect(() => {
    setHotkeyInput(snapshot.hotkey);
  }, [snapshot.hotkey]);

  async function handleHotkeySubmit(e: FormEvent) {
    e.preventDefault();
    setSavingHotkey(true);
    try {
      await onSaveHotkey(hotkeyInput);
    } finally {
      setSavingHotkey(false);
    }
  }

  async function handleCanvasSubmit(e: FormEvent) {
    e.preventDefault();
    if (!canvasInput.trim()) return;
    setSavingCanvas(true);
    try {
      await onSaveCanvasUrl(canvasInput);
      setCanvasInput("");
    } finally {
      setSavingCanvas(false);
    }
  }

  async function handleRefresh() {
    setRefreshing(true);
    try {
      await onRefreshDeadlines();
    } finally {
      setRefreshing(false);
    }
  }

  return (
    <main className="widget" data-theme={snapshot.theme}>
      <header className="settings-head" data-tauri-drag-region>
        <button
          type="button"
          className="icon-btn"
          aria-label="Quay lại"
          onClick={onBack}
        >
          <ArrowLeft size={16} strokeWidth={1.85} />
        </button>
        <h1 data-tauri-drag-region>Cài đặt</h1>
      </header>

      <div className="settings-body">
        <form className="field" onSubmit={handleCanvasSubmit}>
          <label className="field-label" htmlFor="canvas-input">
            Link Calendar Feed (Canvas ICS)
          </label>
          <div className="hotkey-row">
            <input
              id="canvas-input"
              className="text-input"
              type="password"
              value={canvasInput}
              onChange={(e) => setCanvasInput(e.target.value)}
              placeholder={
                deadlines.hasFeedUrl
                  ? "Đã lưu bí mật (dán mới để thay)"
                  : "https://...ics"
              }
              spellCheck={false}
              autoComplete="off"
            />
            <button
              type="submit"
              className="btn-flat primary"
              disabled={savingCanvas || !canvasInput.trim()}
            >
              {savingCanvas ? "..." : "Lưu"}
            </button>
          </div>
          {deadlines.hasFeedUrl && (
            <div className="settings-actions-row">
              <button
                type="button"
                className="btn-flat"
                disabled={refreshing}
                onClick={handleRefresh}
              >
                <RefreshCw
                  size={13}
                  strokeWidth={1.85}
                  style={{ marginRight: 6, verticalAlign: -2 }}
                />
                {refreshing ? "Đang tải" : "Tải lại"}
              </button>
              <button
                type="button"
                className="btn-flat danger"
                onClick={() => void onClearCanvasUrl()}
              >
                <Trash2
                  size={13}
                  strokeWidth={1.85}
                  style={{ marginRight: 6, verticalAlign: -2 }}
                />
                Xóa link
              </button>
            </div>
          )}
          {canvasFeedback ? (
            <p
              className={`field-msg ${
                canvasFeedback.kind === "error" ? "is-error" : "is-ok"
              }`}
            >
              {canvasFeedback.text}
            </p>
          ) : deadlines.error ? (
            <p className="field-msg is-error">{deadlines.error}</p>
          ) : deadlines.hasFeedUrl ? (
            <p className="field-msg">
              Lưu trong Windows Credential Manager. Cập nhật:{" "}
              {formatFetchedAt(deadlines.fetchedAt)}.
            </p>
          ) : (
            <p className="field-msg">
              Link được giữ bí mật trong Credential Manager, không ghi ra JSON.
            </p>
          )}
        </form>

        <div className="field">
          <span className="field-label">Giao diện</span>
          <div className="segmented" role="radiogroup" aria-label="Chọn giao diện">
            <button
              type="button"
              role="radio"
              aria-checked={snapshot.theme === "dark"}
              className={`seg-btn ${snapshot.theme === "dark" ? "is-selected" : ""}`}
              onClick={() => onThemeChange("dark")}
            >
              <Moon size={14} strokeWidth={1.85} />
              Tối
            </button>
            <button
              type="button"
              role="radio"
              aria-checked={snapshot.theme === "light"}
              className={`seg-btn ${snapshot.theme === "light" ? "is-selected" : ""}`}
              onClick={() => onThemeChange("light")}
            >
              <Sun size={14} strokeWidth={1.85} />
              Sáng
            </button>
          </div>
        </div>

        <form className="field" onSubmit={handleHotkeySubmit}>
          <label className="field-label" htmlFor="hotkey-input">
            Phím tắt hiện / ẩn
          </label>
          <div className="hotkey-row">
            <input
              id="hotkey-input"
              className="text-input"
              type="text"
              value={hotkeyInput}
              onChange={(e) => setHotkeyInput(e.target.value)}
              placeholder="Ctrl+Alt+Space"
              spellCheck={false}
              autoComplete="off"
            />
            <button
              type="submit"
              className="btn-flat primary"
              disabled={savingHotkey}
            >
              Lưu
            </button>
          </div>
          {hotkeyFeedback ? (
            <p
              className={`field-msg ${
                hotkeyFeedback.kind === "error" ? "is-error" : "is-ok"
              }`}
            >
              {hotkeyFeedback.text}
            </p>
          ) : snapshot.hotkeyError ? (
            <p className="field-msg is-error">{snapshot.hotkeyError}</p>
          ) : (
            <p className="field-msg">Ví dụ: Ctrl+Alt+Space hoặc Ctrl+Shift+K</p>
          )}
        </form>

        <div className="field">
          <span className="field-label">Cửa sổ</span>
          <div className="toggle-row">
            <div className="t">
              <p>Ghim trên cùng</p>
              <small>Luôn nổi trên các cửa sổ khác</small>
            </div>
            <button
              type="button"
              role="switch"
              aria-checked={snapshot.pinned}
              aria-label="Ghim trên cùng"
              className={`switch ${snapshot.pinned ? "is-on" : ""}`}
              onClick={onTogglePin}
            />
          </div>

          <div className="toggle-row">
            <div className="t">
              <p>Tự chạy khi mở Windows</p>
              <small>Khởi động cùng hệ thống</small>
            </div>
            <button
              type="button"
              role="switch"
              aria-checked={snapshot.autostart}
              aria-label="Tự chạy khi mở Windows"
              className={`switch ${snapshot.autostart ? "is-on" : ""}`}
              onClick={onToggleAutostart}
            />
          </div>
        </div>
      </div>

      <footer className="settings-footer">
        <span>Esc để quay lại</span>
        <button type="button" className="btn-flat" onClick={onHide}>
          <EyeOff
            size={13}
            strokeWidth={1.85}
            style={{ marginRight: 6, verticalAlign: -2 }}
          />
          Ẩn vào khay
        </button>
      </footer>
    </main>
  );
}
