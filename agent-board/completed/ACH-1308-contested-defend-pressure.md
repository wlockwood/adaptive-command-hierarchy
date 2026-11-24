# ACH-1308: Contested Defend pressure generator and attacker navigation parity

Status: DONE. Owner: Codex root / integration. Priority: P1.

## Root review, November 18

Accepted after actual fixed-policy MiniBAR development: release v3 completed all 12 valid cases, six wins (50%), six destroyed assets, and damage/losses in multiple contexts. This meets the preregistered 5--9 win band for this panel. Final cases were not run, and no model was updated. V1 closed seven pre-World setup refusals and retired five; v2 closed ten valid and two timeouts. V3 is a separate 12-call registration with bound executable and input digests; all prior results are retained.

## Root action follow-up, November 18

Next action: freeze the new 12-case development partition with an initial actor and run a separately bounded fixed-policy qualification when registered. Require 5--9 Defend wins and actual opposing movement/fire; do not read the final partition for tuning. Generated 36 separate train/development/final cases with zero shared seeds or scenario hashes; 22 ridge, 12 flat, two choke. All 17 generator tests pass; any choke-specific claim needs more development coverage.

## Root review, November 18

Generator passed 17 structural tests and is useful for development preparation. Its 40--75% band has not been measured and choke cases are sparse; do not put it in campaign prep before a frozen development-panel check.

Claim (new files only): `tools/prepare_contested_defend_panels.py`,
`tools/test_prepare_contested_defend_panels.py`, `agent-board/ACH-1308-report.md`.
Follow [parallel boundaries](../ready-work-2026-11-12.md).

Next action: build `tools/prepare_contested_defend_panels.py` and
`tools/test_prepare_contested_defend_panels.py` so Defend episodes have active
enemy navigation and non-saturated win rates.

Initial delivery had no review dependency. The current qualification dependency is stated above.

Delivered 2026-11-16 (see [report](ACH-1308-report.md)): `tools/prepare_contested_defend_panels.py` and
`tools/test_prepare_contested_defend_panels.py`. Coordinator reran
`python -B tools/test_prepare_contested_defend_panels.py`: 17 tests OK. Not run: Cargo, Native, a real
`BotRuntime` (bot legality is a Python mirror checked against Rust vocabularies), whole tools suite.
Limits: the 40-75% initial Defend win band is NOT measured (needs a separately approved finite native
smoke on a development panel); choke maps are rare (5 of 192 in a smoke) because upstream `encounter`
demotes them near the midpoint; Defend-only. Not wired into `overnight_fixed_training.py`.
The original scope left native validation to root; the proposed development partition is described above.

## Context and findings

Across every lane of `runs/resilient-20261113T230211899618Z`, held-out Defend
evaluation was completely saturated at `16/16` wins for both initial and trained
policies (see [ACH-1304](ACH-1304-report.md) and
[analyze_resilient_training.py](../../tools/analyze_resilient_training.py)). Under
`actor_advantage_baseline = "initial_reference"`, a `100%` baseline win rate on
Defend means:

- Defend episodes have zero upward primary credit (`+0` ceiling, `-1000` downside),
  driving `56%–64%` of all nonzero advantage negative.
- In [prepare-procedural-battles.py](../../tools/prepare-procedural-battles.py),
  opponent `bots[1]` uses `platoon_policy: "legacy"`, which cannot enable
  `terrain_navigation: "shortest"` under [runtime.rs](../../crates/ach-core/src/runtime.rs),
  leaving enemy raiders passive or stalled on `ridge` and `choke` terrain during
  Defend episodes.

## Scope and required behavior

- Build an opt-in standalone generator helper (`prepare_contested_defend_panels.py`)
  composing [prepare-procedural-battles.py](../../tools/prepare-procedural-battles.py)
  and [movement_terrain.py](../../tools/movement_terrain.py) without modifying
  default `prepare-procedural-battles.py` behavior or existing tests.
- Configure the raiding opponent side in Defend episodes (`side != owner`) with:
  - `platoon_policy: "coordinated"`,
  - `terrain_navigation: "shortest"` on `ridge` and `choke` maps,
  - `raid_plan_mask: "assault_only"`,
  - friendly attacker `rally` at attacker spawn center, and
  - configurable enemy force-value advantage ratios (`pressure_ratios`) and
    shorter defense engagement distances so initial Defend baselines land in a
    non-saturated `40%–75%` win band.
- Preserve deterministic per-partition seeding, `validate_layout`, legal radar
  coverage, and zero overlap between train/development and final panels.

## Verification

- Unit tests cover deterministic reproducibility, partition isolation,
  legal `BotRuntime` configuration parity for both sides, pressure-ratio bounds,
  and passability/layout checks.
- Do not launch long training campaigns from this task; record any optional
  smoke measurement separately in `agent-board/ACH-1308-report.md`.
