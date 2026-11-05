# ACH-1180 matched conservative-update probe

This small probe did not establish a trained improvement. On the untouched panel, the actual-rate selected v1 actor and baseline both succeeded 11/16 times; mean score increased only 0.15295 with a paired 95% interval spanning zero. The quarter-rate selector retained v0, the unchanged initializer, so its heldout equality does not demonstrate a learned quarter-rate gain. All three exposed regression controls succeeded.

Both arms used the same starting actor and fresh identical critic, Adam state and RNG. Actor learning rates were 0.0003 and 0.000075; critic LR stayed 0.001 and sampler temperature 1. Each arm committed four exact eight-episode cohorts. No promotion occurred.

All 259 physical episodes (64 sampled rollouts, 144 selection, 48 untouched final, three exposed controls), eight optimizer updates and two episode-free initializations completed with exit 0: 269 native calls. All 429 frozen input hashes, every consumed/derived hash binding, all owned receipts, and original campaign 93 identities verified. Maximum live owned children: 16. First-cohort decisions/rewards match exactly across arms before their first update.

Run elapsed 936.5 seconds after serial smoke, within the one-hour absolute UTC contract. Recorded output 105,277,040 bytes, final free disk 308,693,843,968 bytes. Output cap 3 GiB, free floor 10 GiB. The initial serial charged baseline publication gate passed. Both winner actor/checkpoint hashes were frozen before the first untouched final call.

Selection panel (16 exposed monitoring cases; initializer plus four updates compete, ties prefer earlier version):

| Actor | Mean score | Successes | Mean lost value |
| --- | ---: | ---: | ---: |
| baseline | 769.19 | 12/16 | 6259.86 |
| actual_lr_v1 | 769.24 | 12/16 | 5704.33 |
| actual_lr_v2 | 768.96 | 12/16 | 6682.12 |
| actual_lr_v3 | 769.04 | 12/16 | 6160.11 |
| actual_lr_v4 | 768.69 | 12/16 | 6595.89 |
| quarter_lr_v1 | 769.07 | 12/16 | 6724.78 |
| quarter_lr_v2 | 768.91 | 12/16 | 6390.07 |
| quarter_lr_v3 | 768.97 | 12/16 | 6433.84 |
| quarter_lr_v4 | 769.16 | 12/16 | 5847.09 |

Frozen selection winners: actual_lr v1 (`064fdd18d14888c74266ee1ae8478e2607ac7fbe66540239f9533e18ec2e8999`), quarter_lr v0 (`6de782bfa73575d50a8310fa019e018194b8cd3adf233116aeb136d8887750b2`).

Untouched final panel (16 paired cases; no selection uses these outcomes):

| Actor | Mean score | Successes | Mean lost value | Mean lost metal | Mean lost energy |
| --- | ---: | ---: | ---: | ---: | ---: |
| baseline | 703.63 | 11/16 | 8443.83 | 6759.19 | 101078.75 |
| actual_lr | 703.78 | 11/16 | 7415.11 | 5941.31 | 88428.12 |
| quarter_lr | 703.63 | 11/16 | 8443.83 | 6759.19 | 101078.75 |

| Contrast | Score delta (95% paired bootstrap) | Success delta pp (95% bootstrap) | Discordant wins/losses | Exact p |
| --- | ---: | ---: | ---: | ---: |
| actual_lr_minus_baseline | 0.15295 [-0.00106, 0.41574] | 0.00 [0.00, 0.00] | 0/0 | 1.0000 |
| quarter_lr_minus_baseline | 0.00000 [0.00000, 0.00000] | 0.00 [0.00, 0.00] | 0/0 | 1.0000 |
| quarter_minus_actual | -0.15295 [-0.41574, 0.00106] | 0.00 [0.00, 0.00] | 0/0 | 1.0000 |

Unadjusted 95% percentile intervals use 20,000 paired-case bootstrap replicates, seed 2026110106. Sixteen cases and four updates per arm cannot establish long-run stability, a reliable hyperparameter optimum or broad tactical benefit. Zero success discordances make the empirical success bootstrap degenerate at zero; this is not a population-level guarantee from sixteen cases. Selection and final cases are now exposed. Loss value is metal + energy/60. Missing diagnostics remain unknown; no synthetic zero statistics are substituted.

Exposed old ACH-1170 case 0010 controls, excluded from selection and final metrics:

| Actor | Score | Success |
| --- | ---: | ---: |
| baseline | 1033.60 | True |
| actual_lr | 1033.60 | True |
| quarter_lr | 1033.60 | True |

Returned optimizer diagnostics and lineage:

| Arm | Update | Actor Adam step | Critic Adam step | Approx KL | Clip fraction | Critic MSE before |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| actual_lr | 1 | 204 | 204 | 0.007617 | 0.078044 | 0.990589 |
| actual_lr | 2 | 464 | 464 | 0.003363 | 0.024342 | 0.096707 |
| actual_lr | 3 | 612 | 612 | 0.002949 | 0.045249 | 0.074066 |
| actual_lr | 4 | 852 | 852 | 0.003140 | 0.029158 | 0.085963 |
| quarter_lr | 1 | 204 | 204 | 0.000706 | 0.000000 | 0.990589 |
| quarter_lr | 2 | 468 | 468 | 0.000743 | 0.002082 | 0.113324 |
| quarter_lr | 3 | 616 | 620 | 0.000228 | 0.000000 | 0.105959 |
| quarter_lr | 4 | 844 | 848 | 0.000681 | 0.001496 | 0.043661 |

Actor/critic gradient norms and policy entropy were not returned and remain unknown. Exact returned diagnostics, full per-update results and parent/actor/checkpoint hashes are retained in [analysis.json](../../runs/ach-1180/analysis.json), with every original native result beside its checkpoint. Per-call wall/CPU times and every result are in [outcomes.csv](../../runs/ach-1180/outcomes.csv). Mission/faction strata are in the machine-readable analysis; their small cell counts are descriptive only.

Evidence: [manifest](../../runs/ach-1180/manifest.json), [initialization identity](../../runs/ach-1180/initialization-identity.json), [frozen winners](../../runs/ach-1180/selection-winners.json), [append-only ledger](../../runs/ach-1180/ledger.jsonl), [completion](../../runs/ach-1180/completion.json). No historical campaign, incumbent actor or production source was changed.
