import { writeFileSync } from "node:fs";
import { join } from "node:path";
import ical from "node-ical";
import { ensureOutDir, OUT_DIR, redactUrl } from "./lib.mjs";

function usage() {
  console.log(`Cách chạy:
  $env:CIEL_CANVAS_ICS_URL = "<link Calendar Feed>"
  npm run probe:ics

Hoặc:
  node probes/ics.mjs --file path\\to\\feed.ics

Link feed là bí mật. Không ghi vào git.`);
}

function uidShape(uid) {
  if (!uid) return "(không có UID)";
  return String(uid)
    .replace(/[0-9]+/g, "{n}")
    .replace(/[a-f0-9]{8,}/gi, "{hex}");
}

function summarizeEvent(ev) {
  const start = ev.start;
  return {
    uid: ev.uid ?? null,
    uidShape: uidShape(ev.uid),
    summary: typeof ev.summary === "string" ? ev.summary : ev.summary?.val ?? null,
    type: ev.type ?? null,
    start: start ? start.toISOString() : null,
    end: ev.end ? ev.end.toISOString() : null,
    dateOnly: Boolean(start?.dateOnly),
    tz: start?.tz ?? null,
    hasRrule: Boolean(ev.rrule),
    location: ev.location ?? null,
    url: ev.url ?? null,
    categories: ev.categories ?? null,
    descriptionPreview:
      typeof ev.description === "string"
        ? ev.description.slice(0, 180)
        : ev.description?.val
          ? String(ev.description.val).slice(0, 180)
          : null,
    keys: Object.keys(ev).sort(),
  };
}

async function loadCalendar() {
  const fileFlag = process.argv.indexOf("--file");
  if (fileFlag !== -1) {
    const file = process.argv[fileFlag + 1];
    if (!file) throw new Error("Thiếu đường dẫn sau --file");
    return { source: `file:${file}`, data: await ical.async.parseFile(file) };
  }

  const url = process.env.CIEL_CANVAS_ICS_URL || process.argv[2];
  if (!url) {
    usage();
    const err = new Error("NO_FEED_URL");
    err.code = "NO_FEED_URL";
    throw err;
  }
  if (!/^https:\/\//i.test(url)) {
    throw new Error("Chỉ nhận link https");
  }

  const ac = new AbortController();
  const timer = setTimeout(() => ac.abort(), 30000);
  try {
    const data = await ical.async.fromURL(url, { signal: ac.signal });
    return { source: redactUrl(url), data };
  } finally {
    clearTimeout(timer);
  }
}

function classifyFromFeed(events) {
  const shapes = new Map();
  for (const ev of events) {
    const shape = uidShape(ev.uid);
    if (!shapes.has(shape)) shapes.set(shape, []);
    shapes.get(shape).push(ev);
  }
  return [...shapes.entries()].map(([shape, list]) => ({
    uidShape: shape,
    count: list.length,
    sampleSummaries: list.slice(0, 3).map((ev) =>
      typeof ev.summary === "string" ? ev.summary : ev.summary?.val ?? null,
    ),
    dateOnlyCount: list.filter((ev) => ev.start?.dateOnly).length,
    rruleCount: list.filter((ev) => ev.rrule).length,
    sampleKeys: [...new Set(list.flatMap((ev) => Object.keys(ev)))].sort(),
    sampleUrls: list
      .map((ev) => ev.url)
      .filter(Boolean)
      .slice(0, 3),
  }));
}

async function main() {
  ensureOutDir();
  let loaded;
  try {
    loaded = await loadCalendar();
  } catch (error) {
    if (error.code === "NO_FEED_URL") {
      console.error("ICS: chưa có link Calendar Feed. Không lấy được dữ liệu thật.");
      process.exitCode = 2;
      return;
    }
    console.error("ICS: lỗi khi tải hoặc parse:", error.message);
    process.exitCode = 1;
    return;
  }

  const calendarMeta = loaded.data.vcalendar
    ? {
        prodid: loaded.data.vcalendar.prodid ?? null,
        version: loaded.data.vcalendar.version ?? null,
        calname: loaded.data.vcalendar["WR-CALNAME"] ?? loaded.data.vcalendar.calname ?? null,
      }
    : null;

  const events = Object.values(loaded.data).filter((item) => item && item.type === "VEVENT");
  const now = new Date();
  const horizon = new Date(now.getTime() + 21 * 24 * 60 * 60 * 1000);

  const expanded = [];
  for (const ev of events) {
    if (ev.rrule) {
      const instances = ical.expandRecurringEvent(ev, { from: now, to: horizon });
      for (const inst of instances) {
        expanded.push({
          uid: ev.uid,
          summary: inst.summary,
          start: inst.start?.toISOString?.() ?? null,
          isFullDay: Boolean(inst.isFullDay),
          isOverride: Boolean(inst.isOverride),
        });
      }
    }
  }

  const report = {
    source: loaded.source,
    fetchedAt: new Date().toISOString(),
    calendarMeta,
    eventCount: events.length,
    groupsByUidShape: classifyFromFeed(events),
    recurringExpandedNext21Days: expanded.slice(0, 20),
    sampleEvents: events.slice(0, 12).map(summarizeEvent),
  };

  const outFile = join(OUT_DIR, "ics-probe.json");
  writeFileSync(outFile, JSON.stringify(report, null, 2));
  console.log(JSON.stringify(report, null, 2));
  console.error(`Đã ghi ${outFile} (không commit file này).`);
}

main();
