# Large defense-budget campaign

This is the larger, source-backed completed-defense search requested after the [independent wave experiments](ATTACK-LADDERS.md). Each battle resets the entire world. It does not test accumulated damage, live construction or repair-supported endurance.

Resource value is **metal + energy / 60**, as specified by the user. Build work is a separate limit. Raw metal, energy and work remain in every scorecard. The selected source definitions yield:

| Cohort | Resource-value limit | Build-work limit | Integer gun mixtures |
| --- | ---: | ---: | ---: |
| Strict five-HLT envelope | 2,591.6667 | 56,500 | 415 |
| Expanded two-Gauntlet exemplar envelope | 2,916.6667 | 56,500 | 459 total, including the 415 strict mixtures |

The four gun definitions are LLT `armllt`, Beamer/MLT `armbeamer`, HLT `armhlt`, and Gauntlet/MRPC `armguard`. Enumeration includes every nonempty integer combination within the resource and work limits. Two Gauntlets exceed the strict five-HLT resource budget, so those and the other 43 expanded-only mixtures are explicitly labelled. They are not silently mixed into the strict cohort. Cost bands retain resource value and work independently; a cheap layout and an expensive one are not presented as equal spending.

Affordable variants include no barrier, eight/sixteen dragon's teeth, or eight/sixteen fortification walls, with three clear-spacing choices. Barriers consume their actual budgets. A mixture already at its limit cannot receive free walls. Guns use a compact grid of at most five columns. Preparation selects and records legal source-terrain anchor offsets; geometry stays fixed throughout each force curve. Not every continuous spacing or ordering permutation is enumerated.

## Closed partial run

The run `runs/defense-budget-campaign-v1` was **stopped at the user's request on October 28**. It has 65,682 durable results of 117,760 planned calls: 243 mixtures have all 256 recorded calls, 30 have partial coverage and 186 were not sampled. An additional 24 registered calls were interrupted without durable results. All runner, supervisor, watcher and owned native processes are stopped.

Read the [completed-evidence findings](../../design-docs/ACH-Defense-Budget-Campaign-Results.md) and [partial analysis/audit report](../../runs/defense-budget-stopped-analysis/completion-report.md). The full matrix is incomplete. Frozen inputs:

- Prepared source maps, projected catalogs and physics provenance: `runs/defense-budget-inputs-v3/`.
- Derived execution plan: `runs/defense-budget-execution-plan-v4/plan.json`.
- Execution scripts: `runs/defense-budget-execution-source-v1/`.
- Native evaluator: `runs/defense-budget-native-v9/ach-defense-template.exe`, SHA256 `c8a8fc7fe7d963d33ddd46cbf191dd3c25f6392ac65c7b0c91993554805761ea`.
- Preserved historical progress snapshot: `runs/defense-budget-campaign-v1/progress.json` (stale after stop; use the final report for terminal counts).

The plan has **117,760 native calls**: 256 shared no-defense controls and 256 trials for each of 459 gun mixtures. Each mixture has 234–240 distinct inputs; integer packet plateaus cause some repeated calls. The preparation coverage receipt is `runs/defense-budget-prepared-coverage.json`. Calls, distinct inputs, qualified outcomes and statistical replication are different counts.

Contexts cover both extractor protection and region denial on Supreme Isthmus and All That Glitters. Four attack families use 16 smoothly increasing resource budgets, starting with exactly three Pawns and ending at up to thirty medium tanks of resources. The assault endpoint contains exactly thirty Stouts; the raider endpoint contains up to 113 Pawns. Actual metal/energy/work and any early discrete-packet overshoot of the advisory budget are recorded. Actual force value is nondecreasing within each curve. The final force-value ceiling is 7,800.

Seeds 31 and 47 alternate over the 16 levels: **eight points per seed**, rather than both seeds at every level. Capacity analysis keeps seeds separate. Walls, spacing, terrain, mission and attacker family vary between declared curves. Those assignments support scenario comparisons; they do not isolate a causal wall or spacing effect. No global champion is inferred from unqualified or incomplete coverage.

