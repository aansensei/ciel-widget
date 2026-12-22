import { mkdirSync, writeFileSync } from "node:fs";
import { homedir } from "node:os";
import { dirname, join } from "node:path";

const outFile =
  process.env.CIEL_CLAUDE_QUOTA_FILE ||
  join(homedir(), "AppData", "Roaming", "ciel-widget", "probes", "claude-quota.json");

function readStdin() {
  return new Promise((resolve, reject) => {
    const chunks = [];
    process.stdin.setEncoding("utf8");
    process.stdin.on("data", (chunk) => chunks.push(chunk));
    process.stdin.on("end", () => resolve(chunks.join("")));
    process.stdin.on("error", reject);
  });
}

function windowOf(rateLimits, key, label) {
  const win = rateLimits?.[key];
  if (!win || typeof win.used_percentage !== "number") return null;
  return {
    label,
    usedPercent: win.used_percentage,
    resetsAt: typeof win.resets_at === "number" ? win.resets_at : null,
  };
}

const raw = await readStdin();
let payload;
try {
  payload = JSON.parse(raw);
} catch {
  process.stdout.write("Ciel: JSON lỗi\n");
  process.exit(0);
}

const rate = payload.rate_limits ?? null;
const windows = [
  windowOf(rate, "five_hour", "5 giờ"),
  windowOf(rate, "seven_day", "7 ngày"),
].filter(Boolean);

const record = {
  provider: "claude",
  fetchedAt: Date.now(),
  topLevelKeys: Object.keys(payload).sort(),
  hasRateLimits: Boolean(rate),
  windows,
  rawRateLimits: rate,
};

mkdirSync(dirname(outFile), { recursive: true });
writeFileSync(outFile, JSON.stringify(record, null, 2));

if (windows.length === 0) {
  process.stdout.write("Ciel: chưa có quota\n");
} else {
  const text = windows
    .map((w) => `${w.label} ${Math.round(w.usedPercent)}%`)
    .join(" · ");
  process.stdout.write(`Ciel: ${text}\n`);
}
