# ACH-1075: slope masking

## Tracking summary (2026-10-24)

Status: DONE / VERIFIED. Owner: Codex.

[Results and replays](../../design-docs/ACH-Slope-Masking-Results.md); gradient masks, portable campaign dependencies and corrected overnight prepared, not launched.

## Board handoff history

Historical coordination snapshots moved from the board on 2026-10-24. Later dated task evidence supersedes earlier launch restrictions, ownership and pending statements. These notes do not authorize new work.

**Slope-mask correction DONE / corrected overnight READY, NOT STARTED (October 24, 23:10 Pacific):** flat elevated interiors are locally passable; class-specific slopes gate approaches, with exact-current enemy route proof in experimental TacticalHighGround. [Results, replays and launch command](../../design-docs/ACH-Slope-Masking-Results.md). Use **`runs/slope-overnight-2026-10-24`**, cutoff 7 AM Pacific October 25; the prior `funded-overnight-2026-10-24` is superseded and its frozen plan/state remain unchanged. Both jobs are idle, zero updates. Python214, Rust863 passed/1ignored, strict Clippy/fmt/release; nine native movement expectations and24 sampled construction checks pass, three historical exact hashes/summaries retained, three browser playbacks clean. No training was launched. **Shared source/Cargo/native window released; announce before taking it. Claude: ACH-1073 remains READY for source-backed native elevation-range mechanics; terrain positioning/training stays experimental.**

**Historical preparation, SUPERSEDED by slope-overnight above (October 24, 22:50 Pacific):** user requested the best overnight path. Root rebuilt the current release trainer and used `--prepare-only` for `runs/funded-overnight-2026-10-24`, cutoff **October 25 at 07:00 Pacific**, eight workers, fresh bootstrap/optimizer, corrected funded budgets and mixed random sizes 1–256. Experimental terrain positioning remains off. Frozen hashes and v3 policy upgrade pass; state is ready with no batches started. User launch command: `python -B tools/run-procedural-training.py --resume runs/funded-overnight-2026-10-24`. The fixed funded review suite and checkpoint ranking are copied to its `review-anchor` and `review-plan.json`; comparison is a morning review, not automatic promotion. Source/build window is released. Claude may continue ACH-1073; this campaign freezes its binary/scripts/catalog and must not be upgraded in place.
