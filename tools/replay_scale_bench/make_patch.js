"use strict";
/* Emit the ACH-1288 cache changes in the current app.js (stdout).
 *   node tools/replay_scale_bench/make_patch.js
 * Reads the viewer file only; diffs two scratch copies with `git diff --no-index`.
 */
const fs = require("node:fs");
const os = require("node:os");
const path = require("node:path");
const { spawnSync } = require("node:child_process");
const { reference } = require("./patched_app.js");

const REL = "crates/ach-runner/viewer/app.js";
const patched = fs.readFileSync(path.resolve(__dirname, "..", "..", REL), "utf8");
const source = reference(patched);
const dir = fs.mkdtempSync(path.join(os.tmpdir(), "ach1288-"));
try {
  fs.mkdirSync(path.join(dir, "a"));
  fs.mkdirSync(path.join(dir, "b"));
  fs.writeFileSync(path.join(dir, "a", "app.js"), source);
  fs.writeFileSync(path.join(dir, "b", "app.js"), patched);
  const run = spawnSync("git", ["diff", "--no-index", "--no-color", "--src-prefix=a/", "--dst-prefix=b/", "a/app.js", "b/app.js"], { cwd: dir, encoding: "utf8", maxBuffer: 8 << 20 });
  if (run.status !== 1 && run.status !== 0) throw new Error(run.stderr || "git diff failed");
  const lines = run.stdout.split("\n").map(line => {
    if (line.startsWith("diff --git ")) return `diff --git a/${REL} b/${REL}`;
    if (line.startsWith("--- ")) return `--- a/${REL}`;
    if (line.startsWith("+++ ")) return `+++ b/${REL}`;
    return line;
  });
  process.stdout.write(lines.join("\n"));
} finally {
  fs.rmSync(dir, { recursive: true, force: true });
}
