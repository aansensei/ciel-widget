import { useCallback, useEffect, useMemo, useRef, useState } from "react";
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
  Pencil,
  Plus,
  RefreshCw,
  Settings,
  Shuffle,
  Terminal,
  Trash2,
} from "lucide-react";
import { CielLogo, CrystalDefs, HeroScene } from "./components/CrystalArt";
import { AgentsSection } from "./components/AgentsSection";
import { agentName, agentStatus, AGENT_NAMES } from "./components/agentText";
import { GcalEventForm, type GcalFormValues } from "./components/GcalEventForm";
import { PillGrips, type PillPreview } from "./components/PillGrips";
import { MiniWidget } from "./components/MiniWidget";
import { WindowControls } from "./components/WindowControls";
import { QuitDialog } from "./components/QuitDialog";
import { ProjectForm, type ProjectFormValues } from "./components/ProjectForm";
import { SettingsView } from "./components/SettingsView";
import {
  QUOTA_LABELS,
  QUOTA_ORDER,
  type AgentsView,
  type AppSnapshot,
  type DeadlineItem,
  type DeadlinesView,
  type CalendarProvider,
  type GcalEvent,
  type GcalView,
  type NextActionResponse,
  type ProjectView,
  type Quota,
  type QuotaTab,
  type QuotaWindow,
  type Section,
  type ThemeMode,
} from "./types";
import { STRINGS, windowLabel, type Language, type Strings } from "./i18n";

const EMPTY_DEADLINES: DeadlinesView = {
  hasFeedUrl: false,
  hasOutlookLink: false,
  hasAppleLink: false,
  fetchedAt: null,
  error: null,
  items: [],
};

const EMPTY_GCAL: GcalView = {
  provider: "google",
  hasCredentials: false,
  connected: false,
  connecting: false,
  fetchedAt: null,
  error: null,
  events: [],
};

function formatClock(now: Date, t: Strings): string {
  const day = t.days[now.getDay()];
  const hh = String(now.getHours()).padStart(2, "0");
  const mm = String(now.getMinutes()).padStart(2, "0");
  return `${day} ${hh}:${mm}`;
}

function formatDateBadge(dateKey: string, t: Strings): { day: string; weekday: string } {
  const parts = dateKey.split("-").map(Number);
  if (parts.length !== 3 || parts.some(Number.isNaN)) {
    return { day: "--", weekday: "" };
  }
  const d = new Date(parts[0], parts[1] - 1, parts[2]);
  return { day: String(parts[2]), weekday: t.shortDays[d.getDay()] ?? "" };
}

/** "1 days left" reads as "1 day left". Vietnamese units have no plural and pass through. */
function countedUnit(count: number, unit: string): string {
  return count === 1 ? unit.replace(/^(minute|hour|day)s /, "$1 ") : unit;
}

function formatRelative(dueAt: number, nowSecs: number, t: Strings): {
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
        unit: countedUnit(overdueHours, t.hoursOverdue),
        short: t.overdue,
        urgent: true,
      };
    }
    const overdueDays = Math.round(overdueHours / 24);
    return {
      big: String(overdueDays),
      unit: countedUnit(overdueDays, t.daysOverdue),
      short: t.overdue,
      urgent: true,
    };
  }
  if (diff < 3600) {
    const mins = Math.max(1, Math.ceil(diff / 60));
    return { big: String(mins), unit: countedUnit(mins, t.minutesLeft), short: t.minutes(mins), urgent: true };
  }
  if (diff < 24 * 3600) {
    const hours = Math.max(1, Math.round(diff / 3600));
    return { big: String(hours), unit: countedUnit(hours, t.hoursLeft), short: t.hours(hours), urgent: true };
  }
  const days = Math.round(diff / (24 * 3600));
  return { big: String(days), unit: countedUnit(days, t.daysLeft), short: t.days_(days), urgent: false };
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

function formatResetClock(ts: number | null, nowSecs: number, t: Strings): string {
  if (!ts) return "";
  const d = new Date(ts * 1000);
  const now = new Date(nowSecs * 1000);
  const hh = String(d.getHours()).padStart(2, "0");
  const mm = String(d.getMinutes()).padStart(2, "0");
  const sameDay =
    d.getFullYear() === now.getFullYear() &&
    d.getMonth() === now.getMonth() &&
    d.getDate() === now.getDate();
  if (sameDay) return `${hh}:${mm}`;
  return `${t.shortDays[d.getDay()] ?? ""} ${hh}:${mm}`.trim();
}

function formatResetCountdownFull(
  resetsAt: number | null,
  nowSecs: number,
  t: Strings
): string {
  if (!resetsAt) return "";
  const diff = resetsAt - nowSecs;
  if (diff <= 0) return t.resetSoon;
  const totalMins = Math.max(1, Math.ceil(diff / 60));
  if (totalMins < 24 * 60) {
    const h = Math.floor(totalMins / 60);
    const m = totalMins % 60;
    return t.resetInFull(t.resetDurationHM(h, m));
  }
  const totalHours = Math.floor(totalMins / 60);
  const d = Math.floor(totalHours / 24);
  const h = totalHours % 24;
  return t.resetInFull(t.resetDurationDH(d, h));
}

