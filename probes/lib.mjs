import { spawnSync } from "node:child_process";
import { existsSync, mkdirSync, readdirSync, statSync } from "node:fs";
import { homedir, tmpdir } from "node:os";
import { join } from "node:path";

export const OUT_DIR = join(process.cwd(), "probes", "out");

export function ensureOutDir() {
  mkdirSync(OUT_DIR, { recursive: true });
}

export function which(command) {
  const result = spawnSync("where.exe", [command], {
    encoding: "utf8",
    windowsHide: true,
  });
  if (result.status !== 0) return null;
  const line = result.stdout
    .split(/\r?\n/)
    .map((s) => s.trim())
    .find(Boolean);
  return line || null;
}

export function findCodex() {
  const onPath = which("codex") || which("codex.exe");
  if (onPath) return onPath;

  const root = join(homedir(), "AppData", "Local", "OpenAI", "Codex", "bin");
  if (!existsSync(root)) return null;

  const candidates = [];
  for (const entry of readdirSync(root, { withFileTypes: true })) {
    if (!entry.isDirectory()) continue;
    const exe = join(root, entry.name, "codex.exe");
    if (existsSync(exe)) {
      candidates.push({ exe, mtime: statSync(exe).mtimeMs });
    }
  }
  candidates.sort((a, b) => b.mtime - a.mtime);
  return candidates[0]?.exe ?? null;
}

export function findAgy() {
  const onPath = which("agy") || which("agy.exe");
  if (onPath) return onPath;
  const documented = join(homedir(), "AppData", "Local", "agy", "bin", "agy.exe");
  if (existsSync(documented)) return documented;
  return null;
}

export function findClaude() {
  return which("claude") || which("claude.exe") || join(homedir(), ".local", "bin", "claude.exe");
}

export function emptyTempDir(prefix) {
  const dir = join(tmpdir(), `${prefix}-${Date.now()}`);
  mkdirSync(dir, { recursive: true });
  return dir;
}

export function windowLabelFromMinutes(mins) {
  if (mins == null || Number.isNaN(Number(mins))) return "không rõ cửa sổ";
  const n = Number(mins);
  if (n % 1440 === 0) {
    const days = n / 1440;
    return days === 7 ? "7 ngày" : `${days} ngày`;
  }
  if (n % 60 === 0) return `${n / 60} giờ`;
  return `${n} phút`;
}

export function redactUrl(url) {
  try {
    const u = new URL(url);
    return `${u.origin}${u.pathname.replace(/user_[^/]+/i, "user_<redacted>")}`;
  } catch {
    return "<invalid-url>";
  }
}
