# ACH-803 Stability Review

Base: `2f6778203c5b163fb29a70b14be31357a2a17418`. Review scope was the requested uncommitted assault navigator, withdrawal approach/config/CLI, tests, and movement analyzer. This was a read-only source review; no product changes or tests were run.

## Findings

### P2 — Assault preferences survive an intent change when the unit has no proposal

`crates/ach-core/src/brains/assault.rs:163-168` invalidates preferences only for units present in `commands` when `intent != Assault`. A squad can switch to Support/Regroup while one of its units has no command proposal; that unit's previous Assault preference remains eligible until its old lease expires. When the same unit returns to Assault with the same owner, epoch, mission revision, target, and nearby goal, lines 265-279 can select the retained waypoint. This violates the requested no-carryover-across-intent rule.

Reproduction: with a valid RAID/Destroy order and a legal intervening threat, call `redirect_reported(..., Assault, [unit 1 proposal])`; next call it with `Support` and an empty command vector; then perturb the same threat/starting position enough to make the stateless route choose the opposite side and call `Assault` again with unit 1's same authority and nearby goal before `valid_until`. The last result can retain the first side. Existing `nonassault_cancellation_also_clears_that_units_old_side` covers the case where the unit has a cancellation proposal, not the empty-proposal transition.

### P2 — Per-unit action metrics merge reused entity slots across generations

`tools/analyze-movement.py:258-263` maps each slot to the last replay unit ID observed for that slot, while lines 271-274 attribute each move/cancel using only `entity.slot` and ignore `entity.generation`. MiniBAR IDs retain generation information (`crates/ach-minibar/src/observation.rs:38,53`), and action records carry both slot and generation. If a slot is reused, earlier actions are attributed to the later unit ID; per-unit move/cancel counts and alternations are therefore wrong for that run.

Reproduction: create replay frames containing IDs `4294967296` (generation 1, slot 0) and later `8589934592` (generation 2, slot 0) for the same side; add a move for `{slot: 0, generation: 1}` and a cancel for `{slot: 0, generation: 2}`. The analyzer currently attributes both actions to the latter ID and reports one per-unit alternation instead of one action for each unit. Decode or key action identities by both slot and generation, then add this fixture to the script's synthetic checks.

## Reviewed requirements

The reviewed code recomputes assault threat geometry each call, checks the final waypoint against the inset map and mission region, and retains the withdrawal post-Reach escape path in Direct mode. The CLI rejects the approach flag in comparison modes and applies it to the selected learner side; Legacy rejects Direct configuration. The movement analyzer counts issued destinations from decisions independently of replay sampling, reports side-global and per-unit action transitions separately, and explicitly avoids inferring shooting from heading.
