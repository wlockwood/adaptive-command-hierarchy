# ACH-1117: bounded opening trace retention

Status: DONE. Reviewed by Codex on October 30, 2026.

Review disposition: Lossless original-byte archives and derived sparse replay export were delivered and applied to real dense capture. Current synthetic compactor suite rerun passes 13 tests; raw gzip identities and originals remain separate from presentation and native results. ACTIVE page is stale.

Evidence and validation scope: [October 30 review](../../design-docs/ACH-Task-Board-Review-2026-10-30.md). Delivery closure does not enable an experimental default or establish promotion. Earlier status, owner and source-window notes below are historical.

---

Status: ACTIVE. Owner GPT helper. Root owns actual archive application and Native/Cargo windows.

Own only new `tools/compact_opening_capture.py`, its tests and report. No existing artifact writes, deletion or native calls. The first complete C capture has 18,002 repeated decision records; full raw evidence must remain losslessly recoverable.

Create a NEW derived export with all world frames, opening samples, events and physical outcomes preserved. Thin quiet decision heartbeats while retaining commands, feedback, ownership, mission status/reason changes, closures/transfers and nonroutine events. Archive original replay JSON/HTML and result bytes as verified gzip streams with SHA256 and sizes before any root cleanup. Copy original scenario/manifest exactly and label derived provenance/native_calls=0. Never invent outcomes or rerun a controller.

Root separately implements sparse live retention and avoids duplicate full decisions in result.json. Compression and presentation changes are separate from native evidence or policy qualification. Tests must prove exact raw archive roundtrip, source immutability and meaningful-record retention.

## Root verification

The real dense capture was compacted to `runs/ach-1104/opening-selfplay-compact-03`: 1,539 of 18,002 complete decision records retained; raw replay JSON/HTML/result bytes are restored exactly by SHA-verified gzip archives, with originals unchanged. Two additional regressions fixed multiple report kinds and scalar mission `issued` timestamps being mistaken for command arrays; all 13 tool tests pass. Live capture retention now records about 1,633 decisions and avoids duplicating the trace in result.json. No native calls were used for compaction or presentation rebuilds.
