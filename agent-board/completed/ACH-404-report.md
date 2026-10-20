# ACH-404 report: legal tactical heuristic candidate

Claude, 2026-10-19 (system clock, PDT, 21:5x). Status: implemented and verified at the core level; uncommitted. This is a candidate baseline for S1. It makes no claim to beat the old heuristic, and evaluation may reject it. MiniBAR was not touched. Only the three owned files and this report were written.

## Files

| File | Change |
| --- | --- |
| [runtime.rs](../../crates/ach-core/src/runtime.rs) | New `SelectorPolicy::Tactical` variant (serialized `tactical`); `fixed_mode()` returns `None` for it; doc comment updated |
| [squad.rs](../../crates/ach-core/src/brains/squad.rs) | New private `SquadController::tactical_mode`; `requested_mode` now matches on the selector explicitly (`Heuristic => scripted`, `Tactical => tactical_mode`, the five fixed controls unchanged in meaning) |
| [tactical.rs](../../crates/ach-core/tests/tactical.rs) | New: 30 tests |

## Public API changes

- `SelectorPolicy::Tactical` (the only public change). `Heuristic` is still the default and is still omitted from `BotConfig` serialization. `Tactical` serializes as `"selector":"tactical"`. `is_heuristic()` is false for it and `fixed_mode()` is `None`.
- No other signatures changed. `SquadController.selector` accepts the new value. `tactical_mode` is private. `scripted_mode` is untouched and is not reached by `Tactical`.

## Policy rationale

The old heuristic reads only the first contact, chases it for HOLD, never stands off in a RAID and never looks at the protected asset. The tactical candidate is a short table over four legal facts: live members' own ranges, mission kind/region/asset, the current contacts, and identified profiles. It tries to make the mission-conditioned distinctions in the task. It does not weigh costs or tune numbers, and uses one margin that already exists in the heuristic (1.15).

## The exact rule

Applied after the unchanged lifecycle check in `requested_mode`: WITHDRAW or `tick >= expires` => Hold for every policy. The terminal `fallback()` is unchanged. Selection cadence (15 ticks), the 30-tick dwell, slots and the executor are unchanged.

**Inputs**
- Live members: `a.units` found in the snapshot with `active` and `health > 0`. Their own `range` values are used one by one. `shortest` is the minimum and `longest` the maximum. Dead, inactive or absent members are ignored. If there is no live member the answer is Hold. This is deliberate: the old rule's `all()` over zero members is vacuously true and would say Kite.
- Contacts: **current contacts only** (line of sight, radar, sonar). Remembered and ghost contacts are never read. They do not trigger an engagement, supply a threat or count as unknown.
- Threat picture over **all** current contacts, not the first: if any current contact has no catalog profile (a radar blip with no identity, or an identity the catalog does not hold), the picture is **Unknown** and its range is never guessed. Otherwise `T` is the largest identified range.

**Range class** (margin 1.15, strict inequalities, judged member by member, never averaged):
- Advantage: `shortest > 1.15 * T`.
- Disadvantage: `T > 1.15 * longest`.
- Even: everything else, including any mixed squad that does not clear the margin on every member, and anything within the 15% band.
- Unknown never yields Advantage or Disadvantage.

**Mission table**

