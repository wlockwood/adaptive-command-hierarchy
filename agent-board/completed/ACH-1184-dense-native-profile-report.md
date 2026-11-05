# ACH-1184 dense native profiling pair

Largest measured overall coarse scope: `world_ns` at 147.040 seconds. Largest measured internal controller scope: `combat_positioning` at 36.015 seconds inclusive. This is a measured hotspot on one dense encounter; it does not by itself identify an optimized implementation or tactical improvement.

Both sequential calls exited 0. Final state hash `2276657086927142132`, configuration fingerprint `1e2a531f05580549`, effective configuration, full summary, objective-success ticks, model/catalog/map fingerprints and action counts match exactly (13500 ticks, 57304 issued actions). All 23 immutable hashes and both owned terminal receipts verified. The first process explicitly cleared `ACH_CONTROLLER_PROFILE`; the second set it to 1 from the same inherited base environment.

Scenario: exact ACH-1174 recovery-v2 fresh0062, 159 Armada versus 228 Cortex mobiles on choke terrain, starting actor `6de782...`, seed 4743230285838713717. Both use frozen runner `b9a7ee...`, side 0 and compact metrics; no replay capture, optimizer or promotion.

| Process | Owned wall seconds | Owned CPU seconds |
| --- | ---: | ---: |
| off | 199.187 | 197.500 |
| on | 199.610 | 197.766 |

On-minus-off observed overhead: wall 0.423 seconds (0.21%); CPU 0.266 seconds (0.13%). One sequential pair cannot isolate measurement noise, frequency changes or order effects; negative overhead would not imply acceleration.

| Profiled coarse/host scope | Seconds |
| --- | ---: |
| observation_ns | 10.201 |
| controller_ns | 41.103 |
| world_ns | 147.040 |
| host loop_wall_ns | 199.401 |
| host covered_ns | 199.224 |
| host residual_ns | 0.177 |
| host run_prepared_wall_ns_before_outcomes | 199.413 |
| host destruction_feedback | 0.013 |
| host objective_check | 0.007 |
| host observation_query | 7.658 |
| host pending_feedback | 0.017 |
| host snapshot_conversion | 2.541 |
| host supply_feedback | 0.004 |
| host supply_snapshot | 0.840 |

`observation_query` and `snapshot_conversion` are subsets of `observation_ns`. Host residual is the provided loop-wall-minus-covered measurement, not an exclusive controller stage. Controller scopes below are inclusive and may nest; do not sum rows as exclusive CPU. Totals combine only disjoint side/tick-class occurrences of the same named scope.

| Controller scope | Calls | Inclusive seconds | Max per-step milliseconds |
| --- | ---: | ---: | ---: |
| step_total | 27000 | 40.785 | 168.070 |
| execution | 1800 | 36.635 | 167.871 |
| combat_positioning | 1800 | 36.015 | 167.476 |
| allocate_slots | 1800 | 19.475 | 51.828 |
| steer_travel | 1250 | 15.652 | 149.832 |
| platoon_plan | 27000 | 1.154 | 1.617 |
| housekeeping | 27000 | 0.659 | 0.331 |
| scout | 28800 | 0.494 | 1.341 |
| validate | 27000 | 0.447 | 0.275 |
| shared_fire | 27000 | 0.255 | 0.156 |
| cadence | 27000 | 0.233 | 0.165 |
| firing_yields | 40 | 0.207 | 8.915 |
| plan_detail | 4276 | 0.200 | 0.540 |
| squad_loop | 1800 | 0.176 | 0.796 |
| scheduler_drain | 27000 | 0.063 | 0.304 |
| trace_build | 27000 | 0.031 | 0.064 |
| route_search | 0 | unknown | unknown |
| terrain_navigation | 0 | unknown | unknown |

| Counter | Count |
| --- | ---: |
| allocation_requests | 243,964 |
| closest_approach_calls | 108,455,279 |
| own_lookups | 8,304,046 |
| plan_detail_bytes | 15,383,692 |

`allocation_requests` counts slot requests, not heap allocations. Closest-approach and own-lookup counts measure work frequency, not exclusive cost. Missing/unused stage times remain unknown.

| Side / tick class | Steps | Inclusive step seconds |
| --- | ---: | ---: |
| 0 / execution | 900 | 17.110 |
| 0 / other | 12600 | 2.132 |
| 1 / execution | 900 | 20.045 |
| 1 / other | 12600 | 1.499 |

Slowest retained controller steps (top eight across two bounded 16-row reports):

| Side | Tick | Execution tick | Own units | Contacts | Step milliseconds | Largest inner scope |
| --- | ---: | --- | ---: | ---: | ---: | --- |
| 0 | 3525 | True | 143 | 167 | 168.070 | combat_positioning |
| 0 | 3210 | True | 145 | 167 | 163.340 | combat_positioning |
| 0 | 480 | True | 159 | 174 | 160.513 | combat_positioning |
| 0 | 5010 | True | 127 | 163 | 160.391 | combat_positioning |
| 0 | 465 | True | 159 | 174 | 152.815 | combat_positioning |
| 0 | 495 | True | 159 | 175 | 152.113 | combat_positioning |
| 0 | 1605 | True | 152 | 172 | 151.527 | combat_positioning |
| 0 | 1620 | True | 152 | 172 | 150.044 | combat_positioning |

Frozen older trainer reference: native tick count equal=True; controlled outcome equal=True. Its executable/source identity is different: old trainer `a65b961...` versus runner `b9a7ee...`, which includes the new guard authority correction. The old reference has no retained final-state hash, and matching score/outcome does not establish identical process provenance. Exact build identities and comparison fields are in the machine-readable analysis.

The world scope includes simulation stepping plus adjacent team/loss/target-health accounting; these measurements do not split its internal operations. A world-scope hotspot therefore motivates deeper bounded simulator measurement, not a claim that a particular combat or collision routine is slow. This dense metrics pair compares final identity and counts; it does not retain per-tick state/action/decision sequences. The separate four-call synthetic native qualification proved those stronger identities only on its two small cases. Heap allocation counts and exclusive stage CPU remain unavailable. No speculative hotspot optimization was performed.

Prospective limits: exactly two calls, one child, 20 minutes, 64 MiB output, 10 GiB free floor. Completed in 398.8 seconds with 13,829,636 output bytes; no replacement/refund/retry.

Evidence: [manifest](../../runs/ach-1184/manifest.json), [ledger](../../runs/ach-1184/ledger.jsonl), [completion](../../runs/ach-1184/completion.json), [analysis and full bounded counters/slow steps](../../runs/ach-1184/analysis.json), [off metrics](../../runs/ach-1184/outputs/off/metrics.json), [on metrics](../../runs/ach-1184/outputs/on/metrics.json).
