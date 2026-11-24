# ACH-1257 report v2: contextual route-headroom manifest, successor attempt

Disposition: **PARTIAL, review-ready as a packet; still not a collectable design.** Authority: none. Registered calls 0, executed calls 0, allowance 0. The actual outcome table is EMPTY and evaluates HELD; `route_learning_ready` is false. Every opposing direction below is an authored hypothesis, never an observed label.

Parents: [ACH-1092](ACH-1092-route-learning-readiness.md), [ACH-1054](ACH-1054-terrain-choice-learning.md). Task: [ACH-1257](ACH-1257-contextual-route-manifest.md). Contract read, not changed: [ACH-1249](2026-11.md#ach-1249) (`contract.json` sha256 `9403141c5f5b62c7ee38a98e5362fa04569a40ee3848c97b45ad6c10dd133df8`). v1 ([report](ACH-1257-report.md), `runs/ach-1257/`) is untouched and its control digest `ccda76f13870019abcd1aa5fa9bb4616742dad6e928a0bcff860da08694e92ff` stays a sealed v1 identity.

## What changed against Root's three findings

1. **Missing controls: 15 of 18 unbound became 6 of 18.** 12 controls are bound to newly authored, offline-admitted fixtures with source-cited mechanisms: flat (3), no_choice (3), identical_paths (3), single_action (3). Two kinds stay recorded gaps (6 slots) because no fixture-level construction exists:
   - `unknown_terrain`: the runner always derives known terrain from the emitted map or, when `map_path` is null, a flat map (`runner.rs:448-456`, `:486`), so the absent-terrain branch (`terrain_navigation.rs:293-297`) is unreachable from any scenario field; removing a class layer is refused by the builder and unverifiable offline.
   - `unknown_threat`: contact identity is native observation state (`observation.rs:262`, minibar `observation.rs:128`). The binding proves the live builder realizes `unknown_enemy_profile` byte-identically to `short_threatened_long_safe` apart from names (`proofs.unknown_threat_label_only`), so no distinct fixture exists.
   Source-cited mechanisms of the bound controls: no_choice is the typed quiet Hold/OccupyUntil construction (no raid destination, no radar spawn; a selection needs a `CombatIntent` destination, `terrain_navigation.rs:366-374`); identical_paths is a single-crossing canyon with no priced threat on the approach (`:566-568`, `:656-658`); single_action is the same choke topology with a deadline that makes the long route miss it by 10 percent, so `terrain_route_policy.rs:275` masks Safer. This second use of the mask also corrected a design hazard: a Shortest-favoring deadline must keep Safer legal, or the context becomes no-choice.
2. **Opposing-preference construction.** Slots 01-03 of each split are `choke_with_bypass` contexts with a lawful authored hypothesis `H_shortest`: Safer prices every disclosed threat at 8 per world unit regardless of strength (`terrain.rs` `path_threat_cost`; `terrain_navigation.rs:17`), so it is expected to take the bypass around a weak holder; the bypass is authored to use about 92 percent of the deadline for the slowest attacker (legal), the short route at most 70 percent (deadlines 3,300-5,910 ticks, all within the proposed 6,000), and the attackers are at least 1.5x the holders in source value. Slots 04-06 are Safer-favored hypotheses (holders at least as valuable as the attackers, builder deadline untouched). Idealized one-direction probability is 3 vs 3 per split = 0.03125 (below 0.05) only if all six hypotheses hold in a split; one unrealized hypothesis lifts it to at least 0.1034. The v1 value was at least 0.3349.
3. **Evaluator compatibility, measured.** `contract_diff.py` builds a contract-shaped instance in memory and runs a vendored byte copy of the accepted evaluator. Findings: `validate_contract` accepts the instance; ids, seeds, variants, thresholds, hand rule, source pins and 216/72 arithmetic are identical; only `ancestry`, `topology`, `construction_status` and `public_design` (map size, bends, note) differ per family (18 families). At table level `evaluate()` refuses a 60-row stage with `arm coverage: expected 72 retained rows per completed stage` because the 2 gap-control contexts per split (6 contexts, 12 rows per stage, 36 rows in total) have no fixture. Root decides on an adapter or contract change; none is made.

## Files (all new, under `runs/ach-1257-v2/` plus this report)

| File | Role |
| --- | --- |
| `prepare_route_manifest_v2.py` | Pure standard-library preparer: `build`, `verify`, `check-table`, `seal`; 86 tagged refusal rules |
| `author_contexts.py` | One-time helper: calls the live builder `realize()` in memory on 30 authored case specs (18 candidates, 12 bound controls), writes only the named binding, `--verify` re-authors and compares |
| `authored-binding.json` | Binding: raw facts, scenario/base-scenario/map sha256, fixture-seed attempts, family screen, unknown-threat proof, builder source hashes |
| `route-context-manifest-v2.json`, `REVIEW-PACKET.md`, `outcome-table.EMPTY.json` | Manifest, rendered packet, the empty native envelope (equal to the accepted 1249 `actual-table.json`) |
| `contract_diff.py`, `contract-diff.json`, `vendor/route_table.py` | Read-only adapter/diff tool, its output, and the accepted evaluator byte copy (hash-checked against the live file before use) |
| `test_prepare_route_manifest_v2.py`, `test-results.txt` | 76 refusal and isolation tests and their output |
| `mutation_check.py`, `mutation-results.json`, `mutation-results.txt` | 86 rule mutants, all killed |
| `MANIFEST.json` | sha256 and byte size of the other 14 files (itself sha256 `1db35c5843abadbf3879827b9645f1f3623f6df8d0b9515174e3541e8918b8ee`) |

Key hashes: preparer `7ea6634808303f118a043548b71519e42c47d93bccfdbc62a52ca5174fdab73a`; manifest `56cb965bab16218f07b2954e0a61791f0b274f7fdc527ee719f1443cfe5a8454`; binding `8cf2bb43c8d628879fd77385c1dc657e289e940f717b56e665bd6a77fe347f9f`; v2 negative-control set digest `961d47b49539ad4deed4b509d521d9fa01183d528efb5c02f8f09dd6061b6f2e` (pin this, never the sealed v1 digest).

## Separation and identity

- Every authored v2 context (30 of the 36 slots; the 6 gap controls have none) is newly authored: no curriculum case is reused, none appears in the V7/V22 exposure ledger (the exposed v1 development context `c9e9ee20f68774a1` is gone), none is fit-eligible.
- Train, development and held_out share no ancestry label, case id, contract seed, fixture seed or non-vacuous topology tuple (family, separators, roster size, canyon gap ratio). Contract slot ids and seeds 109200-109411 are the identity.
- Seeds are named: the contract seed is the run identity and the scenario `seed` field (recorded transform); the fixture seed (57,000,000 + split x 100,000 + slot x 1,000 + 500 for a control + attempt) only fed the builder rng that placed units, selected by an outcome-free static scan. Horizon: tight deadlines are at most 6,000 ticks; safer-favored and control deadlines keep the builder horizon (11,700-27,600), above the proposed 6,000, which stays Root's decision (G-HORIZON; the 6,000 figure is from the ACH-1249 design package, not the accepted execution contract).
- Immutable control digest rules kept: any change to kind, case, seed, scenario hash or gap status changes the digest; controls are never fit and stay in the denominator.

## Gaps recorded plainly (nothing invented)

1. `G-CONTROL-unknown_terrain` and `G-CONTROL-unknown_threat`: 6 of 18 control slots unbound (blocking for the contract as accepted).
2. `G-SHORTEST-HYPOTHESIS-UNPROVEN` (blocking for opposing evidence): the Shortest-favoring family needs Safer to take the bypass (it may skirt the threat locally), identity-disclosed defenders (radar-only blips carry no profile), a legal long ETA and a survivable holder. All unobserved.
3. `G-TOPOLOGY-CLASS-SUPPLY`: the builder offers two route-relevant gate families, so 18 candidate slots use 13 distinct (family, separators) classes; 5 slots (choke separators 1-5) reuse a class another split uses, separated only by roster size. Flat controls have no topology to separate (`G-TOPOLOGY-VACUOUS-FLAT`). Independence is unreviewed.
4. `G-GATE-FAMILY-SUPPLY`: the family screen shows hill_decoy, ridge_overwatch, own_structure_lane and flat_control put the holders 384 elmos from the attacker start and canyon_staged has one crossing, so the v1 candidates from those families were not tradeoff-bearing. large_force_gate also screens as gate-bearing but is excluded (its role is large-force funnel refusal; at band-0 force it duplicates a one-wall choke).
5. `G-CONTRACT-ADAPTER`: 60 bound rows per stage against 72 required (above).
6. `G-DEADLINE-PROXY`: ETA fractions use authored polyline lengths and catalog `max_speed` read as elmos per second at 30 ticks per second; the navigator's own searches and the 31 recorded inputs are the authority.
7. `G-CONTROL-mechanisms-unobserved`, `G-NATIVE-UNKNOWN`, `G-CAPTURE-D-EXEC-D-SCHED-D-SCORE`, `G-FEATURE-LIMITS`: bound controls are authored structures; native feasibility, designation, masks and every outcome are unknown; D-EXEC, D-SCHED and D-SCORE do not exist; the 31 inputs carry no hill or station information.

## Prospective finite accounting (planning only)

Per split: 6 candidates + 4 bound controls = 10 contexts x 6 arms = 60 planning calls (72 required by the evaluator); 180 bound + 36 unbound = the 216 ceiling. Nothing is registered, executed or allowed; stage policy is train alone first, stop on failed opposition or lower bound, no retry.

## Commands and results (Python 3.10.11, from `d:\code\BAR\adaptive-command-hierarchy`)

```
python -B runs/ach-1257-v2/author_contexts.py --out runs/ach-1257-v2/authored-binding.json     -> 30 contexts, 2 passes equal, sha256 8cf2bb43...
python -B runs/ach-1257-v2/author_contexts.py --verify runs/ach-1257-v2/authored-binding.json  -> IDENTICAL (also repeated at the end)
python -B runs/ach-1257-v2/prepare_route_manifest_v2.py build --out-dir runs/ach-1257-v2       -> BUILT, bound 12 / gap 6, EMPTY_HELD
python -B runs/ach-1257-v2/prepare_route_manifest_v2.py verify                                 -> VERIFIED (fresh rebuild byte-equal)
python -B runs/ach-1257-v2/contract_diff.py --out runs/ach-1257-v2/contract-diff.json          -> fields above; 60-row stage refused
python -B -m unittest discover -s runs/ach-1257-v2 -p "test_prepare_route_manifest_v2.py" -v   -> Ran 76 tests, OK
python -B runs/ach-1257-v2/mutation_check.py --json runs/ach-1257-v2/mutation-results.json     -> baseline exit 0; 86 of 86 killed; exit 0
python -B runs/ach-1257-v2/prepare_route_manifest_v2.py check-table runs/ach-board-20261110/route-headroom-execution/actual-table.json -> HELD, exit 2
python -B runs/ach-1257-v2/prepare_route_manifest_v2.py seal                                    -> 14 files, 0 mismatches afterwards
```

Mutation groups required by the task: split separation 15/15, negative controls 18/18, empty-table rule 10/10, control binding 6/6, opposing-direction accounting 7/7. The first mutation run found two multi-line rules not tagged; they were rewritten as single-condition rules and the whole run was repeated.

## Not run, and limits

Not run: Cargo, any native process or World, training, optimizer, any of the 216 planning calls, old-window retry, commit or push. The only generation step was the existing offline builder's `realize()` imported in memory; no fixture bytes were stored. I did run the accepted `route_table.py` once with no arguments (read-only, `python -B`, printed HELD); the vendored copy is otherwise used only through import, and its `synthetic_table()` rows were generated in memory for the shape probe, never saved, with no outcome content. No edit to `runs/ach-1257/`, the review intake, the accepted contract or evaluator, `tools/`, `crates/**`, the board index or any other task page.

Limits: tested on Python 3.10.11 only. Mutants are single-condition loosenings of the preparer's own rules and do not prove sufficiency. Hash and rule checks do not prove semantics. The authored mechanisms, ETA fractions, priced exposure and value ratios are planning proxies. The 3 vs 3 arithmetic is idealized power arithmetic, not a prediction; native feasibility, designation and all outcomes are unknown. Nothing here shows route headroom, opposing preferences or readiness.
