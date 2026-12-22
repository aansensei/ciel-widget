import { useCallback, useEffect, useMemo, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import {
  AlertCircle,
  CalendarClock,
  Check,
  ChevronDown,
  ChevronRight,
  Code2,
  Diamond,
  ExternalLink,
  Folder,
  FolderOpen,
  GitBranch,
  Maximize2,
  Minimize2,
  Pin,
  PinOff,
  RefreshCw,
  Settings,
  Shuffle,
  Terminal,
  Trash2,
} from "lucide-react";
import { CielLogo, CrystalDefs, HeroScene } from "./components/CrystalArt";
import { SettingsView } from "./components/SettingsView";
import {
  QUOTA_LABELS,
  QUOTA_ORDER,
  type AppSnapshot,
  type DeadlinesView,
  type NextActionResponse,
  type ProjectView,
  type Quota,
  type ThemeMode,
} from "./types";

const DAY_NAMES = [
  "Chủ Nhật",
  "Thứ Hai",
  "Thứ Ba",
  "Thứ Tư",
  "Thứ Năm",
  "Thứ Sáu",
  "Thứ Bảy",
];

const SHORT_DAYS = ["CN", "T2", "T3", "T4", "T5", "T6", "T7"];

const EMPTY_DEADLINES: DeadlinesView = {
  hasFeedUrl: false,
  fetchedAt: null,
  error: null,
  items: [],
};

function formatClock(now: Date): string {
  const day = DAY_NAMES[now.getDay()];
  const hh = String(now.getHours()).padStart(2, "0");
  const mm = String(now.getMinutes()).padStart(2, "0");
  return `${day} ${hh}:${mm}`;
}

function formatDateBadge(dateKey: string): { day: string; weekday: string } {
  const parts = dateKey.split("-").map(Number);
  if (parts.length !== 3 || parts.some(Number.isNaN)) {
    return { day: "--", weekday: "" };
  }
  const d = new Date(parts[0], parts[1] - 1, parts[2]);
  return { day: String(parts[2]), weekday: SHORT_DAYS[d.getDay()] ?? "" };
}

function formatRelative(dueAt: number, nowSecs: number): {
  big: string;
  unit: string;
  short: string;
  urgent: boolean;
} {
  const diff = dueAt - nowSecs;
  if (diff < 0) {
    const overdueHours = Math.max(1, Math.round(Math.abs(diff) / 3600));
    if (overdueHours < 48) {
      return {
        big: String(overdueHours),
        unit: "giờ quá hạn",
        short: "quá hạn",
        urgent: true,
      };
    }
    const overdueDays = Math.round(overdueHours / 24);
    return {
      big: String(overdueDays),
      unit: "ngày quá hạn",
      short: "quá hạn",
      urgent: true,
    };
  }
  if (diff < 3600) {
    const mins = Math.max(1, Math.ceil(diff / 60));
    return { big: String(mins), unit: "phút nữa", short: `${mins} phút`, urgent: true };
  }
  if (diff < 24 * 3600) {
    const hours = Math.max(1, Math.round(diff / 3600));
    return { big: String(hours), unit: "giờ nữa", short: `${hours} giờ`, urgent: true };
  }
  const days = Math.round(diff / (24 * 3600));
  return { big: String(days), unit: "ngày nữa", short: `${days} ngày`, urgent: false };
}

function formatShortTime(ts: number | null): string {
  if (!ts) return "";
  const d = new Date(ts * 1000);
  const hh = String(d.getHours()).padStart(2, "0");
  const mm = String(d.getMinutes()).padStart(2, "0");
  return `${hh}:${mm}`;
}

function formatResetTime(ts: number | null): string {
  if (!ts) return "";
  const d = new Date(ts * 1000);
  const hh = String(d.getHours()).padStart(2, "0");
  const mm = String(d.getMinutes()).padStart(2, "0");
  const dd = String(d.getDate()).padStart(2, "0");
  const mo = String(d.getMonth() + 1).padStart(2, "0");
  return `reset ${hh}:${mm} ${dd}/${mo}`;
}

function summarizeQuota(quota: Quota | undefined): {
  remaining: number | null;
  low: boolean;
  stale: boolean;
  tooltip: string;
} {
  if (!quota || quota.windows.length === 0) {
    const statusText =
      quota?.status === "not_installed"
        ? "Chưa cài hoặc chưa gắn status line"
        : quota?.status === "not_logged_in"
          ? "Chưa đăng nhập"
          : "Chưa có dữ liệu";
    return { remaining: null, low: false, stale: false, tooltip: statusText };
  }

  const parts = quota.windows.map((w) => {
    const rem = Math.max(0, Math.min(100, 100 - w.usedPercent));
    const reset = formatResetTime(w.resetsAt);
    return reset
      ? `${w.label}: còn ${Math.round(rem)}% (${reset})`
      : `${w.label}: còn ${Math.round(rem)}%`;
  });
  const bottleneck = quota.windows.reduce((min, w) => {
    const rem = Math.max(0, Math.min(100, 100 - w.usedPercent));
    return Math.min(min, rem);
  }, 100);
  const stale = quota.status === "stale";
  const updated = quota.fetchedAt
    ? `cập nhật ${formatShortTime(Math.floor(quota.fetchedAt / 1000))}`
    : "";
  const tail = [stale ? "số liệu cũ (>30 phút)" : "", updated]
    .filter(Boolean)
    .join(", ");
  const tooltip = tail ? `${parts.join(" | ")} | ${tail}` : parts.join(" | ");
  return {
    remaining: Math.round(bottleneck),
    low: bottleneck <= 20,
    stale,
    tooltip,
  };
}

function formatPastRelative(ts: number | null, nowSecs: number): string {
  if (!ts) return "";
  const diff = Math.max(0, nowSecs - ts);
  if (diff < 3600) {
    const mins = Math.max(1, Math.floor(diff / 60));
    return `${mins} phút`;
  }
  if (diff < 24 * 3600) {
    return `${Math.floor(diff / 3600)} giờ`;
  }
  const days = Math.floor(diff / (24 * 3600));
  if (days === 1) return "hôm qua";
  return `${days} ngày`;
}

function projectSubtitle(p: ProjectView): string {
  if (p.nextStep && p.nextStep.trim()) return p.nextStep;
  if (p.git?.isRepo) {
    if (p.git.dirtyFiles > 0) return `${p.git.dirtyFiles} file chưa commit`;
    if (p.git.lastCommit) return p.git.lastCommit;
    return "Repo sạch";
  }
  return p.folder ?? "Chưa gắn thư mục";
}

const EMPTY_NEXT: NextActionResponse = {
  action: null,
  totalCandidates: 0,
  index: 0,
  suggestedTool: null,
};

export function App() {
  const [snapshot, setSnapshot] = useState<AppSnapshot | null>(null);
  const [deadlines, setDeadlines] = useState<DeadlinesView>(EMPTY_DEADLINES);
  const [quotas, setQuotas] = useState<Quota[]>([]);
  const [projects, setProjects] = useState<ProjectView[]>([]);
  const [nextState, setNextState] = useState<NextActionResponse>(EMPTY_NEXT);
  const [skipIndex, setSkipIndex] = useState(0);
  const [expandedProjId, setExpandedProjId] = useState<string | null>(null);
  const [projectError, setProjectError] = useState<string | null>(null);
  const [refreshingQuotas, setRefreshingQuotas] = useState(false);
  const [view, setView] = useState<"home" | "settings">("home");
  const [showDone, setShowDone] = useState(false);
  const [nowDate, setNowDate] = useState(() => new Date());
  const [hotkeyFeedback, setHotkeyFeedback] = useState<{
    kind: "ok" | "error";
    text: string;
  } | null>(null);
  const [canvasFeedback, setCanvasFeedback] = useState<{
    kind: "ok" | "error";
    text: string;
  } | null>(null);

  useEffect(() => {
    const timer = window.setInterval(() => {
      setNowDate(new Date());
    }, 15000);
    return () => window.clearInterval(timer);
  }, []);

  useEffect(() => {
    let active = true;
    Promise.all([
      invoke<AppSnapshot>("get_app_state"),
      invoke<DeadlinesView>("get_deadlines"),
      invoke<Quota[]>("get_quotas"),
      invoke<ProjectView[]>("get_projects"),
    ])
      .then(
        ([initialState, initialDeadlines, initialQuotas, initialProjects]) => {
          if (!active) return;
          setSnapshot(initialState);
          setDeadlines(initialDeadlines);
          setQuotas(initialQuotas);
          setProjects(initialProjects);
          requestAnimationFrame(() => {
            requestAnimationFrame(() => {
              void invoke("ready_to_show");
            });
          });
        }
      )
      .catch(() => {
        if (active) {
          void invoke("ready_to_show");
        }
      });

    const unlistenState = listen<AppSnapshot>("ciel://state-changed", (ev) => {
      setSnapshot(ev.payload);
    });
    const unlistenDeadlines = listen<DeadlinesView>(
      "ciel://deadlines-changed",
      (ev) => {
        setDeadlines(ev.payload);
      }
    );
    const unlistenQuotas = listen<Quota[]>("ciel://quotas-changed", (ev) => {
      setQuotas(ev.payload);
    });
    const unlistenProjects = listen<ProjectView[]>(
      "ciel://projects-changed",
      (ev) => {
        setProjects(ev.payload);
      }
    );
    const unlistenSettings = listen("ciel://open-settings", () => {
      setView("settings");
      setHotkeyFeedback(null);
      setCanvasFeedback(null);
    });

    return () => {
      active = false;
      void unlistenState.then((fn) => fn());
      void unlistenDeadlines.then((fn) => fn());
      void unlistenQuotas.then((fn) => fn());
      void unlistenProjects.then((fn) => fn());
      void unlistenSettings.then((fn) => fn());
    };
  }, []);

  const nowSecs = Math.floor(nowDate.getTime() / 1000);
  const clock = useMemo(() => formatClock(nowDate), [nowDate]);

  useEffect(() => {
    if (!snapshot) return;
    invoke<NextActionResponse>("get_next_action", { skipIndex })
      .then((res) => setNextState(res))
      .catch(() => {});
  }, [snapshot, deadlines, quotas, projects, skipIndex]);

  const heroAction = nextState.action;

  const { upcomingItems, doneItems } = useMemo(() => {
    const pending = deadlines.items.filter(
      (i) => !i.completed && i.dueAt >= nowSecs - 7 * 86400
    );
    const done = deadlines.items.filter((i) => i.completed);
    const rest =
      heroAction?.kind === "deadline"
        ? pending.filter((i) => i.uid !== heroAction.id)
        : pending;
    return { upcomingItems: rest, doneItems: done };
  }, [deadlines.items, nowSecs, heroAction]);

  const handleTogglePin = useCallback(async () => {
    try {
      await invoke<boolean>("toggle_pin");
    } catch {
      // Event keeps state authoritative
    }
  }, []);

  const handleToggleCollapse = useCallback(async () => {
    try {
      const next = await invoke<boolean>("toggle_collapse");
      if (next) setView("home");
    } catch {
      // Event keeps state authoritative
    }
  }, []);

  const handleThemeChange = useCallback(async (theme: ThemeMode) => {
    try {
      await invoke<ThemeMode>("set_theme", { theme });
    } catch {
      // Event keeps state authoritative
    }
  }, []);

  const handleToggleAutostart = useCallback(async () => {
    if (!snapshot) return;
    try {
      await invoke<boolean>("set_autostart", { enabled: !snapshot.autostart });
    } catch {
      // Event keeps state authoritative
    }
  }, [snapshot]);

  const handleSaveHotkey = useCallback(async (hotkey: string) => {
    setHotkeyFeedback(null);
    try {
      const saved = await invoke<string>("set_hotkey", { hotkeyStr: hotkey });
      setHotkeyFeedback({ kind: "ok", text: `Đã lưu phím tắt: ${saved}` });
    } catch (err) {
      setHotkeyFeedback({ kind: "error", text: String(err) });
    }
  }, []);

  const handleSaveCanvasUrl = useCallback(async (url: string) => {
    setCanvasFeedback(null);
    try {
      const next = await invoke<DeadlinesView>("set_canvas_url", { url });
      setDeadlines(next);
      setCanvasFeedback({
        kind: "ok",
        text: `Đã kết nối và tải ${next.items.length} mục.`,
      });
    } catch (err) {
      setCanvasFeedback({ kind: "error", text: String(err) });
    }
  }, []);

  const handleClearCanvasUrl = useCallback(async () => {
    setCanvasFeedback(null);
    try {
      const next = await invoke<DeadlinesView>("clear_canvas_url");
      setDeadlines(next);
      setCanvasFeedback({ kind: "ok", text: "Đã xóa link Canvas." });
    } catch (err) {
      setCanvasFeedback({ kind: "error", text: String(err) });
    }
  }, []);

  const handleRefreshDeadlines = useCallback(async () => {
    setCanvasFeedback(null);
    try {
      const next = await invoke<DeadlinesView>("refresh_deadlines");
      setDeadlines(next);
      setCanvasFeedback({
        kind: "ok",
        text: `Đã tải lại ${next.items.length} mục.`,
      });
    } catch (err) {
      setCanvasFeedback({ kind: "error", text: String(err) });
    }
  }, []);

  const handleRefreshQuotas = useCallback(async () => {
    setRefreshingQuotas(true);
    try {
      const next = await invoke<Quota[]>("refresh_quotas");
      setQuotas(next);
    } catch {
      // Event keeps state authoritative
    } finally {
      setRefreshingQuotas(false);
    }
  }, []);

  const handleOpenProject = useCallback(
    async (id: string, target: "folder" | "editor" | "terminal" | "link") => {
      setProjectError(null);
      try {
        await invoke("open_project_target", { id, target });
      } catch (err) {
        setProjectError(String(err));
      }
    },
    []
  );

  const handleRemoveProject = useCallback(async (id: string) => {
    setProjectError(null);
    try {
      const next = await invoke<ProjectView[]>("remove_project", { id });
      setProjects(next);
      setExpandedProjId((cur) => (cur === id ? null : cur));
    } catch (err) {
      setProjectError(String(err));
    }
  }, []);

  const handleToggleCompleted = useCallback(async (uid: string) => {
    try {
      const next = await invoke<DeadlinesView>("toggle_deadline_completed", {
        uid,
      });
      setDeadlines(next);
    } catch {
      // Event keeps state authoritative
    }
  }, []);

  const handlePrimaryAction = useCallback(async () => {
    if (heroAction?.kind === "deadline" && heroAction.url) {
      try {
        await invoke("open_https_url", { url: heroAction.url });
        return;
      } catch {
        // Fallback below
      }
    }
    if (heroAction?.kind === "project") {
      if (heroAction.folder) {
        await handleOpenProject(heroAction.id, "editor").catch(() =>
          handleOpenProject(heroAction.id, "folder")
        );
        return;
      }
      if (heroAction.url) {
        try {
          await invoke("open_https_url", { url: heroAction.url });
          return;
        } catch {
          // Fallback below
        }
      }
    }
    setHotkeyFeedback(null);
    setCanvasFeedback(null);
    setView("settings");
  }, [heroAction, handleOpenProject]);

  const handleNextCandidate = useCallback(() => {
    setSkipIndex((idx) => idx + 1);
  }, []);

  const handleHide = useCallback(async () => {
    await invoke("hide_window");
  }, []);

  useEffect(() => {
    function onKeyDown(e: KeyboardEvent) {
      if (e.key === "Escape") {
        if (view === "settings") {
          setView("home");
        } else {
          void handleHide();
        }
        return;
      }
      if (
        e.key === "Enter" &&
        view === "home" &&
        snapshot &&
        !snapshot.collapsed &&
        document.activeElement === document.body
      ) {
        void handlePrimaryAction();
      }
    }
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [view, snapshot, handleHide, handlePrimaryAction]);

  if (!snapshot) return null;

  const heroRel =
    heroAction && heroAction.dueAt !== null
      ? formatRelative(heroAction.dueAt, nowSecs)
      : null;
  const heroSubtitleParts = [
    heroAction?.subtitle ?? heroAction?.reason ?? "",
    nextState.suggestedTool
      ? `nên dùng ${nextState.suggestedTool.label}`
      : "",
  ].filter(Boolean);

  if (snapshot.collapsed) {
    return (
      <>
        <CrystalDefs />
        <div className="pill-shell" data-theme={snapshot.theme}>
          <div className="pill" data-tauri-drag-region>
            <CielLogo size={24} />
            <div className="pill-text" data-tauri-drag-region>
              <span>{heroAction ? heroAction.title : "Ciel"}</span>
              {heroRel ? (
                <strong className={heroRel.urgent ? "is-urgent" : ""}>
                  {heroRel.short}
                </strong>
              ) : heroAction ? (
                <small>đang dở</small>
              ) : (
                <small>Chưa có hạn</small>
              )}
            </div>
            <button
              type="button"
              className="pill-btn"
              aria-label="Mở rộng"
              onClick={handleToggleCollapse}
            >
              <Maximize2 size={14} strokeWidth={1.85} />
            </button>
          </div>
        </div>
      </>
    );
  }

  if (view === "settings") {
    return (
      <>
        <CrystalDefs />
        <SettingsView
          snapshot={snapshot}
          deadlines={deadlines}
          onBack={() => setView("home")}
          onThemeChange={handleThemeChange}
          onTogglePin={handleTogglePin}
          onToggleAutostart={handleToggleAutostart}
          onSaveHotkey={handleSaveHotkey}
          onSaveCanvasUrl={handleSaveCanvasUrl}
          onClearCanvasUrl={handleClearCanvasUrl}
          onRefreshDeadlines={handleRefreshDeadlines}
          onHide={handleHide}
          hotkeyFeedback={hotkeyFeedback}
          canvasFeedback={canvasFeedback}
        />
      </>
    );
  }

  return (
    <>
      <CrystalDefs />
      <main className="widget" data-theme={snapshot.theme}>
        <header className="hero" data-tauri-drag-region>
          <HeroScene />
          <div className="bar" data-tauri-drag-region>
            <div className="bar-brand">
              <CielLogo size={20} />
              <b>Ciel</b>
            </div>
            <time>{clock}</time>
            <button
              type="button"
              className="icon-btn"
              aria-label="Cài đặt"
              title="Cài đặt"
              onClick={() => {
                setHotkeyFeedback(null);
                setCanvasFeedback(null);
                setView("settings");
              }}
            >
              <Settings size={15} strokeWidth={1.75} />
            </button>
            <button
              type="button"
              className={`icon-btn ${snapshot.pinned ? "is-active" : ""}`}
              aria-label={snapshot.pinned ? "Bỏ ghim" : "Ghim trên cùng"}
              title={snapshot.pinned ? "Bỏ ghim" : "Ghim trên cùng"}
              aria-pressed={snapshot.pinned}
              onClick={handleTogglePin}
            >
              {snapshot.pinned ? (
                <PinOff size={15} strokeWidth={1.75} />
              ) : (
                <Pin size={15} strokeWidth={1.75} />
              )}
            </button>
            <button
              type="button"
              className="icon-btn"
              aria-label="Thu gọn"
              title="Thu gọn"
              onClick={handleToggleCollapse}
            >
              <Minimize2 size={15} strokeWidth={1.75} />
            </button>
          </div>

          <div className="now">
            {heroAction ? (
              <>
                {heroRel ? (
                  <div className={`count ${heroRel.urgent ? "is-urgent" : ""}`}>
                    <strong className="is-big">{heroRel.big}</strong>
                    <span>{heroRel.unit}</span>
                  </div>
                ) : (
                  <div className="count">
                    <strong>Đang dở</strong>
                  </div>
                )}
                <h1 title={heroAction.title}>{heroAction.title}</h1>
                <p className="sub" title={heroSubtitleParts.join(" | ")}>
                  {heroSubtitleParts.join(", ")}
                </p>
              </>
            ) : (
              <>
                <div className="count">
                  <strong>Sẵn sàng</strong>
                </div>
                <h1>
                  {deadlines.hasFeedUrl
                    ? "Không còn hạn gần"
                    : "Chưa có hạn sắp tới"}
                </h1>
                <p className="sub">
                  {deadlines.hasFeedUrl
                    ? `Cập nhật ${formatShortTime(deadlines.fetchedAt)}`
                    : `Phím tắt ${snapshot.hotkey}`}
                </p>
              </>
            )}
          </div>
        </header>

        <div className="acts">
          <button type="button" className="go" onClick={() => void handlePrimaryAction()}>
            {heroAction && (heroAction.url || heroAction.folder)
              ? "Mở đồ làm"
              : "Cài đặt"}
            <kbd>Enter</kbd>
          </button>
          <button
            type="button"
            className="alt"
            aria-label="Cái khác"
            title="Cái khác"
            disabled={nextState.totalCandidates <= 1}
            onClick={handleNextCandidate}
          >
            <Shuffle size={15} strokeWidth={1.75} />
          </button>
        </div>

        <div className="list">
          {snapshot.hotkeyError && (
            <div className="notice" role="alert">
              <AlertCircle size={14} strokeWidth={1.85} />
              <span>{snapshot.hotkeyError}</span>
            </div>
          )}

          {deadlines.error && (
            <div className="notice" role="alert">
              <AlertCircle size={14} strokeWidth={1.85} />
              <span>
                {deadlines.error}
                {deadlines.fetchedAt
                  ? ` (dữ liệu lúc ${formatShortTime(deadlines.fetchedAt)})`
                  : ""}
              </span>
            </div>
          )}

          <section>
            <div className="section-head">
              <h2 className="section-title">Sau đó</h2>
              {deadlines.fetchedAt && (
                <span className="section-meta">
                  {formatShortTime(deadlines.fetchedAt)}
                </span>
              )}
            </div>

            {upcomingItems.length > 0 ? (
              upcomingItems.slice(0, 12).map((item) => {
                const badge = formatDateBadge(item.dateKey);
                const rel = formatRelative(item.dueAt, nowSecs);
                return (
                  <div
                    className={`row ${rel.urgent ? "is-urgent" : ""}`}
                    key={item.uid}
                  >
                    <span className="date">
                      <b>{badge.day}</b>
                      <small>{badge.weekday}</small>
                    </span>
                    <div className="t">
                      <p title={item.title}>{item.title}</p>
                      <small>
                        {item.course ??
                          (item.kind === "assignment" ? "Bài tập" : "Sự kiện")}
                      </small>
                    </div>
                    <span className="when">{rel.short}</span>
                    <button
                      type="button"
                      className="tick-btn"
                      aria-label={`Đánh dấu xong ${item.title}`}
                      onClick={() => void handleToggleCompleted(item.uid)}
                    >
                      <Diamond size={14} strokeWidth={1.75} />
                    </button>
                  </div>
                );
              })
            ) : (
              <div className="row is-muted">
                <span className="date" aria-hidden="true">
                  <CalendarClock size={15} strokeWidth={1.75} />
                </span>
                <div className="t">
                  <p>
                    {deadlines.hasFeedUrl
                      ? "Không còn lịch khác"
                      : "Chưa kết nối Canvas"}
                  </p>
                  <small>
                    {deadlines.hasFeedUrl
                      ? "Đã cập nhật mới nhất"
                      : "Dán link Calendar Feed trong Cài đặt"}
                  </small>
                </div>
                <span className="when">trống</span>
              </div>
            )}

            {doneItems.length > 0 && (
              <>
                <button
                  type="button"
                  className="done-toggle"
                  onClick={() => setShowDone((v) => !v)}
                >
                  {showDone ? (
                    <ChevronDown size={13} strokeWidth={1.85} />
                  ) : (
                    <ChevronRight size={13} strokeWidth={1.85} />
                  )}
                  Đã xong ({doneItems.length})
                </button>
                {showDone &&
                  doneItems.map((item) => {
                    const badge = formatDateBadge(item.dateKey);
                    return (
                      <div className="row is-done" key={item.uid}>
                        <span className="date">
                          <b>{badge.day}</b>
                          <small>{badge.weekday}</small>
                        </span>
                        <div className="t">
                          <p title={item.title}>{item.title}</p>
                          <small>{item.course ?? "Đã đánh dấu"}</small>
                        </div>
                        <button
                          type="button"
                          className="tick-btn is-checked"
                          aria-label={`Bỏ đánh dấu ${item.title}`}
                          onClick={() => void handleToggleCompleted(item.uid)}
                        >
                          <Check size={14} strokeWidth={2.2} />
                        </button>
                      </div>
                    );
                  })}
              </>
            )}
          </section>

          <section>
            <h2 className="section-title">Đang dở</h2>
            {projectError && (
              <div className="notice" role="alert" style={{ margin: "0 8px 6px" }}>
                <AlertCircle size={14} strokeWidth={1.85} />
                <span>{projectError}</span>
              </div>
            )}
            {projects.length > 0 ? (
              projects.map((proj) => {
                const isOpen = expandedProjId === proj.id;
                const Icon = proj.git?.isRepo ? GitBranch : Folder;
                return (
                  <div
                    className={`proj-wrap ${isOpen ? "is-open" : ""}`}
                    key={proj.id}
                  >
                    <button
                      type="button"
                      className="row proj-row-btn"
                      onClick={() =>
                        setExpandedProjId(isOpen ? null : proj.id)
                      }
                    >
                      <span className="date" aria-hidden="true">
                        <Icon size={15} strokeWidth={1.75} />
                      </span>
                      <div className="t">
                        <p title={proj.name}>{proj.name}</p>
                        <small title={projectSubtitle(proj)}>
                          {projectSubtitle(proj)}
                        </small>
                      </div>
                      <span className="when">
                        {formatPastRelative(proj.lastModifiedAt, nowSecs)}
                      </span>
                    </button>
                    {isOpen && (
                      <div className="proj-actions">
                        {proj.folder && (
                          <>
                            <button
                              type="button"
                              className="chip-btn"
                              aria-label="Mở thư mục"
                              onClick={() =>
                                void handleOpenProject(proj.id, "folder")
                              }
                            >
                              <FolderOpen size={12} strokeWidth={1.85} />
                              Thư mục
                            </button>
                            <button
                              type="button"
                              className="chip-btn"
                              aria-label="Mở editor"
                              onClick={() =>
                                void handleOpenProject(proj.id, "editor")
                              }
                            >
                              <Code2 size={12} strokeWidth={1.85} />
                              Code
                            </button>
                            <button
                              type="button"
                              className="chip-btn"
                              aria-label="Mở terminal"
                              onClick={() =>
                                void handleOpenProject(proj.id, "terminal")
                              }
                            >
                              <Terminal size={12} strokeWidth={1.85} />
                              Term
                            </button>
                          </>
                        )}
                        {proj.url && (
                          <button
                            type="button"
                            className="chip-btn"
                            aria-label="Mở link"
                            onClick={() =>
                              void handleOpenProject(proj.id, "link")
                            }
                          >
                            <ExternalLink size={12} strokeWidth={1.85} />
                            Link
                          </button>
                        )}
                        <button
                          type="button"
                          className="chip-btn is-danger"
                          aria-label={`Xóa ${proj.name}`}
                          onClick={() => void handleRemoveProject(proj.id)}
                        >
                          <Trash2 size={12} strokeWidth={1.85} />
                        </button>
                      </div>
                    )}
                  </div>
                );
              })
            ) : (
              <div className="row is-muted">
                <span className="date" aria-hidden="true">
                  <Folder size={15} strokeWidth={1.75} />
                </span>
                <div className="t">
                  <p>Chưa có việc đang dở</p>
                  <small>Kéo thả thư mục vào cửa sổ này</small>
                </div>
                <span className="when">trống</span>
              </div>
            )}
          </section>
        </div>

        <div className="quota">
          <div className="quota-head">
            <h2 className="section-title">Quota còn lại</h2>
            <button
              type="button"
              className="mini-icon-btn"
              aria-label="Cập nhật quota"
              title="Cập nhật quota"
              disabled={refreshingQuotas}
              onClick={() => void handleRefreshQuotas()}
            >
              <RefreshCw size={12} strokeWidth={1.85} />
            </button>
          </div>
          {QUOTA_ORDER.map((provider) => {
            const q = quotas.find((item) => item.provider === provider);
            const info = summarizeQuota(q);
            const filled =
              info.remaining === null
                ? 0
                : Math.round((info.remaining / 100) * 16);
            return (
              <div
                className={`q ${info.low ? "low" : ""} ${info.stale ? "is-stale" : ""}`}
                key={provider}
                title={info.tooltip}
              >
                <span>{QUOTA_LABELS[provider]}</span>
                <span className="seg" aria-hidden="true">
                  {Array.from({ length: 16 }, (_, i) => (
                    <i key={i} className={i < filled ? "on" : ""} />
                  ))}
                </span>
                <span
                  className={`q-val ${info.remaining !== null ? "is-num" : ""}`}
                >
                  {info.remaining !== null ? `${info.remaining}%` : "chưa có"}
                </span>
              </div>
            );
          })}
        </div>
      </main>
    </>
  );
}

export default App;
