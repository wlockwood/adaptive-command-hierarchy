# ACH-1033: Bind all retained competence during learning

Status: COMPLETE / NO EXTENSION. Owner: Codex; no helper episode execution.

ACH-1030 adaptive seed 127 adds two successful combat-seed cases in one new Raid geometry, preserves all 40 historical successes and every individual casualty limit, and beats its fixed-center seed's goal count. Seed 131's external regressions show that the 12 internal guards are incomplete. This is partial competence headroom, not complete mission coverage or final evaluation.

Freeze a new comparison from the retained seed-127 v2 bootstrap. Include all 28 new cases and all 40 consumed historical cells directly in optimization: 68 cells per proposal. Keep the original mission, physical data, exact combat seeds and default executor; scout integration is a separate intervention and is disabled here. Enable the reference-preserving gate, dense equal-key tie-break and the same `[1, .1, .01, .001]` proposal ladder. The new reference is the retained bootstrap, so its existing wins and its lower individual casualty counts are binding.

Declare adaptive versus fixed-center arms, optimizer seeds 127 and 131, population 16, four workers each and 32 generations. Each arm has 68 reference episodes plus 512 × 68 candidate episodes; total 139,536 episodes across four arms. All four final incumbents and failed cases must be reported. No E3 files or outcomes are used. No production policy is promoted.

Reassess at generation 32. A useful extended competence campaign needs retained successes/losses and further mission progress beyond the fixed-center comparison. Tiny equal-key reward changes alone do not justify indefinite training; the campaign controller's patience now tracks strict constraint progress at completed chunk boundaries. Full current-case feasibility and fixed-choice final evaluation remain separate production gates.

All four arms completed generation 32 with owned child exits zero: 139,536 total episodes, including exactly 68 reference episodes per arm. Every incumbent retains reference casualties and qualified cases, but all four still have the original 16 unresolved cases. Adaptive and null arms make equal-key reward progress without another mission success. No extension, E3 execution or promotion. The preserved 12/28 bootstrap remains the useful retained result; a day-scale copy of this recipe is not justified. [Machine summary](../../design-docs/experiments/ach-1019/full-retention-result-summary.json).

## Tracking summary (2026-10-24)

Status: COMPLETE / NO EXTENSION. Owner: Codex.

[Full-retention learning](ACH-1033-full-retention-learning.md); four-arm 32-generation comparison on all 68 exposed cells from retained bootstrap, no E3.
