import { spawnSync } from "node:child_process";
import { join } from "node:path";

const scripts = [
  ["ICS", "probes/ics.mjs"],
  ["Claude", "probes/claude.mjs"],
  ["Codex", "probes/codex.mjs"],
  ["Antigravity", "probes/antigravity.mjs"],
];

let failed = false;
for (const [name, script] of scripts) {
  console.log(`\n===== ${name} =====`);
  const result = spawnSync(process.execPath, [join(process.cwd(), script)], {
    stdio: "inherit",
    windowsHide: true,
    env: process.env,
  });
  if (result.status !== 0) failed = true;
}

process.exitCode = failed ? 1 : 0;
