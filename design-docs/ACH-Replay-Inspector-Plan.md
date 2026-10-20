# ACH replay inspector implementation plan

> Execute in the current session using the existing shared-checkout workflow. Use superpowers:executing-plans with focused parallel helpers and one final fresh review. The user's go-ahead authorizes this milestone; proceed without additional approval gates.

**Goal:** Watch recorded ACH episodes offline and inspect the hierarchy's actual evidence and ownership over time.
**Spec:** [ACH-Replay-Inspector.md](ACH-Replay-Inspector.md).
**Architecture:** Reconstruct hash-verified native state from actual actions, retain bounded presentation frames, and embed frames plus existing decisions in a self-contained HTML viewer. Keep legal actor and referee views separate.
**Tech:** Rust/serde, vanilla HTML/CSS/JavaScript, Node built-in tests; no new runtime package dependencies.

## Constraints and review focus

- MiniBAR remains read-only; no behavior/controller changes or training work.
- Shared payload is exactly the schema in the spec; root owns the Rust DTOs and capture interface.
- Reject overwrite and hash/recording mismatches before writing inspector output.
- Unknown contacts, identifiers above 2^53, malicious recorded text, backward scrubbing and hidden selections get meaningful tests.
- History sampling must not skip native observations/hash verification; final frame must be retained.
- Existing imported map/catalog paths must resolve consistently from the saved effective configuration, with an actionable missing-source error.

## Task 1 / ACH-201: Hash-verified display reconstruction (Codex)

Files: create `crates/ach-minibar/src/replay.rs`, `crates/ach-minibar/tests/replay.rs`; export module in lib.rs.
Consumes EpisodeConfig, actual QueuedActions and consecutive world hashes. Produces public capture_replay and schema DTOs specified in the spec.

- [x] Write tests: initial/final frames, known headings, exact expected hash verification, changed order refusal, consecutive hashes required, hidden-world twins/unknown radar/remembered contact redaction, sampling bound.
- [x] Run failures, implement capture with original per-tick observation schedule, rerun focused tests.

## Task 2 / ACH-202: Offline viewer (focused helper)

Exclusive files: `crates/ach-runner/viewer/{index.html,style.css,model.js,app.js,model.test.js}`.
Consumes the shared payload. Template placeholders are `/*__ACH_STYLE__*/`, `/*__ACH_MODEL__*/`, `/*__ACH_APP__*/`, and `__ACH_DATA__` inside a JSON script element. Produces the complete responsive viewer and pure model tests.

- [x] Test time-indexed lookup, ownership/hierarchy derivation, side/referee visibility, unknown contacts, no future/backfilled state, backward scrub and selection clearing; watch fail then implement.
- [x] Build map/playback, unit selection, hierarchy, mission/formation details and filtered event navigation using shared schema. No external fonts/assets or fetch.
- [x] Run `node --test crates/ach-runner/viewer/model.test.js`; report remaining visual limitations.

## Task 3 / ACH-203: Artifact generation and inspect CLI (focused helper)

Exclusive files: `crates/ach-runner/src/{main,artifacts,inspector}.rs`, `crates/ach-runner/build.rs`, `crates/ach-runner/tests/cli.rs`.
Consumes capture_replay and viewer template. Produces normal-run replay.json/replay.html and `--inspect RUN [--out NEW_HTML]` with safe embedded content and output refusal. Existing five artifacts remain intact; inspect uses their configuration/actions/hashes/decisions, never controllers. Build and worktree identities must include embedded viewer html/css/js assets.

- [x] Write CLI tests for both export paths, nonmutating existing artifacts, overwrite refusal, corrupt/incomplete/schema-mismatched artifacts, mixed scenario/inspect options, relative external inputs, script terminator escaping and large IDs.
- [x] Observe failures; implement loading/bundling plus helpful CLI output and errors. Re-run focused tests; no broad fmt while another agent edits.

## Task 4 / ACH-204: Integration and browser qualification (Codex)

Files: README, `tools/validate-ach.ps1`, optional `tools/check-inspector.cjs` (development-only browser test); results doc and task board.

- [x] Verify new reinforcement/raid/radar exports and existing runs/ach-demo; preserve earlier artifacts byte-for-byte.
- [x] Use locally available browser automation to exercise controls and screenshots; correct rendering and behavior found by direct inspection.
- [x] Update runnable documentation and release checks to require inspector artifacts. Run Node tests, workspace tests, fmt, strict Clippy, release smoke and link checks after fixes.
- [x] One fresh read-only implementation review; reproduce/fix Important findings with focused regressions, then finish verification and record exact evidence/limits.
