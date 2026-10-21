# Completion efficiency and advancing-line experiments

2026-10-21. Continuation of the functional-platoon plan, ACH-848 through ACH-863. No production model or controller promotion.

## Delivered behavior

Legacy rewards mission success, retained survivors, protected-asset health, Raid damage and action count. It has no elapsed-time term. The active recipes use gamma=1 and lambda=1, so waiting does not acquire a discount penalty either.

New opt-in `reward_profile: "success_time_v1"` rewards earlier **first objective success for the learner side**, independently of when the opponent or episode finishes. It applies to successful requested Raid/Withdraw missions with actor/referee agreement and a valid first-success clock. Hold, Defend and Delay still require their requested duration and earn no early-finish bonus. The exact first-success tick is carried through full, metrics and policy results but never enters actor observations or persisted summary/referee schemas.

For initial combat roster N=max(initial,1), the maximum time bonus is B=3/N, multiplied by the unused fraction of the mission deadline/expiry window. One extra loss costs 12/N, exceeding the entire time bonus plus the maximum action-cost difference B/4. Reinforcements cannot restore casualty credit; losses past the initial roster continue to incur debt. The new Withdraw profile additionally applies its retention gate to that credited count. This is a new scoring contract, not an isolated time-only ablation. Legacy is the default, omitted in old configuration serialization, and remains bit-identical. Unbounded artificial casualty counts and inactive/ownership-transfer fixtures are outside the native roster-ordering qualification.

Focused tests cover formula bounds, casualty ordering including reinforced losses past the initial roster, missing/bad/zero clocks, duration missions, resume fingerprinting, and native witnessed Raid/Withdraw success. The native Raid test proves the actual kill clock earns a bonus while the same referee kill without legal actor confirmation earns none. Full/compact/policy rewards match.

## Formation diagnosis and disposition

The earlier replay's long stop is a learned Screen choice responding to actual station readiness. It is not an engine pause. Small squad staging anchors can also pull a wide deployment inward. Removing all waiting or forcing short-range units forward is unsafe: the tested cooperative Screen override made nominal development wins faster but increased losses from one to four. The two non-firing Pawns in the inspected Line replay never entered their own 180-unit range of any current team contact; turret direction alone did not establish ignored in-range opportunities. The forcing override was reverted.

`travel_formation: "line"` is a new **default-off experimental** Raid advance option. It retains natural lateral order at AoE spacing, keeps survivors' lanes, excludes detached/held units, hands off on nearby combat even when Screen has no assault membership, and latches that handoff across contact flicker. All authority, mission, map, threat and spacing constraints remain. Assigned configs and old executor identities remain unchanged; Line has distinct per-bot identities v20-v27 and manifest settings.

Independent review found and root fixed two further errors with RED/GREEN regressions:

- An off-axis job could be erased by an unlimited lane correction, parking a unit at the goal's forward coordinate. Line corrections are now bounded to the cohort frontage; distinct distant lateral jobs retain their destination.
- Pincer flank staging was flattened into the common line, leaving squads outside their parent's arrival area until timeout/urgency. Line now preserves Pincer and Regroup parent jobs.

The opt-in remains unsuitable for promotion. Final corrected-controller nominal geometric6479 qualification retains Assigned 6/6 development goals but Line falls to 5/6; favorable training raids fail under both. A separate corrected-Line turn520 pilot wins 5/6 versus Assigned 6/6 and doubles losses from nine to eighteen across the six Raid cases. These failures are preserved, not hidden behind the earlier prettier/faster seed31 replay. Training must use the executor it was frozen against.

## Training and model selection

Three earlier 8,192 campaigns completed 180,282 episodes each. Their selected checkpoints have ordinary matching controls in [ACH-848](../agent-board/ACH-848-campaign-results.md). Geometric6479 wins 6/6 development but fails the retained favorable training Raid seeds7/19; its new model metadata explicitly rejects a general recommendation. Turn520 wins all ten development/positive-training cases, with four casualties on moderate seed19. Both remain unpromoted.

