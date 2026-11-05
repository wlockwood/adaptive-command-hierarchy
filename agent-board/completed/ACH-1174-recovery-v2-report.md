# ACH-1174 recovery-v2 paired evaluation

No fresh improvement over the starting actor was established. Selected pipeline v9 averaged 720.77 versus 736.16, with 45 versus 46 successes; its paired score interval spans losses and gains. The other trained candidates also had lower point estimates. This validates the comparison workflow and reproduces a known regression; it does not qualify promotion.

The independently authorized recovery contract produced 260/260 valid durable results. All four actors have 64/64 fresh cases in common.

Original seed-2026110101 contract was stopped after a coordinator output-parent omission: 260 attempts charged, 256 durable owned receipts, exit-code counts {'2': 124, '0': 132}, and four calls without terminal receipts/results. No refund, retry, replacement or silent exclusion occurred. Original evidence remains in its own directory; its partial outcomes were not used to choose this recovery's actors or distribution.

Recovery-v2 was a separate prospective authorization: seed 2026110102, all 64 fresh seeds disjoint from the original, same frozen generator/catalog/distribution and actors. Missing-parent and existing-output negative tests passed before native; independent dry-check verified all 260 requests and resolved paths. The first planned call was charged and run serially, and its successful publication/schema/hash validation was sent to root before parallel dispatch. No optimizer, capture or promotion occurred.

All 414 immutable hashes, 260 owned terminal receipts and every successful result policy/scenario/map/catalog binding verified. Manifest SHA256 `623b74f46923a70b35d2e7bf344ee55d84e8c52e0b11696ea1248c295f1d2179`. Original campaign inputs remained unchanged. Exact UTC deadline and monotonic duration are preserved; execution-host calendar date differs from the user's local date.

Stop: `all_calls_complete`; parallel-stage elapsed 392.3 seconds plus serial smoke and preregistration gap, all within the manifest absolute 90-minute UTC window. Output 18,623,018 bytes; final free disk 309,001,494,528 bytes. Maximum 16 children, 3 GiB output and 10 GiB free floor applied.

Fresh actor coverage: {'starting': 64, 'selected_pipeline_v9': 64, 'best_batch_v24': 64, 'late_pipeline_v142': 64}. Every primary comparison below uses the common 64 cases. Exposed old-case controls are excluded.

| Actor | Paired n | Mean score | Successes | Mean lost value | Mean lost units | Mean native ticks |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| starting | 64 | 736.16 | 46 | 7665.30 | 20.31 | 5416.06 |
| selected_pipeline_v9 | 64 | 720.77 | 45 | 7543.07 | 19.59 | 5560.52 |
| best_batch_v24 | 64 | 672.81 | 42 | 8204.31 | 21.25 | 5738.23 |
| late_pipeline_v142 | 64 | 671.57 | 42 | 6440.02 | 16.61 | 5628.22 |

| Actor | Mean lost metal | Mean lost energy | Mean child wall seconds | Mean child CPU seconds |
| --- | ---: | ---: | ---: | ---: |
| starting | 6142.86 | 91346.25 | 15.64 | 15.02 |
| selected_pipeline_v9 | 6046.64 | 89785.62 | 14.78 | 14.18 |
| best_batch_v24 | 6572.66 | 97899.06 | 16.50 | 15.89 |
| late_pipeline_v142 | 5160.59 | 76765.31 | 14.95 | 14.33 |

Loss value is lost metal + lost energy / 60. Native ticks are simulator ticks; real child wall/CPU seconds remain in terminal receipts. Missing fields remain unknown.

| Candidate minus starting | Score delta (95% paired bootstrap) | Success delta percentage points (95% bootstrap) | Win/loss discordance | Exact two-sided p | Lost-value delta |
| --- | ---: | ---: | ---: | ---: | ---: |
| selected_pipeline_v9 | -15.39 [-77.99, 33.01] | -1.56 [-7.81, 3.12] | 1/2 | 1.0000 | -122.23 |
| best_batch_v24 | -63.35 [-143.06, 1.77] | -6.25 [-14.06, 0.00] | 1/5 | 0.2188 | 539.01 |
| late_pipeline_v142 | -64.59 [-192.07, 62.84] | -6.25 [-18.75, 6.25] | 6/10 | 0.4545 | -1225.28 |

