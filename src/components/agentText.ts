import type { AgentEvent, AgentSource } from "../types";
import type { Strings } from "../i18n";

export const AGENT_NAMES: Record<AgentSource, string> = {
  claude: "Claude",
  codex: "Codex",
  antigravity: "Antigravity",
};

export function agentName(source: AgentSource): string {
  return AGENT_NAMES[source];
}

export function agentStatus(event: AgentEvent, t: Strings): string {
  if (event.outcome === "waiting") return t.agentWaiting;
  if (event.outcome === "done") return t.agentDone;
  return event.detail === "rate_limit" ? t.agentLimit : t.agentFailed;
}
