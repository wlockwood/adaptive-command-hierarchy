# Feasible-center perturbation search

Status: ACTIVE, Codex search helper. Add an opt-in adaptive/fixed-center antithetic perturbation search with named parameter scales, exact resume, per-case hard constraints and truthful infeasible-bootstrap artifacts. Preserve old ES behavior and default serialization. Reconstruct model candidates from their validated schema/template rather than always making v1. Root coordinates builds and pilot execution. See [readiness contract](ACH-1019-extended-training-readiness.md).

Follow-up opt-in refinement: pair_scale_multipliers is an ordered positive finite list, omitted when absent. A global antithetic pair index cycles through its factors, scaling the existing noise without extra RNG draws/evaluations or state. The planned probe [1, 0.3, 0.1, 0.03] gives two pairs per resolution at population 16. Broad exploration is reduced, so both adaptive and fixed-center arms must use the same schedule and budget. Defaults retain their original arithmetic. This is a declared proposal-size experiment, not evidence that a longer campaign will work; require safety-key improvement and reassess after 32 generations.

## Tracking summary (2026-10-24)

Status: IMPLEMENTED / TESTED. Owner: Codex search helper.

[Feasible search](ACH-1021-feasible-search.md); adaptive/null arms, named parameter scales, hard per-case gates, honest bootstrap state.
