# ACH-819: paired velocity-correction qualification

Status: DONE. See [results](../../design-docs/ACH-Blocked-Velocity-Results.md), [harness report](ACH-819-harness-report.md), [native qualification](ACH-819-native-report.md), [review](ACH-819-review.md) and [coordinator resolution](ACH-819-resolution.md). Cheap Codex helper owns scratch harness under `runs/ach-819/` and `ACH-819-harness-report.md`; root owns integration, product changes and commits.

Freeze a release baseline executable from ACH `f099978` and the current MiniBAR source (routing, splash and witnessed-destruction patches), before applying ACH-818. Record binary/source identities. Rebuild the identical harness against the candidate native source afterward, retaining both executables.

Predeclared matrix: six BAR training families with seeds 7/19 and three BAR development families with seeds 31/43, using the original frozen catalog/map inputs from `runs/coordinated-combat-training-2026-10-20/frozen/inputs`. Each encounter runs selected best-640 learned control versus explicit scripted Coordinated control, each with evidence Off versus Witnessed on both bots: 72 rows per native version, 144 total. Both sides retain Coordinated execution; scripted control changes only learner-side policy/model. Selected model SHA256 is `c1f4d116a0cea56739afc9d24627b4fb72ef38cc1c82ae68b3be3c8001bff859`.

Report raw goals, qualified requested goals (Withdraw also requires 75% initial combat survival and retained mission), losses/survivors, actor/referee disagreement, rejected actions, final state hashes, episode/tick/time counts and complete fixture/seed/policy/evidence identity. Compare matched keys. No assessment/transfer use, model/fixture tuning or goal changes. At most three workers. Preserve hard failures and distinguish reporting improvements from combat gains.

Baseline executable frozen at `runs/ach-819/bin/ach819-baseline.exe`, SHA256 `85b6f0d1881b145c00def1698fb9cae22c1f1af6f78b0c5362f7103ed296acc1`.