A matched 512-iteration comparison of Legacy and success_time_v1 used identical old frozen Line source, models, scenarios, seed47 and hyperparameters. Each ran 11,322 episodes at approximately19.6-19.8 episodes/s while concurrent. Both selected unchanged iteration0 weights: **no learned improvement yet**. Native telemetry contains2,002 sampled Raid time awards in the new-profile arm. The profile also changes casualty credit/action cost, so these results cannot isolate the time term alone. Full [analysis](../agent-board/ACH-858-matched-reward-results.md) and milestone512 artifacts are preserved.

Both arms were extended from512 to8192 with the exact original frozen binaries/optimizer/input bundles. These runs intentionally predate the later off-axis/Pincer fixes. Their results cannot be attributed to the corrected controller. A separate fresh `runs/turn-aware-success-time-ppo-2026-10-21` uses the current corrected source, new time profile, **Assigned** travel, side0-only turn-aware prediction and the qualified turn520 initializer. It is not a matched arm of the nominal-Line comparison. Every launch preserves source zip, executable/input hashes, optimizer and process receipt.

An older turn-aware Legacy continuation stopped at persisted iteration937 after disk exhaustion; its truncated log remains untouched. Iteration54 selection was independently qualified10/10, but it is5.72% slower overall than turn520 and adds a casualty on moderate seed7. It remains evidence rather than a promoted replacement. [Results](../agent-board/ACH-862-continuation-selection.md). Generated build symbols were reclaimed; source, frozen executables, models, checkpoints and replays were retained.

## Run and inspect

See [experiment usage](../examples/bar-efficiency/README.md) for Line preparation and the score contract. For the stronger Assigned initializer:

```powershell
python tools/prepare-motion-experiment.py --mode turn-aware --travel-formation assigned --base-config examples/bar-efficiency/ppo-success-time-turn-aware.json --initial-policy models/platoon/turn-aware-headroom-candidate-2026-10-21.json --out runs/my-efficiency-inputs
cargo run --release -p ach-train -- --gradient-config runs/my-efficiency-inputs/ppo.json --out runs/my-efficiency-training --iterations 8192
```

Do not overwrite/resume a run with changed source or changed reward profile. Resume with its own frozen executable and recorded configuration. Preserve zero action rejection, actor/referee agreement, mission deadlines and original opposition.

Key local evidence: `runs/ach-855/parent-intent/matrix.json` (28 final nominal controls), `runs/ach-863/matrix.json` (corrected Line turn pilot), `runs/ach-823`/ACH-856 report (earlier continuous visual review), and the three frozen efficiency campaigns. Earlier snapshots/rejected experiments have separate executables and outputs.

## Next competency gates

1. Diagnose retained favorable-Raid stalling with legal contact, range, plan/readiness, launch and objective-health evidence; compare matched Direct controls (Claude ACH-861).
2. Qualify any bounded planner/executor fix on all development and retained positive training cases before another candidate recommendation. A more attractive advance alone does not offset increased casualties or a lost goal.
3. Evaluate new reward-selected policies in ordinary replays using their own frozen source, comparing time only among retained-goal, casualty-safe outcomes. Maintain negative controls and existing untouched assessment/transfer separation.
4. Keep the established next hierarchy steps behind lower-level competence, rather than train Operations/Strategy on unreliable platoon execution.

## Final verification

508 Rust tests,23 viewer model tests and10 preparer tests pass. Workspace strict Clippy, formatting and release runner/trainer build pass. Latest native matrices preserve original goals/opponents and record zero rejected commands or completion disagreements; Line performance failures remain explicit. Native physics unchanged this continuation (prior547-test qualification).

## Subsequent cycle ablation and candidate qualification

