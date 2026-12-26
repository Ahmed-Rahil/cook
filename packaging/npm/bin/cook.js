#!/usr/bin/env node
const { spawnSync } = require("node:child_process");
const path = require("node:path");
const fs = require("node:fs");

const binName = process.platform === "win32" ? "cook.exe" : "cook";
const localBin = path.join(__dirname, binName);
const homeBin = process.platform === "win32"
  ? path.join(process.env.USERPROFILE || "", ".cook", "bin", binName)
  : path.join(process.env.HOME || "", ".local", "bin", binName);

const target = fs.existsSync(localBin) ? localBin : (fs.existsSync(homeBin) ? homeBin : "cook");
const result = spawnSync(target, process.argv.slice(2), { stdio: "inherit" });
if (result.error) {
  console.error("[cooked] cook binary not found. Install via: curl -fsSL https://ahmed-rahil.github.io/cook/install.sh | sh");
  process.exit(1);
}
process.exit(result.status ?? 0);
