# Five-minute commander opening: implementation and qualification

2026-10-26. The Armada commander-start prototype now runs construction, measured income, factories, constructors, reconnaissance and simultaneous combat platoons through 9,000 native ticks. The deterministic opening baseline is executable. Opening learning and competitive version selection are not implemented by this milestone.

The approved [specification](ACH-Five-Minute-Opening-Spec.md) and [implementation plan](ACH-Five-Minute-Opening-Plan.md) bound this qualification. **33 of 48 native calls were used: A 15, B 4, C 6, D 8. All six permitted full captures were used.** Failures and repeats are included. Stage D's eight-call allocation is exhausted; it was not expanded after seeing results. No extended opening training was launched. Existing frozen campaign artifacts were preserved; the separate ACH-1110 campaign interruption and ACH-1119 hybrid work belong to their respective owners.

## Review these recordings

- [Current five-minute opening](../runs/ach-1104/opening-qualified-02/replay.html): normal 1,000 metal / 1,000 energy start, two economies and multiple dynamic platoons. Jump to tick 6,000 for the middle of the fight, or tick 9,000 for final outcomes. Scroll below the tactical inspector for economy, construction identities and final objective tables. Choose Referee to see physical outcomes.
- [Choke construction failure](../runs/ach-1104/d-layout0-choke/replay.html): both forward LLT frames are destroyed before completion. This failure remains in the evidence.
- [Four-LLT fortress](../runs/ach-1104/d-layout1-fortress/replay.html): completed defenses remain untested by attack. Completion does not establish defense utility.
- [Nine-run evidence scorecard](../runs/ach-1104/scorecard-final/report.md) and [machine-readable evidence](../runs/ach-1104/scorecard-final/scorecard.json).

The captures are sampled records of the original native pass, with commands, feedback and important decision transitions. They are labeled **Live native capture**, with zero reconstructed hash-verification ticks. Offline inspection rebuilds presentation without stepping a world. Actor filters are display boundaries; the developer replay file also contains referee data.

## Implemented behavior

Construction commands pass through the same roster ownership and proposal allocator as combat commands. Stable job, producer, project and frame identities survive delayed acknowledgments, cancellation and loss. Quartermaster owns commanders, constructors and factories. Combat products enter reserve and transfer through the existing epoch/reset/arrival protocol. An empty opening army waits for production instead of immediately failing.

The opening scheduler runs an explicit dependency graph with shared authorization and an eight-second cash-flow forecast. Authorization is a permission limit, separate from native cash. Construction streams resources; short jobs do not reserve an entire eight seconds of nominal drain. Confirmed failed attempts allow later work to proceed, while unresolved execution blocks replacement. Historical completion remains true after a produced unit is later killed. Native cancellation and product-frame loss now release the surviving factory's exact current project binding.

Operations creates persistent exact-asset Defend objectives for active extractors and factories, assigns explicit evasive reconnaissance, and creates Raid objectives only from legally disclosed contacts. Both economies and all combat controllers remain active until the full opening horizon. Missing contact never proves a kill. Referee kills are timestamped within each order's validity window; ProtectUntil results are latched at their requested physical tick.

Economy evidence includes starting stock, actual per-entity generation, native spend, storage, overflow, income rates, project spend, first attributable extractor income and productive time. Sixty-second checkpoints are retained in compact results. Casualties include native tick, side, unit type, source costs, active state and pre-step platoon. A frame created and lost between snapshots is explicitly listed as unattributed if its metadata is unavailable. Source cost of an unfinished frame is not its sunk investment.

Defense candidates use public terrain, owned assets and disclosed static occupancy. They respect snapping, footprint constraints, known factory exits, builder body routes, weapon range and public firing geometry. Coverage candidates favor economic approaches; Approach candidates sample around a declared public choke focus. Candidate scores are diagnostics, not rewards or proof of successful shots. Actual native placement and combat remain authoritative.

## Qualification results

### A and B: source-backed construction and production

The no-build control generated exactly 120 metal and 1,800 energy per commander over 1,800 ticks. The construction capture completed a mex and solar on both sides, with first attributable mex income at tick 181. Project spend was 205 metal / 500 energy; native team energy spend was about 662 including extractor upkeep. Generation reconciled to native team totals.

The mirrored construction test first exposed a native odd-footprint snapping bug: travel reach used the requested center while placement used the snapped center. The canonical center is now stored before routing. Failed original calls are retained. The completed production baseline built 17 planned jobs per side, including lab, constructor, radar, LLT and a source-supported mixed bot force. A separate source LLT probe verified actual launches and damage.