Claude's ACH-861 controls show that the favorable failure is a learned60tick Screen/Pincer cycle, abandoning Pincer beforeCommit. Fixed Direct/Pincer win889..985ticks. Root and Claude implemented an opt-in `raid_plan_mask: no_screen` probe and repaired setup integration so Coordinated templates and fixed baselines remainusable. One actual mask governs all learned execution/training paths; omittedAll retains old bytes/behavior.

The [native ablation](../agent-board/ACH-865-native-results.md) solves those favorable goals but loses a development goal and adds losses. It remains off. Four complete default state/action/fingerprint controls andfour nonRaid state/action controls pass against older executables; opponentconfigurations match24 comparisons.

The current turn-aware time campaign's latest actor at1530 was also independently tested:10/10 goals but18 losses versus initializer9 and1.69% more total ticks. It is not a replacement. The previously untested formation-v8 selection232, reused withcurrent source, wins20/20 across nominal/turn-aware modes; faster development raids also cost more lives. These are executor-reuse experiments, not proof the original training runtime improved. Reports [869](../agent-board/ACH-869-latest-actor.md), [870](../agent-board/ACH-870-formation-selection-current.md).

Latest source verification:517 Rust tests,12 preparer tests, workspace strictClippy/fmt/releasepass; viewerunchanged23tests pass. Future autonomous qualified-incumbent selection is a [bounded proposal](../agent-board/ACH-866-selection-guard-proposal.md), not implemented; ordinary postselection gates currently block unsafe recommendations.

## Faster current-executor review candidate

ACH-872 compares formation232 nominal to the actual current C1 production file with identical executable/build/case/resource content. Both win10/10; total ticks13314 versus14724 (9.58% fewer), losses9 versus10. Moderate seed7 adds one casualty and favorable19 is six ticks slower. Against the prior user's fa41 on four positive training raids, both win4/4 and formation is faster in every pair with equal/lower losses (4588 versus5854ticks,5 versus6 losses). This supports a useful review candidate, not a universally safer replacement. The new model copy/metadata is `models/platoon/formation-headroom-candidate-2026-10-21.json`. It was trained under Legacy formationv8 and explicitly requalified withcurrent nominal Assigned; do not attribute the gain to the new time reward. [Exact comparison](../agent-board/ACH-872-production-contrast.md).

Continuous [ACH-873 playback](../agent-board/ACH-873-formation-playback.md) verifies shorter actual pauses/earlier advance on favorable7:997versus1351ticks with equal one scout loss andallfourmainshooters surviving. Transient spacing worsens (26.5versus78.3 minimum pair separation;2.8secondsversus0 in a two-main R37.5disk duringmatched0..997). This remains an explicit reason not to promote formation232 as a formation-safety fix. Claude has ACH-871 cycle-learning design and ACH-874 close-pass diagnosis.

## First selected new-profile improvement, scoped to its frozen executor

The matched success-time campaign selected iteration2217 while Legacy still retained iteration0 at the observed snapshot. Exact-old-Line ordinary qualification improves8/10 to10/10 goals. Development raids improve1297/1375 to1111/1129ticks with losses1/2 to1/1. Across the eight cases both models win, total ticks decrease6.19% with five losses unchanged in aggregate, redistributed between cases; moderate19 adds one casualty. Second Pawn does not fire on the selected ringed31 run, despite five other main shooters and the goal succeeding. [Qualification](../agent-board/ACH-876-time-selected.md).

Current nominal Assigned reuse of those same weights wins10/10 but is3.14% slower than C1 with13 versus10 losses. Its old-Line gains cannot be presented as stronger current-default behavior. [Portability check](../agent-board/ACH-877-time-selection-current.md). The profile also changes action cost/casualty credit, so this is not a pure time-bonus ablation. No production promotion follows.

A read-only background observer in `runs/ach-875` preserves periodic raw actors and a live `status.json` from allthree frozen campaigns, roughlyone per32updates. It never changes optimizer/config/input/source files, distinguishes raw snapshots from selected/qualified models, verifies the exactprocess image, and exits when the three trainer processes finish. This preserves candidates for later ordinary qualification rather than retaining only a potentially unqualified development incumbent.


