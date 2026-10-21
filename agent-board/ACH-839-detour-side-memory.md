# ACH-839: short-lived formation detour side prototype

Status: **both prototypes rejected by root's native comparison**. Stage1 priority-side memory delays firing and adds losses; Stage2 near-tie memory restores progress/firing but increases the target AoE exposure measure. Neither is retained as a product improvement. Root is preserving the failed source/diffs and restoring committed v10 `a3ebc15`. This agent performed focused tests only; root owns the native binaries/comparisons and restoration. Frozen training campaigns were left untouched.

## Stage1 hypothesis and rejected design

ACH-837 records artillery approaching a parked Flash with avoidance bearings approximately +58.23, +56.80, -52.15, +49.60, -104.75, +42.42 degrees at ticks375–450. Its actual hull cannot instantly follow those alternating commands. The travel predictor assumes nominal maximum speed directly toward a goal over1.25seconds; it has no measured velocity, heading, acceleration, terrain or turn dynamics. This prototype addresses repeated command-side reselection, not that missing physical model.

An internal optional `TravelRequest.preferred_turn` sign tells the existing pure candidate search which side of the current terminal-goal bearing to try first. With no valid hint, its candidate order and scoring remain unchanged. With a hint, it evaluates the existing15/30/45/60/75degree candidates on that side and accepts the best one only if it improves the original baseline under the existing `Score::better_than` rule. If none is both legal and improving, it immediately tries the opposite side. A safe nominal path still receives no override; a fully blocked/nonimproving search returns no override. No authority or threat predicate is relaxed.

`CombatPositioner` owns a bounded per-unit `{terminal_goal, side, expires}` map. It remembers a side only after the caller has accepted the temporary waypoint through its existing extension and legality checks. Its lifetime is75native ticks (2.5seconds at the current30tick rate), and reissuing the same side **does not renew** that expiry. A different accepted side starts a fresh bounded lease. Goals within12world units count as unchanged, matching the existing station-preference tolerance.

Entries clear on mission revision/focus changes, terminal execution, lost Reposition authority, dead/missing/fixed/held movers, loss of a legal terminal station, changed goal, expiry, or arrival within24world units. Near-arrival overrides do not create new entries. The map contains no serialized observation or public schema changes and consumes no RNG. The formation-only gate `focus.is_none() && !terminal` remains intact: no engagement steering was enabled. Existing firing/annulus, station allocation, map/authority, protected-asset leash, forward-limit/pacing and exclusion checks retain their roles.

## Stage1 regression and verification

TDD red was observed in a legal synthetic formation encounter: one mover approaches a parked blocker while observations alternate by only two lateral world units at15tick intervals. The old full positioner emits detour signs **[-,+,-,+]**. With the prototype, the same four observations retain one detour side. This reproduces the repeated-replanning cause; it is not a native simulation of the exact artillery witness.

The same regression verifies that the lease still expires at75 after intervening same-side reissues, and that at tick75 a fresh opposite-side choice is permitted. Other new checks verify:

- A cached negative turn blocked by the map edge falls back to a legal positive improvement with forward progress.
- A nominally separated parallel path remains unchanged even with a turn hint.
- Goal and mission changes invalidate the old expiry; focus, terminal, death, arrival, held state and loss of Reposition authority clear the memory.

With `CARGO_INCREMENTAL=0`, `CARGO_PROFILE_TEST_DEBUG=0`, `CARGO_PROFILE_DEV_DEBUG=0`, the following focused checks pass:

| Check | Result |
|---|---:|
| `cargo test -p ach-core --lib travel_separation::tests` | 9/9 |
| `cargo test -p ach-core --lib combat_positioning::tests` | 17/17 |
| Asset defense integration | 12/12 |
| Coordinated engagement integration | 7/7 |
| Navigation intent integration | 2/2 |
| Synchronized approach integration | 14/14 |
| `cargo clippy -p ach-core --lib --no-deps -- -D warnings` | pass |
| Focused rustfmt / diff whitespace check | pass |

## Stage1 limits

