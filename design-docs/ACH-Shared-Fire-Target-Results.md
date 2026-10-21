# Independent fire targets and shared-focus experiment

ACH can now request a weapon target without changing a unit's movement orders. The native capability, typed command, independent scheduler channel, contact-loss clearing and late-feedback handling are implemented. Normal execution stays unchanged with the option omitted.

The first shared-focus policy is **experimental and fails the original ringed-nest casualty gates**. It should not replace the qualified formation232 + separated configuration. No model or default has been promoted.

## What the option does

On the chosen side's entry in `bots`, set:

```json
"shared_fire_target": "current_combat_focus"
```

That side must use a nonlegacy platoon policy and `combat_execution: "coordinated"`; neither side may use Synchronized execution. Existing runner/model arguments still apply. Omission and explicit `"off"` preserve the previous configuration identity.

The policy follows the platoon's current combat focus. Each active engagement member must individually have a current contact within its own conservative range. Stationary firing members can participate; approach-held units and profiles with restricted firing arcs are excluded in this first version. Screen/Regroup/Withdraw intents stay outside the engagement cohort. Scope exit clears the preference with current command authority.

Set/Clear is independent of Move/Cancel. Repeated aiming requests do not reissue movement. The native engine still applies all firing gates: an accepted preference does not prove a launch, hit or useful damage. Range/category fallback exists; fallback from every turret, reload or obstruction failure is not promised. Full BAR compatibility remains unverified.

## Verification and outcomes

Native capability verification passes561 library tests, including14 new capability/control checks. Strict native Clippy has the same124 pre-existing diagnostics and no additions. The merged ACH implementation passes603 workspace tests plus the separately run inspector test,23 viewer tests, strict workspace Clippy, formatting and release build. Independent source reviews found no blockers.

Two controlled native probes establish that two shooters damage a shared objective instead of a nearer decoy, and that selecting the same sole target preserves every recorded pose, health and launch frame. These are illustrative fixtures, not BAR combat qualification.

Original-case full playback results:

| Model/case | Off objective tick / losses | Shared focus objective tick / losses |
| --- | --- | --- |
| C1 ringed nest43 |1508 /3 |1638 /4 |
| formation232 favorable7 |1014 /1 |1002 /1 |

Both Off controls reproduce every old native hash, complete summary, objective clock, action byte and primary decision record. Every original friendly unit launches in both arms. The additional Blitz death occurs at1573, after the Off episode has already ended; the evidence does not establish its survival beyond the Off horizon.

The complete ten-case initializer check rejects shared focus for training: both ringed seeds lose4 versus initializer2 and production3. The other eight cases meet their casualty budgets. All20 new episodes exit0 with original goals, actor agreement and zero rejects. All ten Off controls exactly match the earlier initializer's summaries, clocks and final hashes.

## Next causal steps

The firing timeline is consistent with combat focus diverting units from a reachable raid objective. At1320 two Pawns can reach both the enemy Warrior and the lab, while shared focus requests the Warrior; the lab has126.1 HP Off versus453.8 On at1500. This supports a bounded mission-target-priority probe; it does not attribute individual shots to targets. Movement, masks, unit stats and original casualty/time gates must remain fixed.

Separately, Claude's learning review found that earlier gradient campaigns never trained the ringed family whose competence they were expected to retain. A declared coverage experiment on the qualified executor will test that hypothesis. Shared focus is excluded from that training. Same-family rehearsal is development evidence, not independent transfer qualification.

Evidence: [native capability](../agent-board/ACH-949-nonpursuing-target-report.md), [typed transport](../agent-board/ACH-953-fire-target-transport-report.md), [runtime](../agent-board/ACH-959-shared-focus-runtime-report.md), [source review](../agent-board/ACH-962-shared-focus-source-review.md), [full interaction](../agent-board/ACH-963-shared-focus-native.md), [regression diagnosis](../agent-board/ACH-964-shared-focus-regression.md), [training readiness](../agent-board/ACH-965-shared-focus-training-readiness.md), [learning review](../agent-board/ACH-901-report.md). Frozen release/source receipts are under `runs/ach-961`; full playbacks under `runs/ach-963/full`.