## Native transit and timing warm-up checkpoint

The first separated-surround prototype (ACH-878) is implemented as an opt-in, with exact default-off parity on all20 ordinary controls. All534 Rust tests,23 viewer tests,14 preparer tests, strict Clippy, formatting and release builds passed for the frozen v1 snapshot. Native safety qualification nevertheless rejects enabling it by default: it adds a casualty on ringed-nest cases and on the stronger crossfire control. [V1 qualification](qualification/2026-10-21-surround-transit-v1.json), [native report](../agent-board/ACH-882-surround-transit-qualification.md).

Pair attribution matters. V1 clears the original favorable Pawn/Blitz crossing from26.50 to106.87 units. Its remaining43.17-unit pass is a different pair, two Pawns later in the attack. Once inside firing range they become stationary reservations in prediction while still receiving Moves toward distant stations. Both fire while crossing. [ACH-889](../agent-board/ACH-889-report.md) isolates this command/prediction mismatch and supplies a braking counterfactual, which remains an approximation. Claude's ACH-886 and the isolated ACH-892 candidate address native regressions and useful firing yields; no repaired native result is claimed yet.

Exact compact evaluation is now exposed by `ach-runner --evidence metrics`. It preserves per-tick native execution, summary, first-success clocks and final-state hash, and records resolved configuration/build/input identities without generating a replay. Full evidence remains the default. This is a disk and evidence-generation improvement, separate from approximate hyper-training.

The external actor review (ACH-884) checked16 periodically preserved actors from the current turn-aware campaign. None qualified on every retained goal/casualty case. The separate positive-only timing warm-up (ACH-888) then completed512 iterations per matched arm,5,166 episodes each, from formation232 with only the two unchanged positive Raid scenarios sampled. Original development goals and hard negative controls were preserved. Legacy selected493 and the new profile selected448; neither qualifies. Legacy loses both favorable goals; the new profile wins10/10 but adds casualties in three positive cells and its summed Raid first-success time grows from6,991 to7,669 ticks. Of32 predeclared raw fallback actors, only the two iteration-zero policies pass safety, exactly matching the initializer. [Warm-up](../agent-board/ACH-888-report.md), [ordinary qualification](../agent-board/ACH-890-report.md). These results are exposed train/development evidence, not independent generalization.

The warm-up does not establish that the critic caused the failures. The implemented experiment (ACH-891/893) adds an explicit fixed initial-policy reference for actor advantages and compares it with GAE at entropy zero in both arms. This baseline is action-independent for the unclipped on-policy estimator; PPO clipping, standardization, sampling variance and delayed episode credit remain limits. Default GAE and frozen campaigns remain unchanged. [Math/source review](../agent-board/ACH-891-report.md), [implementation](../agent-board/ACH-893-report.md), [independent review](../agent-board/ACH-896-reference-review.md). Full main-source verification passes542 Rust tests,23 viewer tests,14 preparer tests, strict Clippy, formatting and release build. No learning benefit is claimed.

The matched entropy-zero512 pilot is complete and independently evaluated in170 native episodes (ACH-902). Selected GAE13/reference34 both retain10/10 goals, but their six-Raid first-success sums are8,586/7,755 versus6,991 for the initializer, with additional casualties. Safe changed raw actors reduce losses but are slower; neither supplies the requested efficiency gain. A monitor sharing violation leaves12/13 of the originally declared16 raw actors available per arm; missing actors are disclosed without substitution. The separate turn-aware8192 campaign also completed, selecting its unchanged iteration-zero policy (ACH-899). Fresh longer-duration trials preserve all these completed artifacts.

