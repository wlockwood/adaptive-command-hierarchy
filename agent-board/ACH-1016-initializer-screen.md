# ACH-1016: Initializer fallback screen

Predeclared amendment, before executing this screen: ACH-1015 found that current best seed-67 model cannot satisfy the expanded competence gate. Preserve all scenario bytes, goals, caps, partitions, and failure records. Screen the original initializer and the already existing seed-73 generation-64 safe policy as alternative warm starts. This uses exposed diagnostics and optimization cases only; it does not access or execute evaluation scenarios.

The original initializer SHA-256 is `9ac634f50863079c268c8f2794f207036b6a61e23f1163e320b8d556b6341b17`. Run its 28 optimization cells. Its eight diagnostic observations already exist in ACH-1014 and remain part of the full exposed competence gate. The seed-73 model SHA-256 is `fd6a73d6198a291f72b073af4720e340bceebac1446a5d771e96f014d7b3d2f6`. Run its 28 optimization and eight diagnostic cells. Every failed case remains in the report. Neither candidate is eligible unless it passes all 36 exposed cells, including actor completion and physical success. No scenario adaptation or training is authorized by a partial pass.

`runs/ach-1016/screen.py` uses the frozen ACH-1009 native runner, compact metrics, at most four owned subprocesses, exact runner/model/source hashes, actual build fingerprints, model schema and f32 parameter identity, resolved resource hashes, scenario configuration, qualified learner options, and actor/referee/clock/rejection/disagreement gates. `plan.json` records the explicit job list before native children start. Each child has its own invocation and actual exit status. There is no build, cache reuse, heldout selection, runtime edit, or model edit.

Results will be appended after all declared owned subprocesses exit.

## Completed screen

The original initializer passes **36/36 exposed cells**: 28/28 newly executed optimization cells plus 8/8 existing ACH-1014 diagnostics. Seed-73 passes **35/36**: 27/28 optimization and 8/8 diagnostics. Only the original initializer satisfies the alternative warm-start competence gate. This is competence qualification, not heldout selection. Evaluation remains untouched.

Seed-73 fails `raid-westbound-rocket-screen`, seed 31: physical target destruction at tick 1314, three losses, actor failed with `evidence_unavailable` at episode tick 1800. Actor completion and agreement gates fail. All other declared cells pass.

All 64 new native children exited zero. All corrected model f32, build, resource, configuration, and input-integrity checks pass. The first wrapper incorrectly indexed an omitted default `shared_fire_target`; raw error receipts and `results.json` remain intact. `verify.py` revalidates the freshly owned outputs using the native omitted defaults (`off`, legacy opponent, absent mission target); it launches no children. `verified-results.json` contains actual gates; `competence-gate.json` also incorporates the eight prior owned diagnostic observations. There were no native reruns.

The table shows first physical success tick / losses. Defend entries use episode end tick / losses because they must persist through the deadline. `FAIL` marks the actor/evidence failure described above.

| Partition | Case | Seed | Original initializer tick / losses | Seed-73 tick / losses |
| --- | --- | --- | --- | --- |
| diagnostic | raid-rocket-pair-probe | 101 | 896 / 1 | 896 / 1 |
| diagnostic | raid-rocket-pair-probe | 103 | 1127 / 2 | 1127 / 2 |
| diagnostic | raid-south-flank-probe | 101 | 1020 / 1 | 1020 / 1 |
| diagnostic | raid-south-flank-probe | 103 | 1024 / 1 | 1024 / 1 |
| diagnostic | raid-westbound-probe | 101 | 1049 / 1 | 1049 / 1 |
| diagnostic | raid-westbound-probe | 103 | 859 / 1 | 859 / 1 |
| diagnostic | withdraw-northeast-probe | 101 | 800 / 0 | 800 / 0 |
| diagnostic | withdraw-northeast-probe | 103 | 800 / 0 | 800 / 0 |
| existing_guard | 00-defend-eastern-factory | 31 | 1800 / 0 | 1800 / 0 |
| existing_guard | 00-defend-eastern-factory | 43 | 1800 / 0 | 1800 / 0 |
| existing_guard | 00-raid-open-road-favorable-two-defenders | 7 | 1014 / 1 | 1014 / 1 |
| existing_guard | 00-raid-open-road-favorable-two-defenders | 19 | 1014 / 1 | 1014 / 1 |
| existing_guard | 01-raid-crossfire-moderate-three-defenders | 7 | 1234 / 1 | 1218 / 1 |
| existing_guard | 01-raid-crossfire-moderate-three-defenders | 19 | 1323 / 1 | 1260 / 1 |
| existing_guard | 01-raid-ringed-nest | 31 | 1096 / 1 | 1096 / 1 |
| existing_guard | 01-raid-ringed-nest | 43 | 1096 / 1 | 1096 / 1 |
| existing_guard | 02-raid-ringed-nest-zplus128 | 7 | 1128 / 1 | 1128 / 1 |
| existing_guard | 02-raid-ringed-nest-zplus128 | 19 | 1128 / 1 | 1128 / 1 |
| existing_guard | 02-withdraw-southwest-column | 31 | 827 / 0 | 827 / 0 |
| existing_guard | 02-withdraw-southwest-column | 43 | 827 / 0 | 827 / 0 |
| regression | raid-oblique-infantry | 31 | 1286 / 1 | 1286 / 1 |
| regression | raid-oblique-infantry | 43 | 1296 / 1 | 1296 / 1 |
| regression | raid-south-flank-guard | 31 | 1130 / 3 | 1130 / 3 |
| regression | raid-south-flank-guard | 43 | 1274 / 3 | 1274 / 3 |
| regression | raid-westbound-rocket-screen | 31 | 1344 / 3 | 1314 / 3 FAIL |
| regression | raid-westbound-rocket-screen | 43 | 1099 / 1 | 1099 / 1 |
| regression | withdraw-east-column | 31 | 782 / 0 | 782 / 0 |
| regression | withdraw-east-column | 43 | 782 / 0 | 782 / 0 |
| training | defend-reflected-yard | 7 | 1800 / 0 | 1800 / 0 |
| training | defend-reflected-yard | 19 | 1800 / 0 | 1800 / 0 |
| training | raid-guard-led-oblique | 7 | 1226 / 3 | 1226 / 3 |
| training | raid-guard-led-oblique | 19 | 1215 / 2 | 1215 / 2 |
| training | raid-north-flank-contact | 7 | 1043 / 1 | 1043 / 1 |
| training | raid-north-flank-contact | 19 | 961 / 2 | 961 / 2 |
| training | raid-westbound-stagger | 7 | 1289 / 3 | 1063 / 3 |
| training | raid-westbound-stagger | 19 | 1288 / 4 | 974 / 2 |