The factory recovery regression first failed because cancellation retained a deleted project binding. After the native fix, a second check found a stationary fixture product blocking a later release. The test now explicitly clears its completed fixture unit from that lane; the corrected, unchanged 400-tick horizon passes both cancellation and unfinished-product destruction recovery without refunds or identity reuse. These are calls 20â€“22, including both failures.

### C: full five-minute integrated opening

Four preregistered original matches completed the full horizon in both orientations. They exposed a dependency defect where loss of a completed product could stop the next factory order. Calls 23 and 33 verify continuation with the corrected scheduler and new terrain catalog. Call 33 uses the final output semantics:

| Measurement | Side 0 | Side 1 |
| --- | --- | --- |
| Jobs dispatched | 17 | 17 |
| Historically completed and activated | 17 | 16 |
| Jobs currently in Completed state | 15 | 12 |
| Unresolved jobs | 0 | 0 |
| Actual generated metal | 1,576.33 | 1,342.80 |
| Actual generated energy | 30,487.60 | 30,487.60 |
| Actual team metal spent | 2,098.00 | 2,048.37 |
| Actual team energy spent | 14,184.50 | 13,077.89 |

There were 1,189 engine actions, zero rejections and seven recorded casualties. The side 0 LLT fired 13 shots. Both Raid objectives failed to destroy their named targets by the deadline; all surviving protected assets' Defend objectives completed. This is not a match winner declaration. Side 1's unfinished extractor loss prevents historical plan completion; later combat losses do not erase side 0's completed production history.

Call 33 reproduces call 23's physical results; its changes concern accounting and presentation semantics. It is not a learned improvement or an independent seed replication.

### D: eight terrain and investment contrasts

The [frozen manifest](../examples/bar-opening/placement/manifest.json) was written before outcomes. Two synthetic ridge/gap maps compare a one-LLT local baseline against no defense, fourth-extractor greed, a two-LLT choke battery and a four-LLT fortress. The variant changes side between layouts. The held-out layout changes the whole gap geometry and is spatially asymmetric, so these are not exact matched side swaps or generalization proof. Planned source costs remain separate metal/energy columns.

All eight calls completed 9,000 ticks with zero rejected actions and zero unresolved jobs. The [compact summary](../runs/ach-1104/stage-d-summary.json) preserves all cases. Every destruction in these eight runs has casualty metadata; no unattributed casualties occurred.

| Variant | Central gap | Shifted gap |
| --- | --- | --- |
| No defense | All 16 jobs historically complete | All 16 jobs historically complete |
| Greed | Fourth mex about 9.63% built at horizon | Fourth mex about 9.48% built at horizon |
| Choke battery | Both LLT frames lost at 12.5% and 2.5% progress | Both LLTs completed; one later lost; surviving LLT fired 9 shots |
| Fortress | All 20 jobs historically complete; four LLTs fired zero shots | All 20 jobs historically complete; four LLTs fired zero shots |

The existing economic plan produces the same generated-metal totals across these D contrasts. The unfinished greedy mex earns no invented future income. The unattacked fortresses establish an investment tax, not superiority. The central choke case demonstrates the need to secure a site and protect construction; automatically requesting the next LLT at the same exposed focus does not solve that problem.

The runner/evidence comparison works, but **defense-policy superiority and opening-learning readiness are not established**. Enemy pressure does not exercise local defenses consistently. No policy or weight is promoted from these eight results. ACH-1120 records the next pressure and construction-safety review; a new bounded manifest must precede further D qualification or an opening-learning pilot.

## Terrain and source fidelity

Claude's source exporter and fitness review are integrated. The original `examples/bar-opening/inputs` remains frozen Aâ€“C evidence. New `terrain-inputs` converts static BAR max-slope angles with tan(degrees) to MiniBAR's height-span/footprint-diagonal ratio. Source movement slope limits create separate experienced-slope masks: flat high plateaus stay traversable; steep edges constrain access. These are coarse sampling approximations, not BAR terrain-normal or leveling parity.

The new catalog enables the existing Recoil height-aware envelope. A declared supplied-unit, 900-tick Guard probe used real radar and a source low-mode cannon at a 400-unit shelf. It launched 11 shots and dealt 2,900 actual damage at distance 1,440, beyond nominal range 1,220 and within the computed downhill reach 1,505.52. The probe explicitly initializes its supplied Guard enabled/powered because passive source activation is not qualified. It does **not** prove construction activation, affordable plasma production or correct high-trajectory mode switching in an opening.