function matchesQuotaTab(win: QuotaWindow, tab: QuotaTab): boolean {
  const mins = win.durationMins;
  if (mins === null || mins === undefined || mins <= 0) return false;
  if (tab === "hourly") return mins < 24 * 60;
  return mins >= 7 * 24 * 60;
}

function summarizeQuotaForTab(
  quota: Quota | undefined,
  tab: QuotaTab,
  language: Language,
  nowSecs: number
): {
  remaining: number | null;
  emptyText: string;
  resetClock: string;
  resetCountdown: string;
  low: boolean;
  stale: boolean;
  tooltip: string;
} {
  const t = STRINGS[language];
  const noTabText = tab === "hourly" ? t.noHourlyLimit : t.noWeeklyLimit;
  if (!quota || quota.windows.length === 0) {
    const statusText =
      quota?.status === "not_installed"
        ? t.notInstalled
        : quota?.status === "not_logged_in"
          ? t.notLoggedIn
          : t.noData;
    return {
      remaining: null,
      emptyText: t.none,
      resetClock: "",
      resetCountdown: "",
      low: false,
      stale: false,
      tooltip: statusText,
    };
  }

  const matching = quota.windows.filter((w) => matchesQuotaTab(w, tab));
  const allParts = quota.windows.map((w) => {
    const rem = Math.max(0, Math.min(100, 100 - w.usedPercent));
    const reset = formatResetTime(w.resetsAt);
    const line = t.remaining(windowLabel(w.label, language), Math.round(rem));
    return reset ? `${line} (${reset})` : line;
  });
  const stale = quota.status === "stale";
  const updated = quota.fetchedAt
    ? t.updatedAt(formatShortTime(Math.floor(quota.fetchedAt / 1000)))
    : "";
  const tail = [stale ? t.staleData : "", updated]
    .filter(Boolean)
    .join(", ");

  if (matching.length === 0) {
    return {
      remaining: null,
      emptyText: noTabText,
      resetClock: "",
      resetCountdown: "",
      low: false,
      stale,
      tooltip: [noTabText, ...allParts, tail].filter(Boolean).join(" | "),
    };
  }

  // Pick the lowest remaining % window inside this tab (e.g. multiple Antigravity groups).
  let chosen = matching[0];
  let chosenRem = Math.max(0, Math.min(100, 100 - chosen.usedPercent));
  for (const w of matching.slice(1)) {
    const rem = Math.max(0, Math.min(100, 100 - w.usedPercent));
    const closerReset =
      w.resetsAt !== null &&
      (chosen.resetsAt === null || w.resetsAt < chosen.resetsAt);
    if (rem < chosenRem || (rem === chosenRem && closerReset)) {
      chosen = w;
      chosenRem = rem;
    }
  }

  const tabParts = matching.map((w) => {
    const rem = Math.max(0, Math.min(100, 100 - w.usedPercent));
    const reset = formatResetClock(w.resetsAt, nowSecs, t);
    const line = t.remaining(windowLabel(w.label, language), Math.round(rem));
    return reset ? `${line} (${t.resetAt(reset)})` : line;
  });

  const tooltip = [tabParts.join(" | "), tail].filter(Boolean).join(" | ");
  return {
    remaining: Math.round(chosenRem),
    emptyText: "",
    resetClock: formatResetClock(chosen.resetsAt, nowSecs, t),
    resetCountdown: formatResetCountdownFull(chosen.resetsAt, nowSecs, t),
    low: chosenRem <= 20,
    stale,
    tooltip,
  };
}

function formatPastRelative(ts: number | null, nowSecs: number, t: Strings): string {
  if (!ts) return "";
  const diff = Math.max(0, nowSecs - ts);
  if (diff < 3600) {
    const mins = Math.max(1, Math.floor(diff / 60));
    return t.minutes(mins);
  }
  if (diff < 24 * 3600) {
    return t.hours(Math.floor(diff / 3600));
  }
  const days = Math.floor(diff / (24 * 3600));
  if (days === 1) return t.yesterday;
  return t.days_(days);
}