## Running and resuming

For a new source study, from the repository root:

```powershell
python tools/prepare-defense-budget-campaign.py --out runs/my-defense-budget-inputs
cargo build --release -p ach-minibar --bin ach-defense-template --locked --target-dir runs/ach-809/target
python tools/run-defense-budget-campaign.py --plan runs/my-defense-budget-inputs/plan.json --executable runs/ach-809/target/release/ach-defense-template.exe --out runs/my-defense-budget-run --workers 24 --max-calls 117760
```

The displayed call count applies to the current source snapshot. Preparation reports the actual count; the driver refuses an insufficient explicit budget. Prefer a frozen executable and copied execution scripts for a long run. The native streaming worker caches only immutable terrain/catalog inputs and creates a fresh world per call. It uses an optional campaign attacker with stable, body-clear public-terrain destinations, ordinary movement physics and normal legal observations. This controller is not a competitive BAR opponent.

For reproducibility, the historical frozen resume command is shown below. **Do not resume this user-stopped campaign without a new instruction to continue.**

```powershell
python -B runs/defense-budget-execution-source-v1/run-defense-budget-campaign.py --plan runs/defense-budget-execution-plan-v4/plan.json --executable runs/defense-budget-native-v9/ach-defense-template.exe --out runs/defense-budget-campaign-v1 --workers 24 --max-calls 117760 --timeout 180 --resume
```

Do not run that command while the existing owner is active. An OS lock rejects concurrent owners. Resume verifies plan, command, executable, source code, timeout, worker allocation, registration sequences and exact result bindings. Registered attempts without durable results become unknown and are never retried. Each worker has a finite, single-writer ledger and atomic native call claims. Cancellation stops new registrations and terminates only the driver's own child processes.

`--design-limit` is an explicit pilot prefix. A completed pilot is not completion of the full matrix. The earlier v1/v2 pilots are preserved separately and use older physics or controller versions; they must not be pooled into the final campaign.

## Analysis

Raw results remain in worker JSONL logs. For a complete run:

```powershell
python tools/analyze-defense-budget-campaign.py runs/defense-budget-campaign-v1 --output runs/my-defense-budget-analysis
```

Use `--allow-partial` explicitly for partial evidence, including the final user-stopped report. The existing closed analysis is under `runs/defense-budget-stopped-analysis/`; choose a new output directory for any reanalysis. Output includes JSON, design/point/curve CSV files and conditional cost-band comparisons. Largest resisted and cheapest breaking forces refer only to observed points under the same declared geometry, scenario, attack family and seed. Unknowns and successful no-defense controls cannot establish resistance. A qualified mission loss remains an observed break when its control is unavailable, although economic fitness then remains unavailable.

## Barrier mechanics and validation

The simulator was corrected before this run to use source collision heights and first surface contacts, owned-neutral barrier targeting/avoidance, independent movement/projectile blocking of wrecks, radial splash behind an intercepted shell, beam distance attenuation, and shared low/high Gauntlet reloads. Destroyed barriers no longer catch a later beam pulse or an airborne shell scheduled to arrive after destruction. The killing hit does not transfer arbitrary damage overflow through an intact wall. Dragon's teeth and fortification walls use their actual source health/armour; no fictitious universal damage-reduction factor was added.

All 626 simulator library tests passed, including barrier and destruction regressions. Native streaming was checked against single-call and fresh-repeat reports; immutable caching did not change results. Source and applied-executable receipts are under `runs/defense-simulator-candidate/`, `runs/defense-simulator-dynamic-candidate/`, and `runs/defense-budget-simulator-applied.json`.

This remains an approximate simulator: source archive movement masks, non-cylinder shapes, horizontal model offsets, animated muzzle origins, target-border range extensions and moving-body projectile sweeps have documented limits. The selected bot/tank movement classes cannot crush these barriers, so omitted heavy-unit crushing is outside this matrix. Neither these checks nor parameter search establishes complete Recoil parity or an ACH in-game policy promotion.
