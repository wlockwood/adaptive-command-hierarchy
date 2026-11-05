# Earlier commander economy: November 3

The commander can now take feasible economic work while the initial factory roster finishes. The opt-in `macro_strategy_per_side[0].bootstrap_economy:true` keeps full-bootstrap military and Operations gating, protects the source-priced authorization for unsubmitted mandatory units, and uses the existing streaming cash-flow, temporary-priority, ownership, construction-risk, routing and factory-egress checks. The option remains off by default.

Four new matched 9000-tick episodes completed with zero rejected commands, zero rejected/unresolved jobs and all mandatory prefixes completed. Their allowance is closed and fully spent; no optimizer, promotion or long training ran. Both new default controls exactly match the previously frozen normal/stress event controls in physical sides, events, referee outcomes, samples and action/rejection counts, without any diagnostic exclusion.

## Actual handoff and income

In normal, the last prepared wind turbine activates at tick 1776. The commander dispatches its next mex on that same tick, receives native acceptance at 1777, performs positive native work at 1961 and earns actual income at 2141 while the mandatory roster remains unfinished until 3320. The control dispatches the commander mex at 3240 and first earns income at 3605. These commander jobs mine the same public node at `(768,1152)`: actual first income advances **48.8 seconds**. Movement before first work is travel, not a thinking gap.

Under resource stress, the last prepared solar activates at 2001, and the commander dispatches its next mex at 2001. Native acceptance is 2002, positive work 2187 and first income 2563. The control's first rolling mex income is 5866, **110.1 seconds later**, but at a different node. Matching the commander jobs at `(768,1152)` gives control 5927 versus treatment 2563, **112.13 seconds** earlier. Report both comparisons explicitly rather than joining raw unit IDs across episodes.

| Measure, treatment minus control | Normal | Resource stress |
| --- | ---: | ---: |
| Generated metal | +1055.00 | +1145.28 |
| Metal overflow | +415.40 | +255.15 |
| Usable generated metal | +639.60 | +890.13 |
| Initial constructor release | unchanged | 12.47 s later |
| Initial Warrior release | 7.60 s later | 11.13 s earlier |
| Full prepared prefix release | 3.93 s later | 14.47 s earlier |
| Total builder unassigned seconds | +55.47 | -114.77 |
| Unassigned fraction of active builder time | 55.98% to 49.87% | 68.86% to 48.22% |

These are whole-trajectory differences from the opt-in policy. The entire metal gain is not attributable solely to the first handoff. Normal control's constructor releases at 1990 and dies at 4280; treatment releases it at 1990 and it survives the horizon. Total active builder time therefore differs: 376.33 versus 533.70 seconds. The raw idle increase alone is misleading, while the normalized fractions still do not establish universal utilization improvement.

Both treatments have higher time-integrated combat DPS but lower time-integrated combat HP. Builder travel, stalled build-power time and overflow also increase. Normal treatment has two successful Raids against different opponent mobile units, while its factory Raid fails; the control raids a different Warrior. Stress control raids a mex and treatment raids a solar, both unsuccessfully. Objective populations and targets change, so these are not paired win-rate trials or proof of general tactical improvement.

## Remaining strategic constraint

The late parent reports show 1350 metal stored, with lifetime authorization used 2169/2200 in normal and 2142/2200 in stress. The fixed authorization leaves 31 and 58 metal respectively. Stress military headroom is 43.5 metal, below a 54-metal Pawn even though total remaining authorization is 58. Existing category allocation and the experimental lifetime ceiling are now visible constraints on useful spending. Raising the number arbitrarily would conceal the issue. ACH-1237 requests an actor-legal funding/renewal design that preserves accounting; ACH-1238 separately examines source-priced whole-job allocation.

The current learning modes still lack qualified broad choice coverage. This engineering result does not qualify completion-driven learned clocks or justify a day-scale campaign. ACH-1235 remains the curriculum gate. ACH-1234 is redirected to independent review of the early-build/assist/production tradeoffs rather than reimplementing the completed gate.

## Verification and evidence

Six new Core cases plus the full **1328 Core tests** pass. Final **94 Host/configuration checks** pass, including seven actual Host continuity cases. **48 learning-boundary checks** and workspace/all-target release compilation pass. Only two Host files changed after the broad verification to repair a reviewed stale-authority alarm; exact Core/train byte comparison justifies reusing their completed tests. Six pure controller tests cover owned output bounds and consumed configuration/input consistency.

The source reviewer found that a pending-cost increase could otherwise retain stale authority between decision ticks. A failing Host regression reproduced this; the repaired alarm compares actual baseline plus pending obligations immediately. Its transfer regression confirms normal pending-to-ledger transfers do not create extra decisions. Default-off timing remains unchanged. All 30 early parent records in the native treatments preserve the protected cap arithmetic and grant no new military allowance before full bootstrap.

The controlled build/source identity is ACH `3b96f52e27fcb115`, MiniBAR `30ce3010c5e17d46`. Source snapshots, Cargo metadata and executable bytes have separate pins. The standalone opening CLI does not embed the general runner identity strings; no stronger embedded/process-authentication claim is made. The first offline freeze attempt caught that mistaken assumption, preserved its partial copies and spent zero native calls.

[Opt-in examples and single-episode commands](../examples/bar-opening/bootstrap-economy-v1/README.md). Prepared programs match both qualified treatments. Existing controls remain in continuous-builders; no default activation occurred.

Replays: [normal](../runs/ach-bootstrap-economy-20261103/qualification-v1/normal-early/result/replay.html), [resource stress](../runs/ach-bootstrap-economy-20261103/qualification-v1/resource-stress-early/result/replay.html). Both have 1501 frames through 9000 ticks. The independent audit checks bytes and native records; it makes no visual replay-quality claim.

[Native audit](../runs/ach-bootstrap-economy-20261103/independent-native-review.md), [source-review repair](../runs/ach-bootstrap-economy-20261103/independent-source-review-followup.md), [controller review](../runs/ach-bootstrap-economy-20261103/independent-controller-review-followup.md), [raw metric/lifecycle audit](../runs/ach-bootstrap-economy-20261103/results-review-v2.json), [remaining-spend witness](../runs/ach-bootstrap-economy-20261103/remaining-spend-ceiling.json), [closed disposition](../runs/ach-bootstrap-economy-20261103/qualification-v1/disposition.json), [frozen build](../runs/ach-bootstrap-economy-20261103/build-receipt-v2.json).
