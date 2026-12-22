import { FormEvent, useEffect, useState } from "react";
import { ArrowLeft, EyeOff, Moon, RefreshCw, Sun, Trash2 } from "lucide-react";
import type { AgentsView, AppSnapshot, DeadlinesView, GcalView, ThemeMode } from "../types";
import { AgentAlertsForm } from "./AgentAlertsForm";
import { WidgetLayoutForm } from "./WidgetLayoutForm";
import { STRINGS, type Language, type Strings } from "../i18n";
import { ConnectGuide } from "./ConnectGuide";
import { CalendarAccountForm } from "./CalendarAccountForm";
import { LinkFeedForm } from "./LinkFeedForm";

interface SettingsViewProps {
  snapshot: AppSnapshot;
  agents: AgentsView;
  deadlines: DeadlinesView;
  gcal: GcalView;
  outlook: GcalView;
  onBack: () => void;
  onThemeChange: (theme: ThemeMode) => void;
  onLanguageChange: (language: Language) => void;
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

function formatFetchedAt(ts: number | null, t: Strings): string {
  if (!ts) return t.notLoaded;
  const d = new Date(ts * 1000);
  const hh = String(d.getHours()).padStart(2, "0");
  const mm = String(d.getMinutes()).padStart(2, "0");
  const dd = String(d.getDate()).padStart(2, "0");
  const mo = String(d.getMonth() + 1).padStart(2, "0");
  return `${hh}:${mm} ${dd}/${mo}`;
}

export function SettingsView({
  snapshot,
  agents,
  deadlines,
  gcal,
  outlook,
  onBack,
  onThemeChange,
  onLanguageChange,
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
  const t = STRINGS[snapshot.language];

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
    <main className="widget" data-theme={snapshot.theme} data-size={snapshot.widgetSize}>
      <header className="settings-head" data-tauri-drag-region>
        <button
          type="button"
          className="icon-btn"
          aria-label={t.back}
          onClick={onBack}
        >
          <ArrowLeft size={16} strokeWidth={1.85} />
        </button>
        <h1 data-tauri-drag-region>{t.settings}</h1>
      </header>

      <div className="settings-body">
        <AgentAlertsForm agents={agents} t={t} />
        <WidgetLayoutForm snapshot={snapshot} t={t} />

        <form className="field" onSubmit={handleCanvasSubmit}>
          <label className="field-label" htmlFor="canvas-input">
            {t.feedLabel}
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
                  ? t.feedSaved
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
              {savingCanvas ? "..." : t.save}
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
                {refreshing ? t.loading : t.reload}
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
                {t.removeLink}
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
              {t.storedAt(formatFetchedAt(deadlines.fetchedAt, t))}
            </p>
          ) : (
            <p className="field-msg">
              {t.feedPrivacy}
            </p>
          )}
          <ConnectGuide topic="canvas" language={snapshot.language} />
        </form>

        {[gcal, outlook].map((account) => (
          <CalendarAccountForm
            key={account.provider}
            view={account}
            t={t}
            language={snapshot.language}
            formatTime={(ts) => formatFetchedAt(ts, t)}
          />
        ))}

        <LinkFeedForm
          slot="outlook"
          saved={deadlines.hasOutlookLink}
          t={t}
          language={snapshot.language}
        />
        <LinkFeedForm
          slot="apple"
          saved={deadlines.hasAppleLink}
          t={t}
          language={snapshot.language}
        />

        <div className="field">
          <span className="field-label">{t.quotaLeft}</span>
          <ConnectGuide topic="quota" language={snapshot.language} />
        </div>

        <div className="field">
          <span className="field-label">Ngôn ngữ / Language</span>
          <div className="segmented" role="radiogroup" aria-label="Ngôn ngữ / Language">
            {(["vi", "en"] as const).map((code) => (
              <button
                key={code}
                type="button"
                role="radio"
                aria-checked={snapshot.language === code}
                className={`seg-btn ${snapshot.language === code ? "is-selected" : ""}`}
                onClick={() => onLanguageChange(code)}
              >
                {code === "vi" ? "Tiếng Việt" : "English"}
              </button>
            ))}
          </div>
        </div>

        <div className="field">
          <span className="field-label">{t.theme}</span>
          <div className="segmented" role="radiogroup" aria-label={t.theme}>
            <button
              type="button"
              role="radio"
              aria-checked={snapshot.theme === "dark"}
              className={`seg-btn ${snapshot.theme === "dark" ? "is-selected" : ""}`}
              onClick={() => onThemeChange("dark")}
            >
              <Moon size={14} strokeWidth={1.85} />
              {t.dark}
            </button>
            <button
              type="button"
              role="radio"
              aria-checked={snapshot.theme === "light"}
              className={`seg-btn ${snapshot.theme === "light" ? "is-selected" : ""}`}
              onClick={() => onThemeChange("light")}
            >
              <Sun size={14} strokeWidth={1.85} />
              {t.light}
            </button>
          </div>
        </div>

        <form className="field" onSubmit={handleHotkeySubmit}>
          <label className="field-label" htmlFor="hotkey-input">
            {t.hotkeyLabel}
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
              {t.save}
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
            <p className="field-msg">{t.hotkeyExample}</p>
          )}
        </form>

        <div className="field">
          <span className="field-label">{t.window}</span>
          <div className="toggle-row">
            <div className="t">
              <p>{t.pin}</p>
              <small>{t.pinHint}</small>
            </div>
            <button
              type="button"
              role="switch"
              aria-checked={snapshot.pinned}
              aria-label={t.pin}
              className={`switch ${snapshot.pinned ? "is-on" : ""}`}
              onClick={onTogglePin}
            />
          </div>

          <div className="toggle-row">
            <div className="t">
              <p>{t.autostart}</p>
              <small>{t.autostartHint}</small>
            </div>
            <button
              type="button"
              role="switch"
              aria-checked={snapshot.autostart}
              aria-label={t.autostart}
              className={`switch ${snapshot.autostart ? "is-on" : ""}`}
              onClick={onToggleAutostart}
            />
          </div>
        </div>
      </div>

      <footer className="settings-footer">
        <span>{t.escBack}</span>
        <button type="button" className="btn-flat" onClick={onHide}>
          <EyeOff
            size={13}
            strokeWidth={1.85}
            style={{ marginRight: 6, verticalAlign: -2 }}
          />
          {t.hideToTray}
        </button>
      </footer>
    </main>
  );
}