The optional Guard branch is deferred: 1,250 metal / 12,500 energy plus the normal 2,098-metal plan exceeds the demonstrated five-minute resource envelope. Commander DGun, death explosions, several script/gadget behaviors, terraforming, repair/reclaim and complete BAR simulation remain outside this source-backed subset. Guard exports only its priority low mode; the alternate lob and trajectory dummy are omitted to avoid double firing. Full BAR hosting remains future work.

## Verification and provenance

Focused Rust checks passed: the 171 core library tests; new construction, command, cash-flow, demand, dependency and opening-team tests; existing budget/team regressions; pure adapter bridge/production/config/Operations/placement/retention/outcome/preflight checks; three existing inspector identifier checks. Registered native protocol, production, cancellation/loss, route, storage/income and elevation probes passed after the recorded failures. Python checks passed: exporter 48, placement fixtures 6, scorecard 9 and compactor 13. Viewer model tests and 12 opening-panel tests cover historical visibility, safe text and final referee gating. Shared Rust formatting and focused whitespace checks were run. These are focused results, not a claim of a clean unrelated workspace-wide suite. An explicit paired-hidden-world runtime regression remains deferred in the plan; the current siting API accepts legal snapshots and public immutable inputs, with deterministic and disclosed-occupancy checks.

The current replay was visually inspected in hidden headless Edge at tick 6,000, and the final objective component was checked at the horizon. Full-capture decisions were reduced from 18,002 to roughly 1,633 while retaining sampled world history and important evidence. Results no longer duplicate the entire decision trace. Raw originals of the first dense C capture have exact-byte, SHA-verified gzip archives in `runs/ach-1104/opening-selfplay-compact-03/archive`; originals remain intact.

The new `runs/ach-1104` artifacts were also compressed transparently in place with NTFS compression. Windows-reported storage for 136 selected evidence files fell by 1,109,946,191 bytes (about 1.03 GiB); every selected file's SHA256 remained unchanged. The receipt is `runs/ach-1104/storage-verification.json`. No historical runs were deleted or moved.

Qualified executable: `runs/ach-1104/bin/ach-opening-stage-d.exe`, SHA256 `391f97af098fbf0569a5c38c8295ad8fd79e4fb9f54081a80cd7014d7f6e73bb`.

Combined native patch: [minibar-opening-protocol.patch](../patches/minibar-opening-protocol.patch), SHA256 `55c205ab0dbe76c59fb74a61b2d99d85b0cbf53a18ff734275bbf04e34096ff9`. It targets the recorded native source baseline; it is not a substitute for all earlier native layers. The local sibling is patched and qualified. New CLI runs copy their catalog/map inputs and record binary/native/input identities in manifests. The new terrain catalog SHA256 is `c5ed7e56228281c24a1d4cd86f85fa374a4a354beed7b8ec8c8390de22bbd719`.

## Run and inspect locally

Open an existing capture without simulation:

```powershell
Start-Process .\runs\ach-1104\opening-qualified-02\replay.html
Start-Process .\runs\ach-1104\d-layout0-choke\replay.html
```

Rebuild presentation into a new directory, consuming no native calls:

```powershell
.\runs\ach-1104\bin\ach-opening-stage-d.exe --inspect runs/ach-1104/opening-qualified-02 --out runs/opening-review
```

Run a new **compact** five-minute qualification within the remaining C/global call allocation:

```powershell
.\runs\ach-1104\bin\ach-opening-stage-d.exe --scenario examples/bar-opening/scenarios/opening-compact.json --out runs/my-opening
python -B tools/opening_scorecard.py --run runs/my-opening --out runs/my-opening-scorecard
```

This writes accounting, lifecycle and objective results, with no full replay or training. The six-capture quota and D allocation are exhausted. Further captured qualification or training needs a separately bounded manifest; do not reset the existing ledger or relabel failed cases. The code can be rebuilt with `cargo build --release -p ach-runner --bin ach-opening --target-dir runs/ach-809/target` against the qualified local native checkout.


## November 2 native learning checkpoint

The real opening reference, sampled conversion, reward-informed update and exact-resume path now passes under a bounded six-call contract. See [overnight review](ACH-Overnight-Review-2026-11-01.md) for fresh qualification, partial-motion factory recovery, neutral-wreck accounting, immutable failed attempts and explicit non-promotion. This is mechanism qualification; diverse curriculum performance and extended-run stability remain future gates under ACH-1194.