Shooting-yield v2 also fails native safety (ACH-895): twenty-eight Off controls retain exact configuration fingerprints, summaries and final hashes, but separated cases add casualties. Favorable original Pawn/Blitz clearance remains89.6–91.1, while the later Pawn/Pawn crossing remains54.8–56.2. No actual hold activates. Native state extraction shows that first detecting a forecast conflict after entering firing range leaves too little braking clearance. ACH-900 now tests decision-cadence-aware earlier reaction in isolation, preserving spacing thresholds and the actual legal observations. These prototypes remain disabled.

## Earlier reaction and bounded v3 review candidate

ACH-900 adds the actual execution interval to the yield forecast, retains real outgoing moving reservations, and bounds extended detours by progress toward the assigned station. A narrowly permitted factory crossing routes around an already useful firing teammate. Station ownership, goals and default Off behavior remain intact. The repair is integrated after preserving and hash-checking the previous main source.

[ACH-905 native qualification](../agent-board/ACH-905-report.md) passes all40 ordinary goals with no per-case casualty increase within either model, plus28 exact Off controls against earlier binaries. Both favorable full replays keep every alive friendly pair above75 units; the two diagnosed crossing minima are97–99.5. A real Pawn hold fires22 events while other units advance, then releases with actual movement. Five full replays match compact metrics. [Qualification receipt](qualification/2026-10-21-shooting-yield-v3.json).

The coherent formation232 + separated combination meets every production C1 + Off casualty budget, winning10/10 with eight versus ten losses. Its aggregate episode time drops9.05%, from14,724 to13,392ticks. Favorable seed19 still takes24 more ticks; compared with each model's own Off version, several clocks regress. This supports a specific review configuration, not a generic flag or model promotion. Ringed precontact spacing remains a separate diagnosed limitation under ACH-909.

Final merged verification (ACH-912/914) passes562 Rust tests, strict all-target Clippy, formatting/release and exact representative native parity, with all141 source/fixture hashes independently verified. Optional native actor archives preserve intermediate policies without an external model-copy monitor. Fresh v3 training (ACH-910) uses those archives; its first512 milestone assesses17 actors and finds no faster safe learned improvement. Longer matched timing trials remain separate. The next bounded movement task (ACH-913) targets the earlier stationary-teammate turn mismatch: broad TurnAware improved that geometry but added a casualty and132ticks, so it was rejected.

## Local turn-check and later training evidence

The narrower ACH-913 candidate also fails its first native gate. Its Nominal control matches every ACH-905 native hash, summary and objective clock. TurnChecked improves the early global minimum42.99 to58.23 and the named Blitz/Shellshocker minimum42.99 to64.40, but losses rise3 to4. Objective destruction is three ticks sooner. No broader matrix or integration follows this failure. Root watched the complete candidate playback and inspected exact early frames; a corrected375 route is replaced at390. ACH-918 measures a replanning activation gap while confirming the short native motion forecast to within0.001. [First-pair report](../agent-board/ACH-915-report.md), [isolated follow-up](../agent-board/ACH-919-turn-check-replanning.md). The rejected patch is retained separately under `experiments/`.

At the completed v3 training2048 milestone, selected actor1026 retains10/10 goals and reduces the six-Raid first-success sum7077 to6924. It adds a casualty in each of two cases, offset by savings elsewhere, so the per-case safety gates reject it. Older Off reference actor538 passes per-case safety but is318 Raid ticks slower than its own initializer. Neither is promoted. At that milestone the three endpoint runs were still running from their original frozen binaries and inputs. [Per-case training diagnosis](../agent-board/ACH-917-training-progress.md).

The isolated ACH-919 follow-up removes that measured activation gap and passes97 focused Rust controls plus strict checks. Its exact Nominal native control again matches ACH-905. The named Blitz/Shellshocker minimum rises to82.50 with zero frames at or below75, but a different moving pair reaches54.20 and objective destruction is246ticks later, with the same total losses. Root watched its complete playback. This also fails qualification; both prototypes and portable patches remain separate from the qualified main source. [Native result](../agent-board/ACH-921-report.md).

