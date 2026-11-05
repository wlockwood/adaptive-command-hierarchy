# ACH-1178 Competence-preservation experiment design

Status: DONE. Root reviewed delivery on November 2, 2026; historical notes follow.

Design only: own this page and a NEW concise proposal/analysis, not optimizer/scheduler source. No native calls/Cargo/updates or historical mutations. Coordinate findings with ACH-1175; ACH-1174 owns fresh evaluation and native calls.

Observed exposed-panel sequence: initializer 737.671528, best pipeline v9 801.485342, late fully evaluated v142 672.894442. Cohort completion bias is corrected, temperature changed from 4 to 1, but advancing learner competence remains unstable. Compare the smallest useful controls: fresh-batch acceptance with whole optimizer rollback, actor-only incumbent selection with unchanged raw learner, conservative update/decision weighting controls. Explain on-policy compatibility, Adam/critic/RNG state, stale experiences, validation leakage and budget cost. Do not assert a mathematical PPO bug without proof.

Propose one frozen mini-experiment with matched seeds/cases/initial state and a bounded episode/update/evaluation budget, clear failure/acceptance, separate selection and unexposed final evaluation, and no automatic promotion. Root will choose/authorize an experiment contract after fresh evaluation. Do not make an exposed-panel gate a production default or introduce a second controller by implication. Deliver a testable recommendation that fits remaining work hours.

## Claude delivery (2026-11-01)

Owned only this page and the NEW [ACH-1178-proposal.md](ACH-1178-proposal.md); no source, native, Cargo or history change; done inline. Reads ACH-1175 and the ACH-1174 recovery-v2 and ACH-1180 pages.

Finding that changes the framing: fresh-case deltas versus the start (v9 -15 [-78, +33], v24 -63 [-143, +2], v142 -65 [-192, +63]) are not distinguishable from zero, so "competence loss" is not yet established on fresh data; only the one exposed regression control (case 0010) fails consistently. Per-update KL and clipping are unremarkable. Compared whole-optimizer-rollback acceptance, actor-only incumbent selection, and conservative update weighting on on-policy compatibility, Adam/critic/RNG state, stale experience, leakage and cost. ACH-1180 already tests the conservative arm. Recommended: acceptance-with-rollback versus raw continuation, matched seeds and initial state, 6 updates per arm, 24 new acceptance cases per update, 64 untouched final cases, at most 960 episodes and 12 updates, frozen rule (reject if child loses 2 or more net successes), informative only on a stated threshold. Root chooses and registers any contract; nothing is authorized here.


## Root reviewed disposition

Scoped delivery accepted. Design only completed; no rollback experiment was authorized or run. Root prioritized the measured case-credit ambiguity and1190/1191 work before this larger proposal. The proposal remains historical future work, not a pending execution order. See the combined overnight review and parent1179 for remaining real-pilot/accounting gates. No default/model promotion.


## Root closure

Delivery reviewed against live receipts and immutable hashes. See [combined review](../../design-docs/ACH-Overnight-Review-2026-11-01.md). No production model was promoted. Source correctness, selection evidence, fresh evaluation and native qualification remain distinct; stated limitations and failed attempts are preserved.
