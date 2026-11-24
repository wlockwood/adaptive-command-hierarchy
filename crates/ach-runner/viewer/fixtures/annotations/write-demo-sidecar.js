/* Regenerates sidecar-v1-demo.json (and the actor-view candidate projection) from demo-data.js.
 * Usage: node crates/ach-runner/viewer/fixtures/annotations/write-demo-sidecar.js
 * Pure local file write of synthetic data; reads no replay, run or network. */
"use strict";
const fs = require("node:fs");
const path = require("node:path");
const A = require("../../annotations.js");
const D = require("./demo-data.js");

const sidecar = D.buildDemoSidecar();
fs.writeFileSync(path.join(__dirname, "sidecar-v1-demo.json"), A.serializeSidecar(sidecar, { exported_at: D.exportedAt }));
fs.writeFileSync(path.join(__dirname, "actor-view-candidates-demo.json"), `${JSON.stringify(A.actorViewCandidates(sidecar), null, 2)}\n`);
console.log(`wrote ${sidecar.annotations.length} annotations`);
