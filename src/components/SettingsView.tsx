import { FormEvent, useEffect, useState } from "react";
import { ArrowLeft, EyeOff, Moon, Sun } from "lucide-react";
import type { AppSnapshot, ThemeMode } from "../types";

interface SettingsViewProps {
  snapshot: AppSnapshot;
  onBack: () => void;
  onThemeChange: (theme: ThemeMode) => void;
  onTogglePin: () => void;
  onToggleAutostart: () => void;
  onSaveHotkey: (hotkey: string) => Promise<void>;
  onHide: () => void;
  hotkeyFeedback: { kind: "ok" | "error"; text: string } | null;
}

export function SettingsView({
  snapshot,
  onBack,
  onThemeChange,
  onTogglePin,
  onToggleAutostart,
  onSaveHotkey,
  onHide,
  hotkeyFeedback,
}: SettingsViewProps) {
  const [hotkeyInput, setHotkeyInput] = useState(snapshot.hotkey);
  const [saving, setSaving] = useState(false);

  useEffect(() => {
    setHotkeyInput(snapshot.hotkey);
  }, [snapshot.hotkey]);

  async function handleSubmit(e: FormEvent) {
    e.preventDefault();
    setSaving(true);
    try {
      await onSaveHotkey(hotkeyInput);
    } finally {
      setSaving(false);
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

        <form className="field" onSubmit={handleSubmit}>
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
              disabled={saving}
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
          <EyeOff size={13} strokeWidth={1.85} style={{ marginRight: 6, verticalAlign: -2 }} />
          Ẩn vào khay
        </button>
      </footer>
    </main>
  );
}