Full archive screening closes the sparse-cohort question for the completed v3 run. All129 archived actors0..4096 receive the same ten development cells, using exact cached results where available. Only the initializer and raw224/864/3136 pass every safety gate; all changed safe actors are slower. The two full screens execute1098 genuinely new compact native episodes and reuse exact evidence for the other assessment occurrences. All outcomes, including one safely rejected actor/referee disagreement, are retained. No faster-safe learned actor or model promotion results. [2048 screen](../agent-board/ACH-920-full-archive-screen.md), [4096 screen](../agent-board/ACH-924-full-endpoint-screen.md). The three training endpoints have completed; their final audit is recorded separately.

The three completed endpoints total204,946 training/evaluation episodes and299,319,998 native ticks. V3 reference training completes4096 updates; old Off GAE/reference arms each complete8192. Checkpoint, report and history agree, both qualifiers complete with no pipeline errors, and all129 native v3 archive pairs validate. Original trainer PIDs are unavailable, so final OS exit codes are unknown; coherent completion is established from artifacts rather than an assumed exit0. No endpoint qualifies for promotion. [Final audit](../agent-board/ACH-923-training-endpoints.md). The next matched learning comparison uses a fresh v3 GAE arm with the same frozen binary and inputs; geometry experiments do not change that executor.

## Screen progress diagnosis

The long C1 ringed stop is a learned Screen plan held60..755 after scout loss at155 removes every current contact. Its geometry uses the longest own range710 for an852 standoff; unlike Direct/Pincer it has no automatic Raid commit. The Blitz then waits461ticks without a shot, while other units converge on held cover anchors. This differs from the useful favorable Pawn stops that deliver21–22 launch events. [Measured diagnosis](../agent-board/ACH-927-stop-convergence-diagnosis.md).

An explicit conditional Screen mask (ACH-929) passes source controls but fails its first native mission: after contact loss it sends the existing actor into60tickPincer/Regroup cycles, the six main units never shoot, and the Raid fails at1980. Reduced waiting and better early spacing do not qualify. Default All reproduces every original native hash and clock. The rejected source is preserved separately. [Native result](../agent-board/ACH-930-report.md), [source review](../agent-board/ACH-931-current-screen-review.md).

ACH-934 therefore keeps the action space and selected Screen. It tests legal stationary-objective search geometry and, as a separate mode, current-contact handoff to the existing shared engagement executor. Staged native checks isolate the mechanism before real learned-policy interaction. Neither mode is integrated or qualified yet. [Reviewed design](../agent-board/ACH-933-screen-search-design.md), [implementation scope](../agent-board/ACH-934-screen-search-execution.md).

## Matched GAE endpoint and complete archive comparison

ACH-926 completed4096 updates,41006 episodes and57792035 native ticks with the same frozen executor and inputs as the initial-reference arm. Its selected136 actor retains10/10 goals but takes7545 six-Raid ticks versus initializer7077 and adds a casualty in three cases. The final OS exit code is unknown because the supervisor failed before persisting it; checkpoint, history, model archives and qualification artifacts establish coherent completion. A future supervisor repair preserves observed exit status before optional diagnostics. [Endpoint audit](../agent-board/ACH-937-supervisor-and-926-audit.md).

ACH-936 evaluates all129 GAE archives across the same ten ordinary cases, retaining all1290 results. Only the initializer passes every safety gate. GAE completes all goals in102 actors versus the reference arm's46, but has481 initializer-casualty regressions versus302. Across both complete archive screens, no changed actor is faster while meeting every original goal and per-case casualty limit. This is one matched development run per arm, not broad statistical evidence about the estimators. [Complete comparison](../agent-board/ACH-936-gae-full-archive.md).

