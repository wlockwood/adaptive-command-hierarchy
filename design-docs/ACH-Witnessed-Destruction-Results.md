# Witnessed destruction (ACH-817)

The actor can now confirm an exact-target raid from a real, legally witnessed kill. The existing [ACH-603 design](../agent-board/completed/ACH-603-report.md) P1 is implemented behind `BotConfig.destruction_evidence: "witnessed"`; the default is `"off"`, omitted in serialized configurations. Missing contacts, radar-only or unseen removal, cancelled construction and wreck/heap changes are not proof. A witnessed kill does not require a wreck.

MiniBAR captures LOS at the instant of completed hostile-unit destruction and places the event in a side-scoped bounded queue. Simultaneous combat deaths share pre-removal sensor snapshots. The portable native patch preserves existing contact-memory removal and physics/state hashes; queue draining cannot alter the simulation. The adapter consumes this channel directly, never the referee ledger, and retains observations across delayed polls and the final deadline observation. Core evidence is bounded and idempotent, matches exact IDs and the inclusive order window, and can confirm success even when the force was lost in the same observation.

Regional Attrition preserves the existing referee's step-start membership convention. The adapter supplies a separate optional prior position only from that side's exact LOS contact at `event.tick - 1`. It never fills missing positions from authoritative state, radar or old memory. Both directions of boundary crossing are tested. A victim first seen only at death remains unconfirmed for a regional goal; exact-target Destroy does not need the prior sample. This conservative limit and deferred partial-progress display are recorded in the [review resolution](../agent-board/completed/ACH-817-resolution.md).

The replay timeline exposes the witnessed event when the side receives it, with its original event tick in the detail. Victim IDs retain full precision. Final referee outcomes stay separate from legal actor views. Existing recorded actor failures are historical evidence and are not rewritten.

The [runnable example](../examples/witnessed-evidence/README.md) uses the same ringed-nest development geometry, unchanged BAR catalog/map, objective, deadlines and selected unpromoted best640 model. Only side 0's evidence policy is enabled. This qualifies observation and terminal behavior, not learned superiority or an independent encounter family. A new campaign must freeze the changed source/config identities; frozen campaigns are not resumed or relabeled.

Native portability is part of this repository: bootstrap verifies the [witnessed-destruction patch](../patches/minibar-witnessed-destruction.patch) alongside routing and splash, supports `-ApplyEvidencePatch`, and leaves unrelated checkout changes intact. Applying all three patches to the original qualified `8994234` source reconstructs the current `12c6356` plus evidence source exactly. The actual sibling dependency was patched through this bootstrap after isolated native verification.

## Qualification

All 393 Rust workspace tests, 19 JavaScript tests, formatting, strict workspace Clippy and release builds pass. The isolated native patch passes 514 library and 2 binary tests, including 11 focused evidence tests. One fresh integration review found the regional-position mismatch; root corrected it with a reproduced native regression and both crossing directions, plus strict prior-position provenance tests. Browser inspection also caught the proof being labeled Heuristic; it now uses the existing Rule basis, verified RED/GREEN.

Nine default-off ordinary controls reproduce actions, decisions, referee and summary files byte for byte, including Historical/current combat controls and all six selected-model development episodes. Old withdrawal failures are unchanged. The [qualification receipt](qualification/2026-10-20-witnessed-destruction.json) records the executable/patch/model identities and individual results.

| Selected-model raid seed | Factory kill and witness delivery | Actor completion | Final verified tick | Blue survivors / losses | Engine rejections |
| --- | ---: | ---: | ---: | --- | ---: |
| 31 | 1937 | 1938 | 1939 | 6 / 1 | 0 |
| 43 | 1925 | 1926 | 1927 | 6 / 1 | 0 |

Commands and native hashes through the target kill match the original selected-model recordings exactly. Only the new evidence/lifecycle behavior follows. Both replays report actor `Completed / ObjectiveMet`, referee RAID success and opposing DEFEND failure `TargetLost`. The normal platoon cadence explains the one-tick confirmation delay. The episode then ends because both missions are terminal.

Local final replays are `runs/ach-817/final/witnessed-raid-ringed-nest-{31,43}-candidate/replay.html`. On seed 31, jump to 1937 for the witnessed destruction and 1938 for the Completed label. Headless Chrome visually rendered that label, Rule basis and the legal witnessed timeline; no future/opponent event disclosure, no actor-view referee summary and zero JavaScript exceptions. Screenshots and the browser receipt are under `runs/ach-817/browser-final/`.

Claude's [ACH-816 facing prototype](../agent-board/completed/ACH-816-report.md) is not integrated; [ACH-818](../agent-board/completed/ACH-818-realized-velocity.md) investigates blocked-target velocity separately. This milestone neither promotes a model nor fixes the retained hard-raid/withdrawal competence failures.