Bootstrap resamples paired cases 20,000 times with seed 2026110103. Intervals are unadjusted exploratory intervals, conditional on these generated cases. Tiny strata and shared generator structure limit interpretation; missing cases are not imputed. Exact discordance tests condition on discordant outcomes and do not repair missing coverage.

Strata on the same common subset:

| Stratum | n | Starting score/success | Pipeline v9 | Batch v24 | Pipeline v142 |
| --- | ---: | ---: | ---: | ---: | ---: |
| mission: defend | 32 | 1019.26 / 32 | 1019.41 / 32 | 1019.24 / 32 | 955.17 / 30 |
| mission: raid | 32 | 453.05 / 14 | 422.12 / 13 | 326.37 / 10 | 387.97 / 12 |
| faction: armada | 25 | 738.50 / 18 | 699.05 / 17 | 616.84 / 15 | 696.04 / 17 |
| faction: cortex | 21 | 633.60 / 13 | 632.90 / 13 | 584.88 / 12 | 632.93 / 13 |
| faction: legion | 18 | 852.57 / 15 | 853.44 / 15 | 853.12 / 15 | 682.66 / 12 |
| army_size: 1 | 14 | 513.97 / 7 | 515.26 / 7 | 514.92 / 7 | 585.42 / 8 |
| army_size: 17-64 | 12 | 850.82 / 10 | 936.09 / 11 | 680.44 / 8 | 764.26 / 9 |
| army_size: 2-4 | 13 | 866.94 / 11 | 866.07 / 11 | 866.05 / 11 | 708.70 / 9 |
| army_size: 5-16 | 13 | 867.22 / 11 | 788.61 / 10 | 866.86 / 11 | 866.34 / 11 |
| army_size: 65-256 | 12 | 597.05 / 7 | 514.29 / 6 | 429.80 / 5 | 428.14 / 5 |
| terrain: choke | 15 | 750.62 / 11 | 819.15 / 12 | 820.13 / 12 | 751.35 / 11 |
| terrain: flat | 21 | 780.23 / 16 | 780.95 / 16 | 683.41 / 14 | 584.07 / 12 |
| terrain: ridge | 28 | 695.36 / 19 | 622.92 / 17 | 585.93 / 16 | 694.45 / 19 |
| value_regime: advantage | 7 | 1021.80 / 7 | 1021.79 / 7 | 1021.79 / 7 | 876.67 / 6 |
| value_regime: disadvantage | 8 | 893.45 / 7 | 765.39 / 6 | 764.69 / 6 | 764.22 / 6 |
| value_regime: parity | 49 | 669.67 / 32 | 670.48 / 32 | 607.95 / 29 | 627.14 / 30 |

Exposed ACH-1170 case 0010 controls (excluded from all fresh comparisons):

| Actor | Score | Success | Lost value |
| --- | ---: | ---: | ---: |
| starting | 1033.60 | True | 0.00 |
| selected_pipeline_v9 | 4.59 | False | 223.33 |
| best_batch_v24 | 4.69 | False | 223.33 |
| late_pipeline_v142 | 17.47 | False | 223.33 |

Replay candidates are listed in [analysis.json](../../runs/ach-1174/recovery-v2/analysis.json); they include three largest positive and negative score differences per candidate on the observed common subset. No captures were run. A separate contract is required for any native replay or optimizer work.

Evidence: [manifest](../../runs/ach-1174/recovery-v2/manifest.json), [append-only attempt and receipt ledger](../../runs/ach-1174/recovery-v2/ledger.jsonl), [completion](../../runs/ach-1174/recovery-v2/completion.json), [all 260 planned outcomes](../../runs/ach-1174/recovery-v2/outcomes.csv), [machine-readable analysis and failures](../../runs/ach-1174/recovery-v2/analysis.json).

Any optimizer mini-training requires a separate independently frozen prospective contract chosen with root. Preserve actor and optimizer lineage; do not tune on this now-exposed validation panel. No actor promotion is authorized by this report.