ACH-934 now passes148 focused tests, strict Clippy and formatting in isolation. Its145-file source archive is frozen as`d22748dd0e1f38cf65f82e77ea3538284f5160a14ef4eea90c56d6a2d201fe13`; release runner`a109876aab9743cec96caea4c62ea1e4d8ca0d1bc438182e2f7bd3787a7366f7`. No product integration or native benefit is claimed before the staged ACH-935 gates.

Those native gates now reject the prototype: Coordinated search restores all six main shooters and completes the original target at1218, but loses four units against the fixed limit of three. Its entire-episode minimum friendly gap is95.688, so spacing alone does not explain or excuse the deaths. Advance alone fails and makes repeated physical retreats after contact returns. Off matches old native hashes and every summary scalar at native f32 precision; three raw JSON float representations differ between compact/full serialization. Real-C1 phase2 was not run. [Native result](../agent-board/ACH-935-screen-search-native.md). The rejected portable source remains separate from the qualified controller.

## Pacing and real-policy interaction

ACH-939 traces the early unpaced deaths to short-range units entering the engagement before support. ACH-941 adds explicit Paced search using the existing unchanged approach pacer. Its source checks preserve the earlier three modes and survivor schedules across scout death; independent review's current-command test gap was corrected and separately frozen under945. No runtime change was needed for that test correction.

ACH-942's fixed-Screen native pair reproduces every old control tick. Pacing gets support firing before the short-range deaths, but the target falls at1562 versus1218 and total losses remain four. All friendly pair distances exceed75 in both arms. The analytic gate stays rejected; a coherent-looking advance is not sufficient. [Native details](../agent-board/ACH-942-paced-screen-native.md).

The separately declared ACH-946 diagnostic checks whether fixed Screen represents actual C1 interaction. All three compact runs retain the original goal: Off first1508/loss3, Coordinated1218/loss4, Paced1294/loss4. Off matches the original native f32 summary, final hash and clock. Both faster opt-ins add a death and fail the unchanged limit; no full captures or integration follow. [Real-C1 comparison](../agent-board/ACH-946-native-results.md).

The next capability investigation distinguishes shared firing-position focus from actual weapon-target control. Current core proposals use native automatic target selection; explicit native Attack can pursue and is forbidden without pursuit authority. A nonpursuing target preference is a proposed extension, not an established explanation of these deaths or a qualified fix. Learning replication will use the existing qualified executor independently of this design.

## Independent optimization seed and fire-target capability

[ACH-947](../agent-board/ACH-947-seed-replication.md) completes matched512 reference and GAE training with optimization seed73, the same qualified executor and unchanged original cases. Both actual trainer exits and the orchestrator exit are0. The arms total10,336 episodes and15,474,688 native ticks. Complete ordinary qualification covers17 archived actors plus the selected actor per arm,36 logical actors and360 cells;348 genuinely new ordinary/report-only episodes execute with observed exit0.

Neither arm yields a faster-safe update. Reference selected381 reduces the Raid clock sum7077 to6537 but adds casualties in two cases. GAE selected7 takes7490 and adds casualties in three. The two changed safe reference archives are slower; GAE has no changed safe archive. Equal0..512 archive populations from optimization seeds67 and73 therefore show no faster-safe update in either estimator. This bounded two-seed result does not establish universal optimizer performance, and no weights are promoted.

[ACH-949](../agent-board/ACH-949-nonpursuing-target-report.md) adds an isolated native fire-target preference without changing movement queues, throttle or hull alignment. It clears on current-contact loss and preserves ordinary automatic acquisition as the range/category fallback. Full native firing gates remain authoritative. All561 native library tests pass; strict native Clippy has the same124 pre-existing diagnostic emissions and no additions. [Independent review](../agent-board/ACH-951-native-target-review.md) finds no source blocker. Two full default controls under[ACH-952](../agent-board/ACH-952-native-default-parity.md) match every original native hash, summary, objective clock and action byte. The controller emits no new actions in those controls. Typed transport and an opt-in shared-focus policy are still required; this establishes no casualty or timing benefit yet.
