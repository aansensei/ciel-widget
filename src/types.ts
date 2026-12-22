export type ThemeMode = "dark" | "light";

export interface WindowPos {
  x: number;
  y: number;
}

export interface AppSnapshot {
  theme: ThemeMode;
  pinned: boolean;
  collapsed: boolean;
  hotkey: string;
  hotkeyError: string | null;
  autostart: boolean;
  position: WindowPos | null;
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
  fetchedAt: number | null;
  error: string | null;
  items: DeadlineItem[];
}

export interface QuotaPlaceholder {
  provider: "claude" | "codex" | "antigravity";
  label: string;
}

export const QUOTA_PROVIDERS: QuotaPlaceholder[] = [
  { provider: "claude", label: "Claude" },
  { provider: "codex", label: "Codex" },
  { provider: "antigravity", label: "Antigravity" },
];
