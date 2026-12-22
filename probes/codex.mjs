import { spawn } from "node:child_process";
import { writeFileSync } from "node:fs";
import { join } from "node:path";
import { createInterface } from "node:readline";
import { ensureOutDir, findCodex, OUT_DIR, windowLabelFromMinutes } from "./lib.mjs";

const TIMEOUT_MS = 25000;

function send(proc, message) {
  proc.stdin.write(`${JSON.stringify(message)}\n`);
}

function collectWindows(bucket, prefix) {
  const windows = [];
  if (!bucket || typeof bucket !== "object") return windows;
  for (const key of ["primary", "secondary"]) {
    const win = bucket[key];
    if (!win || typeof win !== "object") continue;
    if (typeof win.usedPercent !== "number") continue;
    windows.push({
      source: `${prefix}.${key}`,
      label: windowLabelFromMinutes(win.windowDurationMins),
      usedPercent: win.usedPercent,
      windowDurationMins: win.windowDurationMins ?? null,
      resetsAt: typeof win.resetsAt === "number" ? win.resetsAt : null,
    });
  }
  return windows;
}

async function main() {
  ensureOutDir();
  const exe = findCodex();
  if (!exe) {
    console.error("Codex: không tìm thấy codex.exe trên PATH hoặc AppData Local OpenAI Codex bin.");
    process.exitCode = 2;
    return;
  }

  console.error(`Codex exe: ${exe}`);
  const proc = spawn(exe, ["app-server"], {
    stdio: ["pipe", "pipe", "pipe"],
    windowsHide: true,
  });

  const messages = [];
  let stderr = "";
  proc.stderr.setEncoding("utf8");
  proc.stderr.on("data", (chunk) => {
    stderr += chunk;
  });

  const rl = createInterface({ input: proc.stdout });
  let settled = false;
  let rateResult = null;
  let rateError = null;
  const updates = [];

  const done = (code) => {
    if (settled) return;
    settled = true;
    clearTimeout(timer);
    try {
      proc.stdin.end();
    } catch {
      // ignore
    }
    proc.kill();
    finish(code);
  };

  const timer = setTimeout(() => {
    rateError = rateError || { message: "Hết thời gian chờ app-server" };
    done(1);
  }, TIMEOUT_MS);

  function finish(code) {
    const parsed = {
      exe,
      fetchedAt: Date.now(),
      rateLimitsRead: rateResult,
      updates,
      error: rateError,
      windows: [],
    };

    if (rateResult?.rateLimits) {
      parsed.windows.push(...collectWindows(rateResult.rateLimits, "rateLimits"));
    }
    if (rateResult?.rateLimitsByLimitId && typeof rateResult.rateLimitsByLimitId === "object") {
      for (const [id, bucket] of Object.entries(rateResult.rateLimitsByLimitId)) {
        parsed.windows.push(...collectWindows(bucket, `rateLimitsByLimitId.${id}`));
      }
    }

    const outFile = join(OUT_DIR, "codex-probe.json");
    writeFileSync(
      outFile,
      JSON.stringify({ parsed, messages, stderr: stderr.slice(0, 4000) }, null, 2),
    );
    console.log(JSON.stringify({ parsed, messages }, null, 2));
    console.error(`Đã ghi ${outFile} (không commit file này).`);
    process.exitCode = code;
  }

  proc.on("error", (error) => {
    rateError = { message: error.message };
    done(1);
  });

  proc.on("exit", (code) => {
    if (!settled) {
      rateError = rateError || { message: `app-server thoát với mã ${code}` };
      done(code === 0 && rateResult ? 0 : 1);
    }
  });

  rl.on("line", (line) => {
    const trimmed = line.trim();
    if (!trimmed) return;
    let msg;
    try {
      msg = JSON.parse(trimmed);
    } catch {
      messages.push({ parseError: true, line: trimmed.slice(0, 500) });
      return;
    }
    messages.push(msg);

    if (msg.id === 0 && msg.result) {
      send(proc, { method: "initialized", params: {} });
      send(proc, { method: "account/rateLimits/read", id: 1 });
      return;
    }
    if (msg.id === 0 && msg.error) {
      rateError = msg.error;
      done(1);
      return;
    }
    if (msg.method === "account/rateLimits/updated") {
      updates.push(msg.params ?? msg);
      return;
    }
    if (msg.id === 1) {
      if (msg.error) {
        rateError = msg.error;
        done(1);
        return;
      }
      rateResult = msg.result ?? null;
      setTimeout(() => done(0), 1500);
    }
  });

  send(proc, {
    method: "initialize",
    id: 0,
    params: {
      clientInfo: {
        name: "ciel_probe",
        title: "Ciel Probe",
        version: "0.1.0",
      },
    },
  });
}

main();