The retained side may have a worse predicted score than the best opposite-side candidate; it must still improve the original baseline under the existing rule. That is the intended short-lived hysteresis, and its actual cost/benefit is unverified. A wall or threat can cause an immediate opposite-side fallback. When neither side improves, the caller keeps its ordinary station behavior; this is not a guaranteed safe transient path. The pure search does not know the caller's additional leash/forward guards, so a candidate can still be discarded afterward rather than triggering a second caller-aware search. No new permanent lock is introduced, but repeated expiration or changing legality can still produce later switches.

The predictor still assumes instantaneous travel direction. Retaining a sign does not model the large initial turn, prevent collisions with a stopped peer, enforce75unit transient clearance, or prove reduced AoE exposure. Terminal goals remain separately persistent; memory does not replace them with detour destinations. Changing focus and same-side role/range geometry can still create other crossings.

Root qualification should compare frozen v10 and this candidate on the same model, original goals, opponents and seeds. Measure actual requested-goal success, target damage, losses, firing, progress/stalls, turn/bearing switches and all close-pair exposure intervals—especially artillery/Flash around375–514. Preserve the known successful Raid and Defend/Withdraw controls. Reject the prototype if it only smooths command signs while increasing exposure, stalling, harming goal success or weakening firing; no improvement is claimed from the synthetic regression alone.

## Native rejection and Stage2 bounded refinement

Root's Stage1 ordinary pilot still wins the default development Raid seed31, but needs1783ticks and four blue losses versus frozen v10's1501ticks and three losses. In the common0–1441tick measurement window, radius37.5 multi-unit exposure falls from10.00 to7.50seconds and minimum pair separation rises from42.99 to48.08. However, recorded launch events collapse from171 to5 in that window. Reduced exposure accompanied by severe delayed engagement is not accepted as a movement repair. The failed priority source, executable, patch, pilot outcomes and audit are preserved under `runs/ach-839/rejected-priority-source`, `ach-runner.exe`, `rejected-priority-hint.patch`, `pilot-matrix.json` and `raid31-matched-audit.json`.

Stage2 changes **only candidate selection in `travel_separation.rs`**. It always evaluates both sides in the original deterministic candidate order, computes the global best using the existing score, and separately tracks the preferred side's best baseline-improving legal candidate. Memory can win only when its minimum normalized clearance differs by at most the existing.001 tolerance and its future-deficit exposure is within.02 of the global best. TTL, observation contract, goals, native data, legality and formation-only gating remain unchanged. Root separately narrows the positioner test's noise fixture; this agent did not edit positioner implementation for Stage2.

The original±1world-unit fixture is outside this narrower contract: at z501, global normalized clearance is.7569398 versus preferred.7523565, a gap of.0045833. Global/preferred exposures are.2070338/.222158. The preferred exposure remains within.02, but the primary-clearance gap correctly forces a side change. At±.1world-unit noise the corresponding values are.754859/.7544005 (gap.0004585) and.21385397/.21536745 (gap.00151348), so retention is permitted. The updated fixture documents a narrower near-tie behavior rather than claiming arbitrary sign stability.

TDD red was observed for a legal preferred detour that improves baseline but is materially worse than the opposite route. Stage2 now selects exactly the no-hint global route. Additional travel-only tests verify the measured near-tie/material-clearance distinction and reject a material exposure gap even when initial overlap ties primary clearance at zero. The latter preferred candidate still improves baseline, so the test directly exercises the independent.02 budget.

Final Stage2 focused verification passes travel **12/12**, positioner **17/17**, asset defense **12/12**, coordinated engagement **7/7**, navigation intent **2/2**, synchronized approach **14/14**: **64 focused tests**, plus strict library Clippy, focused rustfmt and diff whitespace checks. These establish the bounded selection and guard contract, not native movement improvement.

Root's Stage2 native pilot restores Raid progress:1453ticks, three losses and188 launch events, versus v10's1501ticks, three losses and171 launch events. It nevertheless increases matched-window radius37.5 exposure from10.00 to**11.47seconds**, and minimum pair separation declines from42.99 to**42.27**. It is therefore **rejected for its intended purpose**, despite successful goals and smoother near-tie commands. Root is archiving Stage2 and reverting all ACH-839 product changes to v10.

The next explanation must account for actual legal own-unit kinematics rather than treating smoother nominal candidate signs as a proxy for safe movement. This experiment supplies negative evidence against the tested sign-memory approaches; it does not prove no bounded, motion-aware repair can work. No further threshold/TTL sweep or source refinement is included in ACH-839.
