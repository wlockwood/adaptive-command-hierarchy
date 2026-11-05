# ACH-870: formation-v8 selection in the current executor

Status: DONE bounded ordinary qualification, 2026-10-21. Owner: Codex campaign-results helper. No promotion.

The previously unreplayed formation-v8 iteration-232 selection is a competent alternative under the current Assigned executor: it wins all ten ordinary cases in each motion mode. In nominal mode it solves both favorable training raids that the geometric iteration-6,479 policy fails. It is not uniformly casualty-safe: development ringed-nest loses an extra unit per seed in nominal mode and two extra per seed in turn-aware mode against the respective existing candidates.

## Matched ordinary results

Entries show ticks / side-0 losses. Every formation-selection case succeeds.

| Case | Seed | Nominal geometric 6479 control | Nominal formation 232 | Turn-aware 520 control | Turn-aware formation 232 |
| --- | ---: | ---: | ---: | ---: | ---: |
| Development defend eastern factory | 31 | 1,800 / 0 | 1,800 / 0 | 1,800 / 0 | 1,800 / 0 |
| Development defend eastern factory | 43 | 1,800 / 0 | 1,800 / 0 | 1,800 / 0 | 1,800 / 0 |
| Development raid ringed nest | 31 | 1,435 / 1 | 1,213 / 2 | 1,279 / 1 | 1,183 / 3 |
| Development raid ringed nest | 43 | 1,405 / 1 | 1,213 / 2 | 1,285 / 1 | 1,201 / 3 |
| Development withdraw southwest column, formation128 | 31 | 1,350 / 0 | 1,350 / 0 | 1,350 / 0 | 1,350 / 0 |
| Development withdraw southwest column, formation128 | 43 | 1,350 / 0 | 1,350 / 0 | 1,350 / 0 | 1,350 / 0 |
| Training favorable open-road raid | 7 | 1,800 / 2, failed | 997 / 1 | 949 / 1 | 997 / 1 |
| Training favorable open-road raid | 19 | 1,800 / 1, failed | 997 / 1 | 979 / 1 | 997 / 1 |
| Training moderate crossfire raid | 7 | 1,819 / 1 | 1,279 / 2 | 1,387 / 1 | 1,429 / 1 |
| Training moderate crossfire raid | 19 | 1,711 / 1 | 1,315 / 1 | 1,351 / 4 | 1,363 / 2 |

Nominal formation totals 10/10 goals, nine losses and 13,314 ticks versus geometric 8/10, seven losses and 16,270 ticks. The aggregate timing difference includes two control deadline failures, so it is not a matched-success speed percentage. Formation's positive training cases improve from 2/4 to 4/4, while development remains 6/6 with two additional losses.

Turn-aware formation totals 10/10, eleven losses and 13,470 ticks versus turn-520's 10/10, nine losses and 13,530 ticks. Its sixty-tick aggregate improvement coexists with four extra development raid casualties; moderate seed 19 saves two casualties, partially offsetting that regression. Favorable raids are slower in both seeds.

All twenty new formation runs have zero rejected actions and zero actor/referee completion disagreements. Resolved opponent configurations and case configurations match their controls after removing model parameters, normalizing explicit default fields, and replacing resource paths with verified content fingerprints. The side-1 configuration is unchanged by motion mode or model selection.

## Model, executable and resource closure

The tested formation model is the completed `formation-headroom-ppo-2026-10-20` selection, best iteration 232, SHA-256 `a4069e0c50c418245fef5e3202a4ce3bae2c83afeca4e097112c38ba1fb67b68`. Copied it into this task's frozen evidence directory; no production model was replaced. This is explicit reuse of a v8-trained model in a later executor, not qualification of its original training runtime or an original held-out result.

Frozen current `target/release/ach-runner.exe` before the pilot: SHA-256 `a6b9e0371403ce5cd2824d7e0af9779510f72dff2443a703c8e826e5f2c99556`. Embedded build identity is ACH `a0cf81e56482551a` over 129 files, MiniBAR `6425aad742f1fb46` over 61 files. The executable remains unchanged after all twenty runs.

Frozen the original ordinary development/positive-training cases and their map/catalog closure from `turn-aware-success-time-ppo-2026-10-21/frozen`. Nominal variants explicitly select side-0 nominal prediction; turn-aware variants select side-0 turn-aware prediction. Both explicitly use Assigned and the default All plan mask. Original scenarios/opponents/goals remain unchanged otherwise, including formation128 withdrawal. Map and catalog are copied and hashed in the receipt. No Line or NoScreen restriction was applied.

## Reused controls and comparison limits

No extra baseline full replays were generated because of the workspace disk budget. Nominal geometric controls come from `runs/ach-855/parent-intent`; turn-520 controls come from the exact original-input controls rerun under ACH-869. Their case configurations and resource content match as described above. Their executables/builds differ from this pilot's mask-integrated build; this report does not claim binary/source identity.

The bounded reuse is supported by root's ACH-865 native evidence: four default-All pairs have identical full state hashes, actions and configuration fingerprint across the option integration, plus four non-Raid full hash/action parity controls. [Preserved parity receipt](../../runs/ach-870/default-all-behavior-parity.json). This supports unchanged default-All behavior in the measured cases, not an independently rerun current-build control for every table cell. The comparison retains that qualification explicitly.

## Actual launches and disposition

Native launch counters show every original main combat unit fires in every one of the twelve formation Raid runs: six main units in ringed nest and moderate crossfire, four in favorable open road. The detached Flea also fires separately. For nominal ringed-nest seeds 31/43, original-main counts are Pawn 44/44, Blitz 48/48, Rocketeer 3/3, Centurion 23/22, second Pawn 28/30 and Shellshocker 2/2. Turn-aware counts are Pawn 19/23, Blitz 52/59, Rocketeer 3/3, Centurion 27/29, second Pawn 19/19 and Shellshocker 2/2. Launch participation is native observed firing, not hit/kill attribution or a claim that the faster formation is safer.

Retain formation 232 as an unpromoted ordinary-qualified alternative, especially its nominal positive-training competence. Its development casualty regressions prevent a general safer/faster replacement claim. No assessment or transfer cases were inspected, no source/build edits were made, and no longer training or production-default change was launched by this task. All twenty full replays and native traces are preserved; no other evidence was deleted.

Evidence: [candidate matrix and launch counters](../../runs/ach-870/candidate-matrix.json), [paired comparison and config/resource checks](../../runs/ach-870/paired-results.json), [freeze/model/input receipt](../../runs/ach-870/freeze-receipt.json), [pilot script](../../runs/ach-870/pilot.py), [comparison script](../../runs/ach-870/compare.py).
