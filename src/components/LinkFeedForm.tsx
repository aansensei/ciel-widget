import { FormEvent, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import type { Language, Strings } from "../i18n";
import { ConnectGuide } from "./ConnectGuide";

interface LinkFeedFormProps {
  slot: "outlook" | "apple";
  saved: boolean;
  t: Strings;
  language: Language;
}

export function LinkFeedForm({ slot, saved, t, language }: LinkFeedFormProps) {
  const [url, setUrl] = useState("");
  const [busy, setBusy] = useState(false);
  const [feedback, setFeedback] = useState<{ kind: "ok" | "error"; text: string } | null>(null);
  const label = slot === "outlook" ? t.linkOutlook : t.linkApple;

  async function run(command: string, args: Record<string, unknown>, done: string) {
    setFeedback(null);
    setBusy(true);
    try {
      await invoke(command, { slot, ...args });
      setFeedback({ kind: "ok", text: done });
      setUrl("");
    } catch (err) {
      setFeedback({ kind: "error", text: String(err) });
    } finally {
      setBusy(false);
    }
  }

  function handleSubmit(e: FormEvent) {
    e.preventDefault();
    if (url.trim()) void run("set_link_feed", { url }, t.linkSaved);
  }

  return (
    <form className="field" onSubmit={handleSubmit}>
      <label className="field-label" htmlFor={`link-${slot}`}>
        {label}
      </label>
      <div className="hotkey-row">
        <input
          id={`link-${slot}`}
          className="text-input"
          type="password"
          value={url}
          onChange={(e) => setUrl(e.target.value)}
          placeholder={saved ? t.feedSaved : slot === "apple" ? "webcal://..." : "https://...ics"}
          spellCheck={false}
          autoComplete="off"
        />
        <button type="submit" className="btn-flat primary" disabled={busy || !url.trim()}>
          {busy ? "..." : t.save}
        </button>
      </div>
      {saved && (
        <div className="settings-actions-row">
          <button
            type="button"
            className="btn-flat danger"
            disabled={busy}
            onClick={() => void run("clear_link_feed", {}, t.feedRemoved)}
          >
            {t.removeLink}
          </button>
        </div>
      )}
      {feedback ? (
        <p className={`field-msg ${feedback.kind === "error" ? "is-error" : "is-ok"}`}>
          {feedback.text}
        </p>
      ) : saved ? (
        <p className="field-msg">{t.linkStored}</p>
      ) : null}
      <ConnectGuide topic={slot === "outlook" ? "outlookLink" : "apple"} language={language} />
    </form>
  );
}
