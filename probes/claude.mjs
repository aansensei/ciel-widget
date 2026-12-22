import { spawnSync } from "node:child_process";
import { existsSync, readFileSync, writeFileSync } from "node:fs";
import { homedir } from "node:os";
import { join } from "node:path";
import { ensureOutDir, findClaude, OUT_DIR } from "./lib.mjs";

const quotaFile =
  process.env.CIEL_CLAUDE_QUOTA_FILE ||
  join(homedir(), "AppData", "Roaming", "ciel-widget", "probes", "claude-quota.json");

function readSettings() {
  const path = join(homedir(), ".claude", "settings.json");
  if (!existsSync(path)) return { path, exists: false, keys: [], hasStatusLine: false };
  const parsed = JSON.parse(readFileSync(path, "utf8"));
  return {
    path,
    exists: true,
    keys: Object.keys(parsed),
    hasStatusLine: parsed.statusLine != null,
    statusLine: parsed.statusLine ?? null,
  };
}

function runStatuslineWithSample() {
  const sample = {
    model: { display_name: "probe" },
    rate_limits: {
      five_hour: { used_percentage: 23.5, resets_at: 1738425600 },
      seven_day: { used_percentage: 41.2, resets_at: 1738857600 },
    },
  };
  const script = join(process.cwd(), "probes", "claude-statusline.mjs");
  const result = spawnSync(process.execPath, [script], {
    input: JSON.stringify(sample),
    encoding: "utf8",
    windowsHide: true,
    env: {
      ...process.env,
      CIEL_CLAUDE_QUOTA_FILE: join(OUT_DIR, "claude-statusline-sample.json"),
    },
  });
  return {
    status: result.status,
    stdout: (result.stdout || "").trim(),
    stderr: (result.stderr || "").trim(),
  };
}

function main() {
  ensureOutDir();
  const exe = findClaude();
  const version = spawnSync(exe, ["--version"], {
    encoding: "utf8",
    windowsHide: true,
    timeout: 20000,
  });
  const settings = readSettings();
  const sampleRun = runStatuslineWithSample();

  let live = null;
  if (existsSync(quotaFile)) {
    live = JSON.parse(readFileSync(quotaFile, "utf8"));
  }

  const report = {
    exe,
    version: (version.stdout || version.stderr || "").trim(),
    settings: {
      path: settings.path,
      exists: settings.exists,
      keys: settings.keys,
      hasStatusLine: settings.hasStatusLine,
    },
    sampleStatusline: sampleRun,
    liveQuotaFile: quotaFile,
    liveQuota: live,
    note:
      "Quota Claude chỉ có sau phản hồi đầu tiên của một phiên Claude Code trong terminal, qua status line. Script này không đọc file đăng nhập.",
  };

  if (!live) {
    report.status = settings.hasStatusLine ? "waiting_for_session" : "statusline_not_installed";
  } else if (!live.hasRateLimits || !live.windows?.length) {
    report.status = "no_rate_limits_yet";
  } else {
    report.status = "ok";
  }

  const outFile = join(OUT_DIR, "claude-probe.json");
  writeFileSync(outFile, JSON.stringify(report, null, 2));
  console.log(JSON.stringify(report, null, 2));
  console.error(`Đã ghi ${outFile} (không commit file này).`);

  if (report.status !== "ok") process.exitCode = 2;
}

main();
