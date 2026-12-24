import type { Language } from "./i18n";

export type ThemeMode = "dark" | "light";

export interface WindowPos {
  x: number;
  y: number;
}

export type QuotaTab = "hourly" | "weekly";

export interface AppSnapshot {
  theme: ThemeMode;
  language: Language;
  pinned: boolean;
  collapsed: boolean;
  hotkey: string;
  hotkeyError: string | null;
  autostart: boolean;
  position: WindowPos | null;
  widgetSize: WidgetSize;
  hiddenSections: Section[];
  quotaTab: QuotaTab;
  pillWidth: number;
  pillScale: number;
  sceneMotion: boolean;
  desktopLayer: boolean;
}

export type WidgetSize = "large" | "medium" | "small" | "mini";

export const WIDGET_SIZES: WidgetSize[] = ["large", "medium", "small", "mini"];

export type Section = "action" | "agents" | "upcoming" | "projects" | "quota";

export const SECTIONS: Section[] = ["action", "agents", "upcoming", "projects", "quota"];

export type AgentSource = "claude" | "codex" | "antigravity";

export interface AgentEvent {
  key: string;
  source: AgentSource;
  outcome: "done" | "failed" | "waiting";
  project: string;
  session: string;
  at: number;
  detail: string | null;
  note: string | null;
}

export interface AgentsView {
  events: AgentEvent[];
  claudeHook: boolean;
  antigravityHook: boolean;
  autoProjects: boolean;
  notifyRuns: boolean;
  notifyResets: boolean;
}

export type DeadlineKind = "assignment" | "event";

export interface DeadlineItem {
  uid: string;
  baseUid: string;
  title: string;
  course: string | null;
  kind: DeadlineKind;
  dueAt: number;
  allDay: boolean;
  dateKey: string;
  url: string | null;
  completed: boolean;
}

export interface DeadlinesView {
  hasFeedUrl: boolean;
  hasOutlookLink: boolean;
  hasAppleLink: boolean;
  fetchedAt: number | null;
  error: string | null;
  items: DeadlineItem[];
}

export type QuotaProvider = "claude" | "codex" | "antigravity";

export type QuotaStatus =
  | "ok"
  | "stale"
  | "not_installed"
  | "not_logged_in"
  | "error";

export interface QuotaWindow {
  label: string;
  durationMins: number | null;
  usedPercent: number;
  resetsAt: number | null;
}

export interface Quota {
  provider: QuotaProvider;
  windows: QuotaWindow[];
  fetchedAt: number;
  status: QuotaStatus;
}

export const QUOTA_LABELS: Record<QuotaProvider, string> = {
  claude: "Claude",
  codex: "Codex",
  antigravity: "Antigravity",
};

export const QUOTA_ORDER: QuotaProvider[] = ["claude", "codex", "antigravity"];

export interface GitInfo {
  isRepo: boolean;
  lastCommit: string | null;
  lastCommitAt: number | null;
  dirtyFiles: number;
}

export interface ProjectView {
  id: string;
  name: string;
  folder: string | null;
  url: string | null;
  nextStep: string | null;
  dueAt: number | null;
  lastModifiedAt: number | null;
  git: GitInfo | null;
  agent: {
    source: AgentSource;
    outcome: AgentEvent["outcome"];
    note: string | null;
    at: number;
  } | null;
}

export interface NextAction {
  kind: "deadline" | "project";
  id: string;
  title: string;
  subtitle: string | null;
  reason: string;
  urgent: boolean;
  dueAt: number | null;
  folder: string | null;
  url: string | null;
}

export interface ToolSuggestion {
  provider: string;
  label: string;
  remainingPercent: number;
}

export interface NextActionResponse {
  action: NextAction | null;
  totalCandidates: number;
  index: number;
  suggestedTool: ToolSuggestion | null;
}

export interface GcalEvent {
  id: string;
  title: string;
  dueAt: number;
  allDay: boolean;
  dateKey: string;
  startTime: string | null;
  durationMins: number;
  url: string | null;
}

export type CalendarProvider = "google" | "outlook";

export interface GcalView {
  provider: CalendarProvider;
  hasCredentials: boolean;
  connected: boolean;
  connecting: boolean;
  fetchedAt: number | null;
  error: string | null;
  events: GcalEvent[];
}
