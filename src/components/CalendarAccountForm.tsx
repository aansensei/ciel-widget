import { FormEvent, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import type { Language, Strings } from "../i18n";
import type { GcalView } from "../types";
import { ConnectGuide } from "./ConnectGuide";

interface CalendarAccountFormProps {
  view: GcalView;
  t: Strings;
  language: Language;
  formatTime: (ts: number) => string;
}

export function CalendarAccountForm({ view, t, language, formatTime }: CalendarAccountFormProps) {
  const { provider } = view;
  // A Microsoft desktop client is public, so only Google needs a client secret.
  const needsSecret = provider === "google";
  const [clientId, setClientId] = useState("");
  const [clientSecret, setClientSecret] = useState("");
  const [busy, setBusy] = useState(false);
  const [connecting, setConnecting] = useState(false);
  const [feedback, setFeedback] = useState<{ kind: "ok" | "error"; text: string } | null>(null);

  async function run(command: string, args: Record<string, unknown>, done: string) {
    setFeedback(null);
    setBusy(true);
    try {
      await invoke(command, { provider, ...args });
      setFeedback({ kind: "ok", text: done });
      return true;
    } catch (err) {
      setFeedback({ kind: "error", text: String(err) });
      return false;
    } finally {
      setBusy(false);
    }
  }

  async function handleSave(e: FormEvent) {
    e.preventDefault();
    if (await run("save_gcal_credentials", { clientId, clientSecret }, t.gcalKeysSaved)) {
      setClientId("");
      setClientSecret("");
    }
  }

  async function handleConnect() {
    setConnecting(true);
    await run("connect_gcal", {}, t.gcalConnected);
    setConnecting(false);
  }

  const incomplete = !clientId.trim() || (needsSecret && !clientSecret.trim());

  return (
    <form className="field" onSubmit={handleSave}>
      <span className="field-label">
        {provider === "google" ? "Google Calendar" : "Outlook Calendar"}
      </span>
      <input
        className="text-input"
        type="password"
        aria-label={t.gcalClientId}
        value={clientId}
        onChange={(e) => setClientId(e.target.value)}
        placeholder={view.hasCredentials ? t.gcalSavedHint : t.gcalClientId}
        spellCheck={false}
        autoComplete="off"
      />
      {needsSecret && (
        <input
          className="text-input"
          type="password"
          aria-label={t.gcalClientSecret}
          value={clientSecret}
          onChange={(e) => setClientSecret(e.target.value)}
          placeholder={view.hasCredentials ? t.gcalSavedHint : t.gcalClientSecret}
          spellCheck={false}
          autoComplete="off"
        />
      )}
      <div className="settings-actions-row">
        <button type="submit" className="btn-flat" disabled={busy || incomplete}>
          {t.gcalSaveKeys}
        </button>
        {view.hasCredentials && !view.connected && (
          <button
            type="button"
            className="btn-flat primary"
            disabled={busy}
            onClick={() => void handleConnect()}
          >
            {connecting ? t.gcalConnecting : t.gcalConnect}
          </button>
        )}
        {view.connected && (
          <button
            type="button"
            className="btn-flat danger"
            disabled={busy}
            onClick={() => void run("disconnect_gcal", {}, t.gcalDisconnected)}
          >
            {t.gcalDisconnect}
          </button>
        )}
        {view.hasCredentials && (
          <button
            type="button"
            className="btn-flat danger"
            disabled={busy}
            onClick={() => void run("clear_gcal_credentials", {}, t.gcalKeysRemoved)}
          >
            {t.gcalClearKeys}
          </button>
        )}
      </div>
      {feedback ? (
        <p className={`field-msg ${feedback.kind === "error" ? "is-error" : "is-ok"}`}>
          {feedback.text}
        </p>
      ) : view.error ? (
        <p className="field-msg is-error">{view.error}</p>
      ) : (
        <p className="field-msg">
          {view.connected
            ? view.fetchedAt
              ? t.gcalConnectedAt(formatTime(view.fetchedAt))
              : t.gcalConnected
            : view.hasCredentials
              ? t.gcalDisconnected
              : t.gcalPrivacy}
        </p>
      )}
      <ConnectGuide topic={provider} language={language} />
    </form>
  );
}
