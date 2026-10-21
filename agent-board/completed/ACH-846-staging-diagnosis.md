# ACH-846: learned Screen dwell on raid staging

## Finding

The long Screen interval in the seed 31 replay is a sequence of learned plan selections, not a 660-tick action mask or a forced Screen stage. At tick 198, the learned policy requests `screen`; it requests `direct` again at tick 858. The source mask locks the currently selected plan for only `MIN_PLAN_TICKS` (60 ticks), after which all four actions are enabled unless withdrawal, deadline/expiry, or protected-asset loss applies. This is an active Raid before its deadline, with no withdrawal or protected-asset lifecycle override in the interval. The runtime log's `requested: fixed plan` wording means the planner received the learned request; the manifest confirms side 0 uses `platoon_policy: learned`.

The replay only records plan event changes, so it does not expose the intermediate policy logits or every six-tick action choice. It establishes that the plan stayed Screen, but not the exact score margin or whether Screen was reselected at every eligible cadence. The available evidence supports learned plan choice as the cause of the long dwell; it does not establish why the model preferred Screen on each opportunity.

## Timeline and executor evidence

- Seed 31 selects Direct at tick 0, Screen at tick 60, Direct at 138, then Screen at 198 while the target is hidden. Direct returns at 858. The Screen plan's stage is `screen` from 198 until that change. The seed 43 default replay has the same early sequence and returns to Direct at 996.
- At tick 198, the Screen plan assigns one `screen` role and the remaining squads `cover_left` / `cover_right` (one role repeats for the fourth slot). The three retained squads have anchors around the objective at `(1568, 828)`, `(1648, 768)`, and `(1568, 708)`. At that moment, the per-unit combat-positioning record reports stations extending from `(1568,708)` through `(1664,876)`, with no travel waypoints. This is an assigned screen line around the objective, not a held pincer staging layout.
- The planner's Screen stage advances to Engaged only when an in-scope contact exists. With the raid target hidden and no in-scope contact, stage progression does not force a change. This explains why the stage remains Screen, but the stage rule does not force the selected plan to remain Screen.
- `action_mask` returns a single enabled plan only while `tick < plan_started + 60`; after that it returns all actions. Its other forced result is Regroup for withdrawal, expired/deadline orders, or loss of a protected asset. None matches the long interval in this raid.

## Direct-control comparison

For seed 31, the existing `turn-aware` fixed-Direct replay does not complete the raid by tick 1980 and leaves one unit alive (six losses). The `combined` fixed-Direct replay completes at tick 1693 but loses four units (three survive). The learned candidate completes around tick 1315 with six survivors and one loss in the turn-aware run; the default seed 31 replay completes at 1327 with the same loss count. Thus forcing Direct bypasses the long Screen interval, but the existing seed 31 evidence shows a substantial survival cost and inconsistent completion. It is not a safe replacement based on this sample.

## Source and evidence pointers

- `runs/ach-845/default/raid-ringed-nest-31/decisions.jsonl` and `runs/ach-845/default/raid-ringed-nest-43/decisions.jsonl`: learned plan transitions, mission/target visibility, per-unit stations, and role anchors.
- `runs/ach-845/default/raid-ringed-nest-31/manifest.json`: learned policy and model configuration; `summary.json`: 1327 ticks, success, six survivors, one loss.
- `runs/ach-845/experiments/turn-aware-raid-ringed-nest-31-direct/summary.json` and `...-candidate/summary.json`, plus `runs/ach-845/experiments/combined-raid-ringed-nest-31-direct/summary.json`: matched seed outcomes cited above.
- `crates/ach-core/src/platoon_policy.rs`: action mask and 43 legal policy features.
- `crates/ach-core/src/brains/platoon_plan.rs`: requested-plan precedence, 60-tick minimum dwell, Screen/cover role allocation, Screen stage advancement, and anchor selection.

## Trace result

The existing `policy_trace` flag was enabled on the exact seed 31 candidate replay. The traced run completed at tick 1327 with the same success, six survivors, and one loss. `actions.jsonl` and `referee.json` are byte-identical to the untraced replay, including all referee state hashes and views. The summary matches in every field except the `tiers.platoon` event count, which rises from 1775 to 1997 because tracing adds one policy event for each of the 222 learned decisions. This is an observability-only difference.

Between ticks 198 and 858, the policy evaluated 111 times. At tick 198 the mask allowed all four actions and the model selected Screen with logits `[Direct 1.853, Screen 2.144, Pincer 0.678, Regroup -1.322]`. The next nine evaluations, ticks 204–252, had the Screen-only mask from the 60-tick minimum dwell. From tick 258 onward the mask enabled all four actions. Screen was selected on all 100 eligible evaluations from 258 through 852; the only other eligible evaluation was tick 858, when Direct was selected. Thus forced masking accounts for nine decisions, while the model itself selected Screen on 101 of 102 legal-choice evaluations.

The direct-minus-screen comparison was close at the end: Screen led by 0.176 logits at tick 852, then Direct led by 0.093 at tick 858. During this interval, current contacts and known-contact fraction remained zero, so the Screen stage's “wait until an in-scope contact” transition condition did not advance it. The minimum-dwell mask had ended 600 ticks earlier. The long dwell therefore comes from repeated learned Screen choices, not a forced mask or stage transition.

At tick 858 the feature vector still describes the pre-update Screen plan: plan and stage age are both 660 ticks since Screen began at 198, while their normalized 300-tick inputs are saturated at 1.0. Only four inputs changed between ticks 852 and 858: objective-distance fraction and rally-distance fraction moved by about 0.000008 each, remaining-deadline fraction fell by 0.00303, and `mean_squad_quality` rose from 0.625 to 0.75. The runtime defines that quality input as the mean of squad execution reports from the preceding cycle; each report measures units settled within 8 map units of their issued stations, with blocked stations included in the denominator.

An offline one-feature counterfactual through the same candidate MLP shows that quality alone flips the model's action preference in both directions. At tick 852, replacing quality 0.625 with 0.75 changes the logits from Screen-leading `[2.644, 2.820]` to Direct-leading `[2.827, 2.737]`. At tick 858, restoring quality to 0.625 changes Direct-leading `[2.828, 2.735]` to Screen-leading `[2.646, 2.818]`. Restoring each of the other three changed features individually at tick 858 leaves Direct as the argmax. This isolates the feature behind the model's logit crossover at these two observed inputs; it does not establish that changing executor behavior or squad quality in a new episode would cause the same outcome.

The complete trace statistics, hashes, checkpoint logits, feature deltas, counterfactuals, and event-count caveat are in [trace-summary.json](../../runs/ach-846/trace-summary.json). No gameplay tuning direction is supported by this single-seed trace. A bounded follow-up, if needed, is an analysis-only sweep of `mean_squad_quality` on the two recorded feature vectors to locate the model's Direct/Screen decision threshold; it needs no new episode and makes no claim about match outcomes.