function projectSubtitle(p: ProjectView, t: Strings): string {
  if (p.nextStep && p.nextStep.trim()) return p.nextStep;
  if (p.agent) {
    const name = AGENT_NAMES[p.agent.source];
    return p.agent.note ? `${name}: ${p.agent.note}` : t.agentWorkedHere(name);
  }
  if (p.git?.isRepo) {
    if (p.git.dirtyFiles > 0) return t.uncommitted(p.git.dirtyFiles);
    if (p.git.lastCommit) return p.git.lastCommit;
    return t.cleanRepo;
  }
  return p.folder ?? t.noFolder;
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
  const [gcal, setGcal] = useState<GcalView>(EMPTY_GCAL);
  const [outlook, setOutlook] = useState<GcalView>({ ...EMPTY_GCAL, provider: "outlook" });
  const [creatingGcal, setCreatingGcal] = useState(false);
  const [editingGcalId, setEditingGcalId] = useState<string | null>(null);
  const [quotas, setQuotas] = useState<Quota[]>([]);
  const [agents, setAgents] = useState<AgentsView>({
    events: [],
    claudeHook: false,
    antigravityHook: false,
    autoProjects: true,
    notifyRuns: true,
    notifyResets: true,
  });
  const [projects, setProjects] = useState<ProjectView[]>([]);
  const [nextState, setNextState] = useState<NextActionResponse>(EMPTY_NEXT);
  const [skipIndex, setSkipIndex] = useState(0);
  const [expandedProjId, setExpandedProjId] = useState<string | null>(null);
  const [editingProjId, setEditingProjId] = useState<string | null>(null);
  const [creatingProj, setCreatingProj] = useState(false);
  const [projectError, setProjectError] = useState<string | null>(null);
  const [refreshingQuotas, setRefreshingQuotas] = useState(false);
  const [view, setView] = useState<"home" | "settings">("home");
  const [confirmQuit, setConfirmQuit] = useState(false);
  const [pillPreview, setPillPreview] = useState<PillPreview | null>(null);
  const [scenePaused, setScenePaused] = useState(() =>
    typeof document !== "undefined" ? document.hidden : false
  );
  const heroRef = useRef<HTMLElement | null>(null);
  const parallaxRafRef = useRef<number | null>(null);

  useEffect(() => {
    const onVisibility = () => setScenePaused(document.hidden);
    document.addEventListener("visibilitychange", onVisibility);
    return () => {
      document.removeEventListener("visibilitychange", onVisibility);
      if (parallaxRafRef.current !== null) {
        window.cancelAnimationFrame(parallaxRafRef.current);
      }
    };
  }, []);

  const handleHeroPointerMove = useCallback(
    (e: React.PointerEvent<HTMLElement>) => {
      const el = heroRef.current;
      if (!el || scenePaused || snapshot?.sceneMotion === false) return;
      const rect = el.getBoundingClientRect();
      if (rect.width === 0 || rect.height === 0) return;
      const px = Math.max(-1, Math.min(1, ((e.clientX - rect.left) / rect.width) * 2 - 1));
      const py = Math.max(-1, Math.min(1, ((e.clientY - rect.top) / rect.height) * 2 - 1));
      if (parallaxRafRef.current !== null) {
        window.cancelAnimationFrame(parallaxRafRef.current);
      }
      parallaxRafRef.current = window.requestAnimationFrame(() => {
        el.style.setProperty("--px", px.toFixed(3));
        el.style.setProperty("--py", py.toFixed(3));
        parallaxRafRef.current = null;
      });
    },
    [scenePaused, snapshot?.sceneMotion]
  );

  const handleHeroPointerLeave = useCallback(() => {
    const el = heroRef.current;
    if (!el) return;
    if (parallaxRafRef.current !== null) {
      window.cancelAnimationFrame(parallaxRafRef.current);
      parallaxRafRef.current = null;
    }
    el.style.setProperty("--px", "0");
    el.style.setProperty("--py", "0");
  }, []);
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
      invoke<GcalView>("get_gcal", { provider: "google" }),
      invoke<GcalView>("get_gcal", { provider: "outlook" }),
      invoke<Quota[]>("get_quotas"),
      invoke<ProjectView[]>("get_projects"),
    ])
      .then(
        ([
          initialState,
          initialDeadlines,
          initialGcal,
          initialOutlook,
          initialQuotas,
          initialProjects,
        ]) => {
          if (!active) return;
          setSnapshot(initialState);
          setDeadlines(initialDeadlines);
          setGcal(initialGcal);
          setOutlook(initialOutlook);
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
    const unlistenGcal = listen<GcalView>("ciel://gcal-changed", (ev) => {
      (ev.payload.provider === "outlook" ? setOutlook : setGcal)(ev.payload);
    });
    const unlistenQuotas = listen<Quota[]>("ciel://quotas-changed", (ev) => {
      setQuotas(ev.payload);
    });
    const unlistenProjects = listen<ProjectView[]>(
      "ciel://projects-changed",
      (ev) => {
        setProjects(ev.payload);
      }
    );
    void invoke<AgentsView>("get_agents")
      .then((view) => active && setAgents(view))
      .catch(() => {});
    const unlistenAgents = listen<AgentsView>("ciel://agents-changed", (ev) => {
      setAgents(ev.payload);
    });
    const unlistenSettings = listen("ciel://open-settings", () => {
      setView("settings");
      setHotkeyFeedback(null);
      setCanvasFeedback(null);
    });

    return () => {
      active = false;
      void unlistenState.then((fn) => fn());
      void unlistenDeadlines.then((fn) => fn());
      void unlistenGcal.then((fn) => fn());
      void unlistenQuotas.then((fn) => fn());
      void unlistenProjects.then((fn) => fn());
      void unlistenSettings.then((fn) => fn());
      void unlistenAgents.then((fn) => fn());
    };
  }, []);

  const nowSecs = Math.floor(nowDate.getTime() / 1000);
  const language: Language = snapshot?.language ?? "vi";
  const t = STRINGS[language];
  const clock = useMemo(() => formatClock(nowDate, t), [nowDate, t]);

  useEffect(() => {
    document.documentElement.lang = language;
  }, [language]);

  useEffect(() => {
    if (!snapshot) return;
    invoke<NextActionResponse>("get_next_action", { skipIndex })
      .then((res) => setNextState(res))
      .catch(() => {});
  }, [snapshot, deadlines, gcal, outlook, quotas, projects, skipIndex]);

  const handleLanguageChange = useCallback(async (next: Language) => {
    setHotkeyFeedback(null);
    setCanvasFeedback(null);
    setProjectError(null);
    try {
      await invoke("set_language", { language: next });
    } catch {
      // Event keeps state authoritative
    }
  }, []);

  const heroAction = nextState.action;
  const providers = [gcal, outlook].filter((c) => c.connected).map((c) => c.provider);
  const hasCalendar =
    providers.length > 0 ||
    deadlines.hasFeedUrl ||
    deadlines.hasOutlookLink ||
    deadlines.hasAppleLink;

  type UpNextRow =
    | { source: "canvas"; dueAt: number; key: string; item: DeadlineItem }
    | { source: "gcal"; dueAt: number; key: string; provider: CalendarProvider; event: GcalEvent };

  const { upcomingRows, doneItems } = useMemo(() => {
    const pendingCanvas = deadlines.items
      .filter((i) => !i.completed && i.dueAt >= nowSecs - 7 * 86400)
      .filter((i) => !(heroAction?.kind === "deadline" && heroAction.id === i.uid));
    const pendingEvents = [gcal, outlook].flatMap((account) => {
      const prefix = account.provider === "google" ? "gcal" : "outlook";
      return account.events
        .filter(
          (ev) => !(heroAction?.kind === "deadline" && heroAction.id === `${prefix}:${ev.id}`)
        )
        .map((event) => ({
          source: "gcal" as const,
          dueAt: event.dueAt,
          key: `${prefix}:${event.id}`,
          provider: account.provider,
          event,
        }));
    });
    const merged: UpNextRow[] = [
      ...pendingCanvas.map((item) => ({
        source: "canvas" as const,
        dueAt: item.dueAt,
        key: item.uid,
        item,
      })),
      ...pendingEvents,
    ];
    merged.sort((a, b) => a.dueAt - b.dueAt);
    const done = deadlines.items.filter((i) => i.completed);
    return { upcomingRows: merged, doneItems: done };
  }, [deadlines.items, gcal, outlook, nowSecs, heroAction]);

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
      setHotkeyFeedback({ kind: "ok", text: t.hotkeySaved(saved) });
    } catch (err) {
      setHotkeyFeedback({ kind: "error", text: String(err) });
    }
  }, [t]);

  const handleSaveCanvasUrl = useCallback(async (url: string) => {
    setCanvasFeedback(null);
    try {
      const next = await invoke<DeadlinesView>("set_canvas_url", { url });
      setDeadlines(next);
      setCanvasFeedback({
        kind: "ok",
        text: t.connected(next.items.length),
      });
    } catch (err) {
      setCanvasFeedback({ kind: "error", text: String(err) });
    }
  }, [t]);

  const handleClearCanvasUrl = useCallback(async () => {
    setCanvasFeedback(null);
    try {
      const next = await invoke<DeadlinesView>("clear_canvas_url");
      setDeadlines(next);
      setCanvasFeedback({ kind: "ok", text: t.linkRemoved });
    } catch (err) {
      setCanvasFeedback({ kind: "error", text: String(err) });
    }
  }, [t]);

  const handleRefreshDeadlines = useCallback(async () => {
    setCanvasFeedback(null);
    try {
      const next = await invoke<DeadlinesView>("refresh_deadlines");
      setDeadlines(next);
      setCanvasFeedback({
        kind: "ok",
        text: t.reloaded(next.items.length),
      });
    } catch (err) {
      setCanvasFeedback({ kind: "error", text: String(err) });
    }
  }, [t]);

  const applyCalendar = useCallback((view: GcalView) => {
    (view.provider === "outlook" ? setOutlook : setGcal)(view);
  }, []);

  const handleCreateGcalEvent = useCallback(
    async (values: GcalFormValues) => {
      const next = await invoke<GcalView>("create_gcal_event", {
        provider: values.provider,
        title: values.title,
        dateKey: values.dateKey,
        startTime: values.startTime || null,
        durationMins: 60,
      });
      applyCalendar(next);
      setCreatingGcal(false);
    },
    [applyCalendar]
  );

  const handleUpdateGcalEvent = useCallback(
    async (provider: CalendarProvider, event: GcalEvent, values: GcalFormValues) => {
      const next = await invoke<GcalView>("update_gcal_event", {
        provider,
        eventId: event.id,
        title: values.title,
        dateKey: values.dateKey,
        startTime: values.startTime || null,
        // The length only carries over while the event stays all-day or stays timed.
        durationMins: event.allDay === !values.startTime ? event.durationMins : null,
      });
      applyCalendar(next);
      setEditingGcalId(null);
    },
    [applyCalendar]
  );

  const handleDeleteGcalEvent = useCallback(
    async (provider: CalendarProvider, eventId: string) => {
      const next = await invoke<GcalView>("delete_gcal_event", { provider, eventId });
      applyCalendar(next);
      setEditingGcalId(null);
    },
    [applyCalendar]
  );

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

  const handleQuotaTabChange = useCallback(async (tab: QuotaTab) => {
    try {
      await invoke("set_quota_tab", { tab });
    } catch {
      // Event keeps state authoritative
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
      setEditingProjId((cur) => (cur === id ? null : cur));
    } catch (err) {
      setProjectError(String(err));
    }
  }, []);

  const handleCreateProject = useCallback(async (values: ProjectFormValues) => {
    const next = await invoke<ProjectView[]>("create_project", {
      name: values.name,
      nextStep: values.nextStep || null,
      url: values.url || null,
      dueAt: values.dueAt,
    });
    setProjects(next);
    setCreatingProj(false);
    setProjectError(null);
  }, []);

  const handleUpdateProject = useCallback(
    async (id: string, values: ProjectFormValues) => {
      const next = await invoke<ProjectView[]>("update_project", {
        id,
        name: values.name,
        nextStep: values.nextStep || null,
        url: values.url || null,
        dueAt: values.dueAt,
      });
      setProjects(next);
      setEditingProjId(null);
      setProjectError(null);
    },
    []
  );

  const handleDismissAgents = useCallback(async (keys: string[]) => {
    try {
      setAgents(await invoke<AgentsView>("dismiss_agents", { keys }));
    } catch {
      // Event keeps state authoritative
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
      // The quit dialog handles its own keys.
      if (confirmQuit) return;
      if (e.key === "Escape") {
        if (creatingProj || editingProjId || creatingGcal || editingGcalId) {
          setCreatingProj(false);
          setEditingProjId(null);
          setCreatingGcal(false);
          setEditingGcalId(null);
        } else if (view === "settings") {
          setView("home");
        } else {
          void handleHide();
        }
        return;
      }
      if (
        e.key === "Enter" &&
        view === "home" &&
        snapshot?.widgetSize !== "mini" &&
        !creatingProj &&
        !editingProjId &&
        !creatingGcal &&
        !editingGcalId &&
        snapshot &&
        !snapshot.collapsed &&
        document.activeElement === document.body
      ) {
        void handlePrimaryAction();
      }
    }
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [
    view,
    creatingProj,
    editingProjId,
    creatingGcal,
    editingGcalId,
    snapshot,
    handleHide,
    handlePrimaryAction,
    confirmQuit,
  ]);

  // The tiny widget grows while the settings screen is open.
  useEffect(() => {
    void invoke("set_settings_open", { open: view === "settings" }).catch(() => {});
  }, [view]);

  if (!snapshot) return null;

  const heroRel =
    heroAction && heroAction.dueAt !== null
      ? formatRelative(heroAction.dueAt, nowSecs, t)
      : null;
  const heroSubtitleParts = [
    heroAction?.subtitle ?? heroAction?.reason ?? "",
    nextState.suggestedTool
      ? t.useTool(nextState.suggestedTool.label)
      : "",
  ].filter(Boolean);

  const shows = (section: Section) => !snapshot.hiddenSections.includes(section);
  const latestRun = shows("agents") ? agents.events[0] : undefined;

  if (snapshot.collapsed) {
    const pillWidth = pillPreview?.width ?? snapshot.pillWidth;
    const pillScale = pillPreview?.scale ?? snapshot.pillScale;
    return (
      <>
        <CrystalDefs />
        <div
          className="pill-shell"
          data-theme={snapshot.theme}
          style={{
            width: pillWidth,
            height: 56,
            zoom: pillScale / 100,
            marginLeft: pillPreview?.keepRight ? "auto" : undefined,
          }}
        >
          <PillGrips width={snapshot.pillWidth} scale={snapshot.pillScale} onPreview={setPillPreview} />
          <div
            className="pill"
            data-window-drag="deep"
            onPointerDown={(e) => {
              if (e.button === 0 && !(e.target as Element).closest("button")) {
                e.currentTarget.classList.add("is-held");
              }
            }}
            // The window move swallows the release, so the next pointer move ends the effect.
            onPointerMove={(e) => {
              if (e.buttons === 0) e.currentTarget.classList.remove("is-held");
            }}
            onPointerUp={(e) => e.currentTarget.classList.remove("is-held")}
          >
            <CielLogo size={24} />
            <div className="pill-text">
              <div className="pill-lines">
                {latestRun ? (
                  <>
                    <span>{latestRun.project || agentName(latestRun.source)}</span>
                    <small>
                      {agentName(latestRun.source)}, {agentStatus(latestRun, t)}
                    </small>
                  </>
                ) : (
                  <>
                    <span>{heroAction ? heroAction.title : "Ciel"}</span>
                    {heroRel ? (
                      <strong className={heroRel.urgent ? "is-urgent" : ""}>{heroRel.short}</strong>
                    ) : heroAction ? (
                      <small>{t.inProgressLower}</small>
                    ) : (
                      <small>{t.noDeadline}</small>
                    )}
                  </>
                )}
              </div>
            </div>
            <button
              type="button"
              className="pill-btn"
              aria-label={t.expand}
              onClick={handleToggleCollapse}
            >
              <Maximize2 size={14} strokeWidth={1.85} />
            </button>
          </div>
        </div>
      </>
    );
  }

  const windowControls = (
    <WindowControls
      t={t}
      pinned={snapshot.pinned}
      onTogglePin={handleTogglePin}
      onCollapse={handleToggleCollapse}
      onClose={() => setConfirmQuit(true)}
    />
  );
  const quitDialog = confirmQuit && (
    <QuitDialog
      t={t}
      onHide={() => void handleHide()}
      onQuit={() => void invoke("quit_app")}
      onClose={() => setConfirmQuit(false)}
    />
  );

  if (view === "settings") {
    return (
      <>
        <CrystalDefs />
        <SettingsView
          snapshot={snapshot}
          agents={agents}
          deadlines={deadlines}
          gcal={gcal}
          outlook={outlook}
          onBack={() => setView("home")}
          onThemeChange={handleThemeChange}
          onLanguageChange={handleLanguageChange}
          onTogglePin={handleTogglePin}
          onToggleAutostart={handleToggleAutostart}
          onSaveHotkey={handleSaveHotkey}
          onSaveCanvasUrl={handleSaveCanvasUrl}
          onClearCanvasUrl={handleClearCanvasUrl}
          onRefreshDeadlines={handleRefreshDeadlines}
          windowControls={windowControls}
          quitDialog={quitDialog}
          hotkeyFeedback={hotkeyFeedback}
          canvasFeedback={canvasFeedback}
        />
      </>
    );
  }

  if (snapshot.widgetSize === "mini") {
    return (
      <>
        <CrystalDefs />
        <MiniWidget
          t={t}
          theme={snapshot.theme}
          quotas={QUOTA_ORDER.map((provider) => {
            const q = quotas.find((item) => item.provider === provider);
            const info = summarizeQuotaForTab(q, snapshot.quotaTab, language, nowSecs);
            const note = info.remaining === null ? info.emptyText : info.resetClock;
            return {
              name: QUOTA_LABELS[provider],
              remaining: info.remaining,
              note: info.stale ? [t.staleBadge, info.resetClock].filter(Boolean).join(", ") : note,
              low: info.low,
              stale: info.stale,
              tooltip: info.tooltip,
            };
          })}
          tab={snapshot.quotaTab}
          pinned={snapshot.pinned}
          refreshing={refreshingQuotas}
          onTab={(tab) => void handleQuotaTabChange(tab)}
          onRefresh={() => void handleRefreshQuotas()}
          onSettings={() => setView("settings")}
          onTogglePin={handleTogglePin}
          onClose={() => setConfirmQuit(true)}
          quitDialog={quitDialog}
        />
      </>
    );
  }

  return (
    <>
      <CrystalDefs />
      <main
        className={`widget ${shows("action") ? "" : "no-action"}`}
        data-theme={snapshot.theme}
        data-size={snapshot.widgetSize}
      >
        <header
          ref={heroRef}
          className="hero"
          data-window-drag
          onPointerMove={handleHeroPointerMove}
          onPointerLeave={handleHeroPointerLeave}
        >
          <HeroScene paused={scenePaused || !snapshot.sceneMotion} />
          <div className="bar" data-window-drag>
            <div className="bar-brand">
              <CielLogo size={20} />
              <b>Ciel</b>
            </div>
            <time>{clock}</time>
            <button
              type="button"
              className="icon-btn"
              aria-label={t.settings}
              title={t.settings}
              onClick={() => {
                setHotkeyFeedback(null);
                setCanvasFeedback(null);
                setView("settings");
              }}
            >
              <Settings size={15} strokeWidth={1.75} />
            </button>
            {windowControls}
          </div>

          {quitDialog}

          {shows("action") && (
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
                      <strong>{t.inProgress}</strong>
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
                    <strong>{t.allClear}</strong>
                  </div>
                  <h1>
                    {deadlines.hasFeedUrl ? t.nothingSoon : t.noUpcoming}
                  </h1>
                  <p className="sub">
                    {deadlines.hasFeedUrl
                      ? t.updated(formatShortTime(deadlines.fetchedAt))
                      : t.hotkeyIs(snapshot.hotkey)}
                  </p>
                </>
              )}
            </div>
          )}
        </header>

        {shows("action") && (
          <div className="acts">
            <button type="button" className="go" onClick={() => void handlePrimaryAction()}>
              {heroAction && (heroAction.url || heroAction.folder)
                ? t.openWork
                : t.settings}
              <kbd>Enter</kbd>
            </button>
            <button
              type="button"
              className="alt"
              aria-label={t.another}
              title={t.another}
              disabled={nextState.totalCandidates <= 1}
              onClick={handleNextCandidate}
            >
              <Shuffle size={15} strokeWidth={1.75} />
            </button>
          </div>
        )}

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
                  ? t.dataFrom(formatShortTime(deadlines.fetchedAt))
                  : ""}
              </span>
            </div>
          )}

          {gcal.error && (
            <div className="notice" role="alert">
              <AlertCircle size={14} strokeWidth={1.85} />
              <span>{gcal.error}</span>
            </div>
          )}

          {shows("agents") && (
            <AgentsSection
              events={agents.events}
              t={t}
              ago={(ts) => formatPastRelative(ts, nowSecs, t)}
              onDismiss={(keys) => void handleDismissAgents(keys)}
            />
          )}

          {shows("upcoming") && (
            <section>
              <div className="section-head">
                <h2 className="section-title">{t.next}</h2>
                <div style={{ display: "flex", alignItems: "center", gap: 6 }}>
                  {(deadlines.fetchedAt || gcal.fetchedAt || outlook.fetchedAt) && (
                    <span className="section-meta">
                      {formatShortTime(
                        Math.max(
                          deadlines.fetchedAt ?? 0,
                          gcal.fetchedAt ?? 0,
                          outlook.fetchedAt ?? 0
                        )
                      )}
                    </span>
                  )}
                  {providers.length > 0 && (
                    <button
                      type="button"
                      className="mini-icon-btn"
                      aria-label={t.gcalAddEvent}
                      title={t.gcalAddEvent}
                      onClick={() => {
                        setEditingGcalId(null);
                        setCreatingGcal((v) => !v);
                      }}
                    >
                      <Plus size={13} strokeWidth={2} />
                    </button>
                  )}
                </div>
              </div>

              {creatingGcal && (
                <GcalEventForm
                  t={t}
                  providers={providers}
                  onSave={handleCreateGcalEvent}
                  onCancel={() => setCreatingGcal(false)}
                />
              )}

              {upcomingRows.length > 0 ? (
                upcomingRows.slice(0, 14).map((row) => {
                  if (row.source === "gcal") {
                    const ev = row.event;
                    if (editingGcalId === row.key) {
                      return (
                        <GcalEventForm
                          key={row.key}
                          initial={ev}
                          t={t}
                          providers={providers}
                          onSave={(vals) => handleUpdateGcalEvent(row.provider, ev, vals)}
                          onDelete={() => handleDeleteGcalEvent(row.provider, ev.id)}
                          onCancel={() => setEditingGcalId(null)}
                        />
                      );
                    }
                    const badge = formatDateBadge(ev.dateKey, t);
                    const rel = formatRelative(ev.dueAt, nowSecs, t);
                    return (
                      <button
                        type="button"
                        className={`row proj-row-btn ${rel.urgent ? "is-urgent" : ""}`}
                        key={row.key}
                        onClick={() => {
                          setCreatingGcal(false);
                          setEditingGcalId(row.key);
                        }}
                      >
                        <span className="date">
                          <b>{badge.day}</b>
                          <small>{badge.weekday}</small>
                        </span>
                        <div className="t">
                          <p title={ev.title}>{ev.title}</p>
                          <small>
                            {row.provider === "google" ? "Google" : "Outlook"}
                            {ev.allDay
                              ? ` · ${t.gcalAllDay}`
                              : ev.startTime
                                ? ` · ${ev.startTime}`
                                : ""}
                          </small>
                        </div>
                        <span className="when">{rel.short}</span>
                      </button>
                    );
                  }

                  const item = row.item;
                  const badge = formatDateBadge(item.dateKey, t);
                  const rel = formatRelative(item.dueAt, nowSecs, t);
                  return (
                    <div
                      className={`row ${rel.urgent ? "is-urgent" : ""}`}
                      key={row.key}
                    >
                      <span className="date">
                        <b>{badge.day}</b>
                        <small>{badge.weekday}</small>
                      </span>
                      <div className="t">
                        <p title={item.title}>{item.title}</p>
                        <small>
                          {item.course ??
                            (item.uid.startsWith("outlook-link:")
                              ? "Outlook"
                              : item.uid.startsWith("apple-link:")
                                ? "Apple"
                                : item.kind === "assignment"
                                  ? t.assignment
                                  : t.event)}
                        </small>
                      </div>
                      <span className="when">{rel.short}</span>
                      <button
                        type="button"
                        className="tick-btn"
                        aria-label={t.markDone(item.title)}
                        onClick={() => void handleToggleCompleted(item.uid)}
                      >
                        <Diamond size={14} strokeWidth={1.75} />
                      </button>
                    </div>
                  );
                })
              ) : !creatingGcal ? (
                <div className="row is-muted">
                  <span className="date" aria-hidden="true">
                    <CalendarClock size={15} strokeWidth={1.75} />
                  </span>
                  <div className="t">
                    <p>
                      {hasCalendar
                        ? t.nothingElse
                        : t.noCanvas}
                    </p>
                    <small>
                      {hasCalendar
                        ? t.upToDate
                        : t.pasteFeed}
                    </small>
                  </div>
                </div>
              ) : null}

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
                    {t.done(doneItems.length)}
                  </button>
                  {showDone &&
                    doneItems.map((item) => {
                      const badge = formatDateBadge(item.dateKey, t);
                      return (
                        <div className="row is-done" key={item.uid}>
                          <span className="date">
                            <b>{badge.day}</b>
                            <small>{badge.weekday}</small>
                          </span>
                          <div className="t">
                            <p title={item.title}>{item.title}</p>
                            <small>{item.course ?? t.marked}</small>
                          </div>
                          <button
                            type="button"
                            className="tick-btn is-checked"
                            aria-label={t.unmark(item.title)}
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
          )}

          {shows("projects") && (
            <section>
              <div className="section-head">
                <h2 className="section-title">{t.inProgress}</h2>
                <button
                  type="button"
                  className="mini-icon-btn"
                  aria-label={t.addProject}
                  title={t.addProject}
                  onClick={() => {
                    setEditingProjId(null);
                    setExpandedProjId(null);
                    setCreatingProj((v) => !v);
                  }}
                >
                  <Plus size={13} strokeWidth={2} />
                </button>
              </div>
              {creatingProj && (
                <ProjectForm
                  t={t}
                  onSave={handleCreateProject}
                  onCancel={() => setCreatingProj(false)}
                />
              )}
              {projectError && (
                <div className="notice" role="alert" style={{ margin: "0 8px 6px" }}>
                  <AlertCircle size={14} strokeWidth={1.85} />
                  <span>{projectError}</span>
                </div>
              )}
              {projects.length > 0 ? (
                projects.map((proj) => {
                  const isOpen = expandedProjId === proj.id;
                  const isEditing = editingProjId === proj.id;
                  const Icon = proj.git?.isRepo ? GitBranch : Folder;
                  if (isEditing) {
                    return (
                      <ProjectForm
                        key={proj.id}
                        initial={proj}
                        t={t}
                        onSave={(vals) => handleUpdateProject(proj.id, vals)}
                        onCancel={() => setEditingProjId(null)}
                      />
                    );
                  }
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
                          <small title={projectSubtitle(proj, t)}>
                            {projectSubtitle(proj, t)}
                          </small>
                        </div>
                        <span className="when">
                          {formatPastRelative(proj.lastModifiedAt, nowSecs, t)}
                        </span>
                      </button>
                      {isOpen && (
                        <div className="proj-actions">
                          {proj.folder && (
                            <>
                              <button
                                type="button"
                                className="chip-btn"
                                aria-label={t.openFolder}
                                onClick={() =>
                                  void handleOpenProject(proj.id, "folder")
                                }
                              >
                                <FolderOpen size={12} strokeWidth={1.85} />
                                {t.folder}
                              </button>
                              <button
                                type="button"
                                className="chip-btn"
                                aria-label={t.openEditor}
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
                                aria-label={t.openTerminal}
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
                              aria-label={t.openLink}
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
                            className="chip-btn"
                            aria-label={t.editProject}
                            onClick={() => {
                              setCreatingProj(false);
                              setEditingProjId(proj.id);
                            }}
                          >
                            <Pencil size={11} strokeWidth={1.85} />
                            {t.editProject}
                          </button>
                          <button
                            type="button"
                            className="chip-btn is-danger"
                            aria-label={t.remove(proj.name)}
                            onClick={() => void handleRemoveProject(proj.id)}
                          >
                            <Trash2 size={12} strokeWidth={1.85} />
                          </button>
                        </div>
                      )}
                    </div>
                  );
                })
              ) : !creatingProj ? (
                <div className="row is-muted">
                  <span className="date" aria-hidden="true">
                    <Folder size={15} strokeWidth={1.75} />
                  </span>
                  <div className="t">
                    <p>{t.noProjects}</p>
                    <small>{t.dropFolder}</small>
                  </div>
                </div>
              ) : null}
            </section>
          )}
        </div>

        {shows("quota") && (
          <div className="quota">
            <div className="quota-head">
              <div className="quota-title-row">
                <h2 className="section-title">{t.quotaLeft}</h2>
                <div className="quota-tabs" role="tablist" aria-label={t.quotaLeft}>
                  <button
                    type="button"
                    role="tab"
                    aria-selected={snapshot.quotaTab === "hourly"}
                    className={`quota-tab ${snapshot.quotaTab === "hourly" ? "is-active" : ""}`}
                    onClick={() => void handleQuotaTabChange("hourly")}
                  >
                    {t.quotaHourly}
                  </button>
                  <button
                    type="button"
                    role="tab"
                    aria-selected={snapshot.quotaTab === "weekly"}
                    className={`quota-tab ${snapshot.quotaTab === "weekly" ? "is-active" : ""}`}
                    onClick={() => void handleQuotaTabChange("weekly")}
                  >
                    {t.quotaWeekly}
                  </button>
                </div>
              </div>
              <button
                type="button"
                className="mini-icon-btn"
                aria-label={t.refreshQuota}
                title={t.refreshQuota}
                disabled={refreshingQuotas}
                onClick={() => void handleRefreshQuotas()}
              >
                <RefreshCw size={12} strokeWidth={1.85} />
              </button>
            </div>
            {QUOTA_ORDER.map((provider) => {
              const q = quotas.find((item) => item.provider === provider);
              const info = summarizeQuotaForTab(q, snapshot.quotaTab, language, nowSecs);
              const filled =
                info.remaining === null
                  ? 0
                  : Math.round((info.remaining / 100) * 16);
              return (
                <div
                  className={`q-card ${info.low ? "low" : ""} ${info.stale ? "is-stale" : ""}`}
                  key={provider}
                  title={info.tooltip}
                >
                  <div className="q-top">
                    <span className="q-name">{QUOTA_LABELS[provider]}</span>
                    <span className="seg" aria-hidden="true">
                      {Array.from({ length: 16 }, (_, i) => (
                        <i key={i} className={i < filled ? "on" : ""} />
                      ))}
                    </span>
                    <span
                      className={`q-val ${info.remaining !== null ? "is-num" : ""}`}
                    >
                      {info.remaining !== null ? `${info.remaining}%` : t.none}
                    </span>
                  </div>
                  {info.remaining !== null ? (
                    <div className="q-sub">
                      {info.stale && <span className="q-stale">{t.staleBadge}</span>}
                      {info.resetClock && (
                        <span className="q-reset-clock">{t.resetAt(info.resetClock)}</span>
                      )}
                      {info.resetCountdown && (
                        <span className="q-reset-cd">{info.resetCountdown}</span>
                      )}
                    </div>
                  ) : (
                    (info.emptyText !== t.none || info.stale) && (
                      <div className="q-sub">
                        {info.stale && <span className="q-stale">{t.staleBadge}</span>}
                        {info.emptyText !== t.none && (
                          <span className="q-empty-msg">{info.emptyText}</span>
                        )}
                      </div>
                    )
                  )}
                </div>
              );
            })}
          </div>
        )}
      </main>
    </>
  );
}

export default App;
