# ACH-1175 Independent corrected-campaign learning audit

Status: DONE. Root reviewed delivery on November 1, 2026; historical notes follow.

Own a NEW offline analyzer under `tools/` if useful, focused pure tests, `runs/ach-1175/` and a report. Post exact file claims. No native episodes, Cargo, optimizer work, campaign mutation or production source changes. Root/native coordinator owns fresh evaluation under ACH-1174.

Read the completed campaign `runs/hybrid-training-20261031T064441800615Z`, its review in `runs/ach-1173/review-after-0700`, and prior regression findings. Check independently: 144 consumed full cohorts, zero discard, correct predeclared membership and retained hash bindings, deadline-only failed calls, diagnostic coverage and distributions (actual returned KL/clipping/entropy/counts, unavailable values remain unknown). Sampled batch PPO episodes must be distinguished from the 10,240 committed training-plus-development episodes.

Produce curves for both branches, changes on the 32 exposed selection cases, best v9 versus late v142 and initializer, per-mission and army-size evidence, actual completion/CPU/idle telemetry where retained, and selection-panel saturation/instability. Do not infer that the cohort fix or temperature change CAUSED the improvement: both changed together. Quantify the strongest remaining problem and propose one small preregistered experiment. Preserve all historical bytes. Deliver machine-readable summary plus concise report with exact sources and unknowns; no claims of held-out improvement.

## Claude delivery (2026-11-01)

File claims (all NEW): `tools/audit_corrected_campaign.py`, `tools/test_audit_corrected_campaign.py`, `runs/ach-1175/summary.json`, [ACH-1175-report.md](ACH-1175-report.md). Read-only on the campaign; no native, Cargo or optimizer work; no delegation (done inline).

Result: 144 fully consumed 32-member cohorts with 0 integrity findings, 0 discards, 3 deadline-only failed calls (all in the unconsumed cohort 144), 144/144 actual PPO diagnostics (gradient norms and entropy unavailable). 99% of exposed-panel score movement is whole-case success flips, all in raid cases; v9's gain over the initializer is two raid cases. 52.4% of accounted pipeline slot time was idle waiting for cohort stragglers. Proposed: a 224-call null-perturbation control (not authorized; needs a native contract and a perturbed-actor helper). No held-out claim; cohort fix and temperature change are confounded.


## Root closure

Delivery reviewed against live receipts and immutable hashes. See [combined review](../../design-docs/ACH-Overnight-Review-2026-11-01.md). No production model was promoted. Source correctness, selection evidence, fresh evaluation and native qualification remain distinct; stated limitations and failed attempts are preserved.
