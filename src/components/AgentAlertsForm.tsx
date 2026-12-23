import { useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import type { AgentSource, AgentsView } from "../types";
import type { Strings } from "../i18n";

export function AgentAlertsForm({ agents, t }: { agents: AgentsView; t: Strings }) {
  const [error, setError] = useState<string | null>(null);

  async function toggle(source: AgentSource, enabled: boolean) {
    setError(null);
    try {
      await invoke("set_agent_hook", { source, enabled });
    } catch (err) {
      setError(String(err));
    }
  }

  const rows: { source: AgentSource; name: string; on: boolean }[] = [
    { source: "claude", name: "Claude Code", on: agents.claudeHook },
    { source: "antigravity", name: "Antigravity", on: agents.antigravityHook },
  ];

  return (
    <div className="field">
      <span className="field-label">{t.notifyTitle}</span>
      <div className="card">
        {rows.map((row) => (
          <div className="toggle-row" key={row.source}>
            <div className="t">
              <p>{row.name}</p>
            </div>
            <button
              type="button"
              role="switch"
              aria-checked={row.on}
              aria-label={row.name}
              className={`switch ${row.on ? "is-on" : ""}`}
              onClick={() => void toggle(row.source, !row.on)}
            />
          </div>
        ))}
        <div className="toggle-row">
          <div className="t">
            <p>Codex</p>
            <small>{t.notifyCodexHint}</small>
          </div>
        </div>
        <div className="toggle-row">
          <div className="t">
            <p>{t.notifyToast}</p>
            <small>{t.notifyToastHint}</small>
          </div>
          <button
            type="button"
            role="switch"
            aria-checked={agents.notifyRuns}
            aria-label={t.notifyToast}
            className={`switch ${agents.notifyRuns ? "is-on" : ""}`}
            onClick={() =>
              void invoke("set_notify_runs", { enabled: !agents.notifyRuns }).catch((err) =>
                setError(String(err)),
              )
            }
          />
        </div>
        <div className="toggle-row">
          <div className="t">
            <p>{t.notifyReset}</p>
            <small>{t.notifyResetHint}</small>
          </div>
          <button
            type="button"
            role="switch"
            aria-checked={agents.notifyResets}
            aria-label={t.notifyReset}
            className={`switch ${agents.notifyResets ? "is-on" : ""}`}
            onClick={() =>
              void invoke("set_notify_resets", { enabled: !agents.notifyResets }).catch((err) =>
                setError(String(err)),
              )
            }
          />
        </div>
        <div className="toggle-row">
          <div className="t">
            <p>{t.autoProjects}</p>
            <small>{t.autoProjectsHint}</small>
          </div>
          <button
            type="button"
            role="switch"
            aria-checked={agents.autoProjects}
            aria-label={t.autoProjects}
            className={`switch ${agents.autoProjects ? "is-on" : ""}`}
            onClick={() =>
              void invoke("set_auto_projects", { enabled: !agents.autoProjects }).catch(
                (err) => setError(String(err)),
              )
            }
          />
        </div>
      </div>
      {error && <p className="field-msg is-error">{error}</p>}
      <p className="field-msg">{t.notifyHint}</p>
    </div>
  );
}