| Mission | No current contact | With current contacts |
| --- | --- | --- |
| RAID | Charge (approach the objective) | Kite on Advantage; otherwise Charge (Unknown, Even, mixed, Disadvantage) |
| HOLD | Hold | Trigger: some current contact is inside `a.region`. Not triggered => Hold (no pursuit of contacts outside). Triggered: Advantage => Kite, Disadvantage => Charge, Even/Unknown => Hold |
| DEFEND | Hold | Trigger: some current contact is within `longest` (the squad's longest live member range) of the protected asset, taken as the live own unit `a.target`. Not triggered => Hold. Triggered: same engagement table as HOLD. If the asset is not a live visible own unit, the HOLD region trigger is used |
| DELAY | Hold | Kite whenever any current contact exists, whatever the range picture (the authorized delaying behavior) |
| WITHDRAW | Hold | Hold (normally pre-empted by lifecycle) |

Output is always one of Charge, Hold, Kite. Orbit and Encircle are never chosen. The executor keeps every engaged destination inside the guarded region, which the tests assert for HOLD and DEFEND.

**Missing information**
- Unknown identity or range: never guessed, never an advantage. HOLD/DEFEND hold the position. RAID still approaches (Charge). DELAY still kites.
- Remembered/ghost contacts: invisible to the rule (see above). A remembered strong foe does not veto a live weak-foe decision, and a remembered unidentified one does not count as an unknown threat.
- Missing asset (DEFEND): falls back to the region trigger.
- No catalog names are read, and there are no fixture, seed or definition-name special cases.

**Multiple contacts**: the threat is the maximum identified range over every current contact, wherever it stands (even outside the region), and any unidentified current contact blocks Kite. Contact order does not matter.

## Tests (30, `crates/ach-core/tests/tactical.rs`)

| Area | Tests |
| --- | --- |
| Serialization/API | named policy pins no mode; `BotConfig` round trip with default still omitted and legacy config byte-identical; 8 near-miss names rejected |
| No contact / unknown / remembered | RAID approaches and others hold with no, remembered or ghost contacts; RAID without contact moves toward the objective with no target; remembered/ghost never become live targets or threats (and do not veto/poison a live decision); unknown radar and uncatalogued identities stay unknown |
| Range classes | 15% margin both directions (114 vs 116 against 100); outranged squad closes the gap; mixed squads judged per member, order independent (mean 130, mean 166 traps); dead/inactive/absent members ignored, empty squad holds |
| Multiple contacts | strongest identified contact decides in either order, in or out of the region; any unknown among several blocks aggression; contact order does not matter |
| Geometry | HOLD does not chase outside its region and uses the region edge; engagement destinations stay inside the region; DEFEND holds until a contact is within the squad's reach of the asset, reach follows the longest member, unknown/remembered/equal-match hold, strong foe at the gate wins over weak foe near the asset; missing or dead asset falls back to the region rule |
| DELAY | kites for unknown, weak, strong, outside and mixed contacts and all range mixes; holds with none |
| Lifecycle | WITHDRAW holds and walks to the rally; expiry holds for every kind and not one tick earlier; terminal fallback resets |
| Cadence/dwell/slots | selection on its own clock, request vs accepted under dwell (both directions), slots and `mode_started` stable, new assignment selects at once |
| Heuristic compatibility | the default and an explicit `heuristic` equal a verbatim copy of the old rule over a 5-kind x 3-tick x 27-scenario matrix; tactical differs from it where intended (RAID advantage, DEFEND intruder at the asset, HOLD foe outside, strong second contact) |
| Output | requested/accepted/executing consistent over the whole matrix |
| Runtime/isolation | the configured policy reaches the squad in a running bot; WITHDRAW not turned into a fight; four interleaved bots (round-robin, order reversed on odd ticks, 60 ticks) match isolated runs |

## RED evidence

Skeleton first: the variant, `fixed_mode() = None`, and `Tactical => scripted` as a temporary placeholder arm. The tests compiled. Run: `cargo test -p ach-core --test tactical --target-dir target/tactical-verification` (21:57) => **13 passed, 17 failed**, all behavioral (the placeholder behaves like the heuristic). Failures: hold chasing outside the region, outranged squad not charging, mixed-squad judgement, range margin, multiple-contact, unknown-among-several, DEFEND reach/unknown/asset-fallback/region tests, remembered/ghost, unknown identities, lifecycle (DEFEND not engaging one tick before expiry), tactical-vs-heuristic differences, runtime and interleaved. The 13 that passed were serialization, no-contact, DELAY, cadence/dwell, and heuristic compatibility, which the placeholder satisfies by design. The full log was kept in the session scratchpad (`red.txt`), not in the repo.

## GREEN evidence

- First implementation: 29 passed, 1 failed. The failure was my own wrong expectation: with no live members the placeholder-era scripted fallback says Kite (vacuous `all()`). I changed the rule to answer Hold explicitly and corrected the test comment. That is a rule decision, not a loosened assertion.
- After that, `tactical`: 30 passed. Whole `ach-core`: all suites pass (authority 3, budget 2, contracts 6, formations 7, hierarchy 10, observation 3, production_planner 37, protection 9, scheduler 4, selectors 16, tactical 30). `selectors.rs` was not touched and its 16 tests still pass.

## Mutation / break checks

Each mutation was applied to a scratch edit of `squad.rs`, the `tactical` tests run, and the file restored from a saved copy (sha256 verified identical afterwards, and a final full test run is green).

| Mutation | Result |
| --- | --- |
| remembered/ghost counted as current | caught (3 tests) |
| only the first current contact | caught (5) |
| Tactical falls through to the old heuristic | caught (17) |
| mean range instead of the shortest member | caught (2) |
| unknown identity guessed as range 0 | caught (5) |
| DEFEND ignores the asset (region trigger) | caught (1: reach test) |
| DELAY stops kiting | caught (3) |
| lifecycle no longer wins (early return disabled) | caught (1) |
| RAID without contact holds | caught (3) |
| HOLD pursues contacts outside the region | caught (4) |
| longest member instead of shortest for advantage | caught (2) |
| disadvantage branch removed | caught (5) |

All 12 were caught. The DEFEND-asset and lifecycle mutations are each caught by only one test, so those two are the thinnest guards.

## Commands run (all with `--target-dir target/tactical-verification`, in `D:\code\BAR\adaptive-command-hierarchy`)

| Command | Result |
| --- | --- |
| `cargo test -p ach-core --test tactical` (RED, skeleton) | 13 passed, 17 failed |
| `cargo test -p ach-core --test tactical` (after implementation) | 29 passed, 1 failed (empty-squad expectation), then 30 passed |
| `cargo test -p ach-core` (final) | every suite ok, 30 in tactical, 16 in selectors |
| `cargo clippy -p ach-core --all-targets -- -D warnings` | first run failed on a doc-list lint (`doc_lazy_continuation`, squad.rs); fixed; clean |
| `cargo check --workspace --all-targets` | exit 0 (also after the final edit) |
| `rustfmt --edition 2024 --check` on `runtime.rs`, `squad.rs`, `tactical.rs` | clean (after running rustfmt on `tactical.rs` only) |
| 12 mutation runs of `cargo test -p ach-core --test tactical` | all failed as listed above |

I did not run the runner or MiniBAR test suites, the full workspace tests or release qualification. `target/tactical-verification` is 869 MB; I left it in place.

## Limitations

- Behavior only, not performance. No scenario was run, so there is no evidence the rule improves on the heuristic; it may well lose.
- "Has a contact" means any current contact, not specifically the assigned target. The executor itself targets the assigned contact or the contact nearest the anchor, so a Kite in a RAID with an unrelated closer contact points at that contact.
- Range class uses the squad's weakest and strongest live member ranges only. It ignores health, speed, damage, formation position and numbers. Wounded units count fully.
- Kite in RAID is safe only because the executor's Kite goal still closes to 0.85 x range. A very large range advantage kites from a long way out.
- DEFEND reach uses the squad's longest member range as a proxy for what threatens the asset; the enemy's own range is not used for the trigger.
- HOLD triggers on the region boundary exactly; a foe just outside shooting in is not engaged.
- Orbit and Encircle are never selected by the tactical rule.
- Contact presence and range class are evaluated only at selection ticks and then held through the dwell, as for every policy.
- The thresholds (1.15, longest-member reach, region edge) are untuned design choices.

## For the coordinator (files I do not own)

- Runner: `ach-runner/src/baselines.rs` already lists `tactical` in its selector names and calls `set_selector`, so no change was needed to compile (`cargo check --workspace --all-targets` passes). Check whether `formation_stats` should report `tactical` requests against a fixed-mode fraction. It currently reports that fraction only for the five fixed modes.
- Docs/index: the ACH-404 row and status in `agent-board/index.md` were deliberately left for you.
- `legacy_keys()` in `selectors.rs` and `tactical.rs` both pin the current legacy `BotConfig` keys; a deliberate new `BotConfig` field must update both.
- Git warns that `squad.rs` and `runtime.rs` have LF endings in the working copy that Git would convert to CRLF; line endings were not changed by me.
