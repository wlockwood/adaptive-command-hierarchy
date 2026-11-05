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

## Mission-target-priority continuation

The separate diagnostic option `"shared_fire_target": "mission_target_first"` keeps the same combat-focus eligibility, cadence and movement. After a shooter qualifies, it prefers the exact active Raid Destroy objective only if that objective is current, in-region and individually within conservative range; otherwise it requests the existing combat focus. This does not add shooters or change other mission kinds. Off and CurrentCombatFocus command and metadata digests remain exact.

On the original C1 ringed43 capture, this destroys the lab at1414 with2 losses (episode ends1417), versus Off1508/3 and CurrentCombatFocus1638/4. All original friendly units launch. Both control captures reproduce every earlier native hash, summary, clock, raw action and primary decision. The ordered lab receives more preference requests and has less health at the predeclared comparison ticks; telemetry does not identify the target of each actual projectile.

The complete40-cell comparison uses both unchanged models, ten original cases, and Off/mission priority:

| Model | Original safety limits with mission priority | Six Raid first-success sum, Off → priority | Whole-episode sum, Off → priority |
| --- | --- | --- | --- |
| formation232 |10/10 pass; both initializer and production casualty caps |7077 →7040 |13392 →13350 |
| C1 |Rejected: favorable7 loses2 versus cap1 |8501 →8397 |14820 →14718 |

The formation232 timing gain is0.52%, with both favorable raids18 ticks slower. C1's faster sum cannot offset its extra casualty. All20 Off controls match their original summaries, objective clocks, final native hashes and normalized configurations exactly. These are exposed development regressions, not transfer evidence. The option remains explicit, defaults stay Off, and ACH-966 training used the earlier qualified executor without it.

Evidence: [source and checks](../agent-board/completed/ACH-967-mission-target-priority.md), [independent review](../agent-board/completed/ACH-969-mission-target-source-review.md), [three matched captures](../agent-board/completed/ACH-968-mission-target-native.md), and [complete ordinary comparison](../agent-board/completed/ACH-971-mission-target-matrix.md). The new full playback is `runs/ach-968/full/C1-ringed43-mission_target_first/replay.html`.

## Next causal steps

The firing timeline and priority ablation support combat-focus diversion as a useful diagnosis in the inspected ringed case, but C1's favorable regression prevents a general recommendation. Retain both failures and per-case limits before further execution or learning changes. Movement, masks, unit stats and original casualty/time gates remain fixed.

Separately, Claude's review found that earlier gradient campaigns never trained the ringed family whose competence they were expected to retain. The [declared coverage study](../agent-board/completed/ACH-972-training-outcome-report.md) completed49,254 episodes and all1328 logical qualification cells on the qualified executor with shared targeting Off. Neither arm produced a safe changed raw actor; both selected actors fail a casualty gate. Familiar-family exposure alone did not solve the problem. A consistent lower-temperature exploration test follows; same-family rehearsal remains development evidence, not transfer qualification.

Evidence: [native capability](../agent-board/completed/ACH-949-nonpursuing-target-report.md), [typed transport](../agent-board/completed/ACH-953-fire-target-transport-report.md), [runtime](../agent-board/completed/ACH-959-shared-focus-runtime-report.md), [source review](../agent-board/completed/ACH-962-shared-focus-source-review.md), [full interaction](../agent-board/completed/ACH-963-shared-focus-native.md), [regression diagnosis](../agent-board/completed/ACH-964-shared-focus-regression.md), [training readiness](../agent-board/completed/ACH-965-shared-focus-training-readiness.md), [learning review](../agent-board/completed/ACH-901-report.md). Frozen release/source receipts are under `runs/ach-961`; full playbacks under `runs/ach-963/full`.
