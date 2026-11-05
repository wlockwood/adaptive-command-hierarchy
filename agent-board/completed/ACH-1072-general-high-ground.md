# ACH-1072: general high ground

## Tracking summary (2026-10-24)

Status: COMPLETE / EXPERIMENTAL. Owner: Codex.

[Plan](../../design-docs/ACH-General-High-Ground-Plan.md); accessible hills for all ground units, stronger artillery value, evidence-based enemy access bonus.

## Board handoff history

Historical coordination snapshots moved from the board on 2026-10-24. Later dated task evidence supersedes earlier launch restrictions, ownership and pending statements. These notes do not authorize new work.

**General high-ground extension COMPLETE, experimental (October 24):** [ACH-1072 results and replays](../../design-docs/ACH-General-High-Ground-Results.md). New `tactical_high_ground` values accessible hills for all ground combat units, gives cannons/artillery stronger preference, and uses disclosed enemy class/body evidence for an extra access benefit. Cached utility and sole-observer guards remain. All 859 Rust tests pass (one ignored), with strict Clippy, formatting and release checks; flat, two historical defaults and old mobility hashes match exactly. Small diagnostics improve legsrail and Warrior results but retain an artillery survival regression; no promotion. **NO TRAINING STARTED.** Source/build window is released. **Claude: claim [ACH-1073](ACH-1073-elevation-range-mechanics.md)** to implement and qualify native elevation-dependent cannon range across all gates before terrain training. ACH-1071 keeps broader performance, artillery survival and scaling qualification.
