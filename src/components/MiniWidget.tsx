import type { ReactNode } from "react";
import { Pin, PinOff, RefreshCw, Settings, X } from "lucide-react";
import type { Strings } from "../i18n";
import type { QuotaTab, ThemeMode } from "../types";

export interface MiniQuota {
  name: string;
  remaining: number | null;
  note: string;
  low: boolean;
  stale: boolean;
  tooltip: string;
}

interface MiniWidgetProps {
  t: Strings;
  theme: ThemeMode;
  quotas: MiniQuota[];
  tab: QuotaTab;
  pinned: boolean;
  refreshing: boolean;
  onTab: (tab: QuotaTab) => void;
  onRefresh: () => void;
  onSettings: () => void;
  onTogglePin: () => void;
  onClose: () => void;
  quitDialog: ReactNode;
}

const RADIUS = 23;
const LENGTH = 2 * Math.PI * RADIUS;

/** Square quota widget in the style of the iPhone batteries widget. */
export function MiniWidget(props: MiniWidgetProps) {
  const { t, pinned } = props;
  const pinLabel = pinned ? t.unpin : t.pin;
  return (
    <main className="widget mini" data-theme={props.theme} data-size="mini" data-tauri-drag-region>
      {props.quotas.map((q) => (
        <div
          className={`ring-cell ${q.low ? "low" : ""} ${q.stale ? "is-stale" : ""}`}
          key={q.name}
          title={q.tooltip}
          data-tauri-drag-region
        >
          <svg viewBox="0 0 56 56" width="52" height="52" aria-hidden="true">
            <circle className="ring-track" cx="28" cy="28" r={RADIUS} />
            {q.remaining !== null && (
              <circle
                className="ring-fill"
                cx="28"
                cy="28"
                r={RADIUS}
                strokeDasharray={`${(q.remaining / 100) * LENGTH} ${LENGTH}`}
                transform="rotate(-90 28 28)"
              />
            )}
            <text x="28" y="33" textAnchor="middle">
              {q.remaining === null ? "?" : q.remaining}
            </text>
          </svg>
          <b>{q.name}</b>
          <small>{q.note}</small>
        </div>
      ))}

      <div className="mini-tools" data-tauri-drag-region>
        <div className="quota-tabs" role="tablist" aria-label={t.quotaLeft}>
          {(["hourly", "weekly"] as const).map((tab) => (
            <button
              key={tab}
              type="button"
              role="tab"
              aria-selected={props.tab === tab}
              className={`quota-tab ${props.tab === tab ? "is-active" : ""}`}
              onClick={() => props.onTab(tab)}
            >
              {tab === "hourly" ? t.miniHourly : t.miniWeekly}
            </button>
          ))}
        </div>
        <div className="mini-buttons">
          <button
            type="button"
            className="icon-btn"
            aria-label={t.refreshQuota}
            title={t.refreshQuota}
            disabled={props.refreshing}
            onClick={props.onRefresh}
          >
            <RefreshCw size={14} strokeWidth={1.85} />
          </button>
          <button
            type="button"
            className="icon-btn"
            aria-label={t.settings}
            title={t.settings}
            onClick={props.onSettings}
          >
            <Settings size={14} strokeWidth={1.75} />
          </button>
          <button
            type="button"
            className={`icon-btn ${pinned ? "is-active" : ""}`}
            aria-label={pinLabel}
            title={pinLabel}
            aria-pressed={pinned}
            onClick={props.onTogglePin}
          >
            {pinned ? <PinOff size={14} strokeWidth={1.75} /> : <Pin size={14} strokeWidth={1.75} />}
          </button>
          <button
            type="button"
            className="icon-btn"
            aria-label={t.quit}
            title={t.quit}
            onClick={props.onClose}
          >
            <X size={15} strokeWidth={1.85} />
          </button>
        </div>
      </div>
      {props.quitDialog}
    </main>
  );
}
