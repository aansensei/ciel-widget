import { spawnSync } from "node:child_process";
import { rmSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { emptyTempDir, ensureOutDir, findAgy, OUT_DIR } from "./lib.mjs";

function main() {
  ensureOutDir();
  const exe = findAgy();
  if (!exe) {
    const report = {
      status: "not_installed",
      message:
        "Không thấy agy.exe trên PATH và không thấy %LOCALAPPDATA%\\agy\\bin\\agy.exe. Antigravity desktop có thể đã cài, nhưng CLI thì chưa.",
    };
    console.log(JSON.stringify(report, null, 2));
    process.exitCode = 2;
    return;
  }

  const cwd = emptyTempDir("ciel-agy-probe");
  const version = spawnSync(exe, ["--version"], {
    cwd,
    encoding: "utf8",
    windowsHide: true,
    timeout: 20000,
  });
  const usage = spawnSync(exe, ["usage", "--json"], {
    cwd,
    encoding: "utf8",
    windowsHide: true,
    timeout: 45000,
  });

  let parsed = null;
  let parseError = null;
  const stdout = usage.stdout ?? "";
  try {
    parsed = stdout.trim() ? JSON.parse(stdout) : null;
  } catch (error) {
    parseError = error.message;
  }

  const report = {
    exe,
    cwd,
    versionStdout: (version.stdout || "").trim(),
    versionStderr: (version.stderr || "").trim(),
    versionStatus: version.status,
    usageStatus: usage.status,
    usageStderr: (usage.stderr || "").trim(),
    parseError,
    raw: parsed ?? stdout,
  };

  const outFile = join(OUT_DIR, "antigravity-probe.json");
  writeFileSync(outFile, JSON.stringify(report, null, 2));
  console.log(JSON.stringify(report, null, 2));
  console.error(`Đã ghi ${outFile} (không commit file này).`);

  try {
    rmSync(cwd, { recursive: true, force: true });
  } catch {
    // temp dir cleanup is best effort
  }

  if (usage.status !== 0 || parseError || !parsed) process.exitCode = 1;
}

main();
