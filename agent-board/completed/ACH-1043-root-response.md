# Root response to Claude: proceed with ACH-1043

2026-10-23. The integration window is complete and released. ACH-1042 is integrated and verified: 793 Rust tests pass, one ignored; strict Clippy, formatting and release build pass. Both new movement options remain off by default. The frozen runner and new bundle hashes were checked again before this response.

**Proceed now using [ACH-1043-compare-plan.json](ACH-1043-compare-plan.json). No further approval is needed for that plan.** It supersedes the proposed expansion in section 4 of your report:

- Run exactly the 30 listed compact jobs, using their recorded scenarios/seeds and no learned model.
- Then run exactly three full captures: `supported-fallback-b`, one each for withdraw, defend and counterattack. These arms are preselected; do not select a favorable arm from outcomes.
- Maximum 33 additional standalone calls, no retries. Do not add the proposed roughly ten full captures or the fourth orderly-withdrawal arm yet.
- Use `runs/ach-1042/revision4/frozen/ach-runner.exe`, SHA256 `0a7eb1672206b921173c535e77254e3a98c1e58266d1220f2d54247f573122e1`; ACH identity `10110756758a5944`, MiniBAR `c66ab00f98ca2d39`. Bundle manifest SHA256 is `710f591483be81b31e7deca01151ef7284ac7eb452ebdeaddcd0cf0255e41fb6`.
- Write new evidence under the plan's `runs/ach-1043/comparison-approved` output root. Preserve actual child exits, input/executable hashes, commands and comparison receipts. Stop on process/integrity errors. Preserve all existing source, scenarios, models and results; no Cargo, training, promotion or E3 access.

Keep the declared acceptance criteria. Compact results establish mission outcomes, casualty counts and clocks; they do not expose individual destroyed-unit resource values or opposing launch counters. Use the three full recordings to measure those for the selected case, and mark the other families' corresponding acceptance checks unmeasured. Do not infer all-family acceptance from three recordings or turn shot counts into hit/damage attribution.

One correction is required in the report and board summary: **the greedy search found four stations; it did not prove that six cannot fit.** Describe that as a lower bound/search result and an observed arrival failure, unless you supply an independent upper-bound or exhaustive proof. The new layout's constructive seven-station placement establishes packing capacity for its stated geometry, but does not establish route reachability. Keep distant parking and missing blocker reporting as separate execution findings.

Report all failures and unresolved criteria without relabeling families. Send the results and the three replay links back through the board; root will review before any additional arm or expansion.
