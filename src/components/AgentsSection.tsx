import { Check, Hand, TriangleAlert, X } from "lucide-react";
import type { AgentEvent } from "../types";
import type { Strings } from "../i18n";
import { agentName, agentStatus } from "./agentText";

interface AgentsSectionProps {
  events: AgentEvent[];
  t: Strings;
  ago: (ts: number) => string;
  onDismiss: (keys: string[]) => void;
}

const ICONS = { done: Check, failed: TriangleAlert, waiting: Hand };

export function AgentsSection({ events, t, ago, onDismiss }: AgentsSectionProps) {
  if (events.length === 0) return null;
  return (
    <section>
      <div className="section-head">
        <h2 className="section-title">{t.justFinished}</h2>
        <button type="button" className="done-toggle" onClick={() => onDismiss(events.map((e) => e.key))}>
          {t.clearAll}
        </button>
      </div>
      {events.map((event) => {
        const Icon = ICONS[event.outcome];
        const title = event.project || agentName(event.source);
        return (
          <div className={`row agent-row run-${event.outcome}`} key={event.key}>
            <span className="date" aria-hidden="true">
              <Icon size={15} strokeWidth={2} />
            </span>
            <div className="t">
              <p title={title}>{title}</p>
              <small>
                {agentName(event.source)}, {agentStatus(event, t)}
              </small>
            </div>
            <span className="when">{ago(event.at)}</span>
            <button
              type="button"
              className="tick-btn"
              aria-label={t.dismiss(title)}
              title={t.dismiss(title)}
              onClick={() => onDismiss([event.key])}
            >
              <X size={13} strokeWidth={2} />
            </button>
          </div>
        );
      })}
    </section>
  );
}
