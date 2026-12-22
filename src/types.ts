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

export interface QuotaPlaceholder {
  provider: "claude" | "codex" | "antigravity";
  label: string;
}

export const QUOTA_PROVIDERS: QuotaPlaceholder[] = [
  { provider: "claude", label: "Claude" },
  { provider: "codex", label: "Codex" },
  { provider: "antigravity", label: "Antigravity" },
];
