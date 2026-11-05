# Defense attack ladders

User approved the design with “Do it” on October 27, 2026.

Goal: measure completed-defense mission capacity using progressively more expensive independent attacks, alongside existing economic fitness.

Approach: reuse the frozen native evaluator and preregistered `NativeRunner`. A separate standard-library Python driver runs a finite, ascending ladder of repeated composition packets. Default packets are a Pawn, a Stumpy, an artillery vehicle, and a Pawn/Rocketeer pair. Every attempt starts a new native process with the original structures, health, banks and weapon state. No state or surviving attackers carry over. This implements independent waves; continuous repair-supported endurance is deferred.

A fixed complete ladder was chosen over early stopping or bisection: combat need not be monotonic, and the user requested the response curve. Default packet counts are 1, 2, 4, 8; CLI overrides are explicit. Costs report metal, energy and build work separately plus the existing explicit energy conversion. Spawn slots follow the original case's approach, using its original first row and additional rows behind it; no movement-mask or placement correction is hidden. Native rejects illegal spawns. Each force/seed gets one shared no-defense control, compared with every selected template.

Mission success requires all requested extractors alive or zero region entries. A capacity success also requires a qualified control that fails the mission, preventing natural inaccessibility from earning capacity. Unknown, unqualified, unchallenged and rejected outcomes are distinct. Each force must pass every requested seed to count as resisted; any qualified failed seed establishes an observed break. Report largest resisted and cheapest observed breaking force, per-seed outcomes, observed nonmonotonicity, uncertainty and finite-horizon limits. Never infer results at untested costs or collapse compositions/terrain into a universal threshold.

Files: new `tools/defense_template_ladders.py`, `tools/test_defense_template_ladders.py`, `tools/evaluate-defense-ladders.py`; update the defense experiment guide and ACH-1130 task page. No native/simulator source changes, dependencies, model promotion or commits. Work in place to retain the approved, uncommitted evaluator dependencies in this shared checkout; preserve concurrent edits and frozen runs.

- [x] Test force generation, costs, mission outcomes and honest capacity summaries; observe RED, implement, observe GREEN.
- [x] Test and implement bounded orchestration, paired controls, fresh inputs, frozen hashes, unsafe input rejection and CLI.
- [x] Run focused regression suite, bounded native study on both preferred maps, fresh review and scoped checks; document measured results and remaining limits.

Review focus: too-small or reordered ladders; invalid/overlapping spawns; missing or unqualified native output; unchallenged controls; mixed seeds and nonmonotonic results. Test these before reporting capacity. Finite horizons give observed resistance, not proof against indefinite siege. Long-range units may require better attacker tactics; those results retain the existing policy identity.

Execution record: baseline 41 focused Python tests passed. Seven new contract tests failed for the absent module, then passed after implementation. Independent reviewer identified four issues: lost qualified failures when controls fail, malformed native output crashes, snapshot read races, and derived numeric overflows. Reproduced each with failing regression checks; all ten ladder tests pass after fixes. Ruling: qualified defense failures retain capacity evidence without controls, while economic fitness remains unavailable; only resistance requires a challenged control. This is a more accurate reading of the original mission-capacity requirement. Validated input bytes are retained and written unchanged into the run snapshot. V1 native studies/source copies are preserved; current-code refinement uses fresh outputs.

Final validation: 51 focused Python tests pass; fixture regeneration matches; eight native studies total 780 preregistered attempts. Audit verified 5,524 artifact hashes, all input hashes and single-use claims, 780 full-health initial states and 36 exact repeated final-state hashes. Results and limits: [attack capacity report](ACH-Defense-Attack-Ladders-Results.md). All work stayed within the approved concern and no commits or simulator writes were made.
