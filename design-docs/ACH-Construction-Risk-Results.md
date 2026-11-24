# Construction risk continuation: implementation and initial comparison

The opt-in prototype is implemented. It remains **off by default**: the matched physical cases did not establish a benefit. The user-started hybrid campaign continues on its own frozen executable and inputs; this economic controller was not added to that campaign.

## Implemented behavior

October 29 correction: the initial frozen ACH-1131 implementation used the catalog `key_unit` flag to recognize commanders. The actual commander entry has that flag false, so those physical cases applied the ordinary 50% reserve, despite the intended 65% stated below. ACH-1136 now binds recognition to the configured commander definition and tests the 65% rule. Original frozen evidence and receipts remain unchanged; ACH-1131 is not qualification of the corrected commander fence.

`adaptive_economy.risk_priced_continuation: true` allows the opening host to evaluate an ongoing, owned construction project rather than automatically cancel at the first overlapping weapon envelope. It requires the current builder/project assignment and the correct inactive owned frame at its source-snapped position. New construction still passes the existing admission, source movement, factory-road and investment checks.

The observer uses current actor contacts, owned units and immutable public map/catalog facts. Incoming bounds include automatic ground weapons, armor, receiving flanking multipliers, burst/projectile counts, one initial salvo, sustained damage, source ballistic height reach, splash and position error. Anonymous contacts remain anonymous. They get finite closed-catalog bounds rather than invented unit types. Remembered contacts do not become current incoming fire.

The host independently refuses an unsuppressed finish-window damage bound of 60% of current builder HP, or one that would leave less than 65% of a commander's maximum HP / 50% for another constructor. Expected cover cannot override this fence. The declared experimental resource price is metal + energy/60; damage also carries a quarter replacement-value HP opportunity price. These are prototype coefficients, not learned or calibrated BAR utility.

Finish time comes from actual progress: the larger estimate from the long observation window and the most recent 30 ticks. No recent measured progress makes the finish unknown. The continuation lease expires 900 wall-clock ticks after the first engaged approval, including unengaged gaps; it never renews on radar flicker. A 35% loss from lease-start HP, ordinary project deadline and 90 ticks without progress also stop continuation. The 90-tick bound does not require waiting that long when the finish is already unknown or unsafe.

Construction safety reviews run every 15 ticks. Temporary build-priority overrides separately recheck current HP, source threats, deadline and the original lease every tick. Pending cancellation cannot retain the override. Cancellation and retreat retain the existing owner/epoch path. Escape estimates use proved public body-clear routes to five bounded home goals and the source threat ranges; a missing route is recorded as unknown escape, not proof of being trapped or traffic-free travel.

## Initial physical comparison

The prospective [contract](../runs/ach-1131/qualification.json) allowed four 9000-tick episodes and two full captures: open/ridge, control/enabled, identical seeds and source inputs. All four completed with **zero rejected actions and zero unresolved jobs**. The contract is exhausted and unchanged. Details, resource-time/combat-time metrics, utilization and casualties are in the [audit](../runs/ach-1131/results-audit.json).

| Open layout | Canceled jobs | Abandoned metal | Metal generated | Metal-time integral | Unassigned builder seconds |
| --- | ---: | ---: | ---: | ---: | ---: |
| Side 0 control | 5 | 199.19 | 1188.00 | 176455.81 | 260.17 |
| Side 0 enabled | 5 | 194.80 | 1325.67 | 181196.14 | 230.00 |
| Side 1 control | 1 | 39.09 | 1718.93 | 216131.48 | 205.97 |
| Side 1 enabled | 3 | 39.09 | 1547.60 | 208789.85 | 238.13 |

This is mixed, not a win. Side 0's economy improved while side 1's declined; side 1's extra cancellations spent nothing. Nearly completed LLTs still canceled. There were **no approved native continuation decisions**: relevant observations were uncertain, and the source worst-case/salvo survival bound or project-loss price rejected them. All builders survived and finished at full HP; combat units took the recorded losses. These cases do not prove successful construction under actual fire.

The ridge sides were identical between control/enabled: no cancellations, both initial plans complete, and 1990.27 metal generated per side. Team damage was only about 0.09 HP each and nobody died. This is an unpressured control, not evidence of defensive strength.

Replays from this **initial frozen prototype**:

- [Open control](../runs/ach-1131/open-control/replay.html)
- [Open experimental](../runs/ach-1131/open-risk/replay.html)

The four episodes used `ach-opening-risk.exe`, SHA256 `620bb39ab0bf83f87a47a59f892a5b736a452e331f8d64476f5dbb13eeb4ae42`.

## Review corrections and verification

GPT review corrected source-range review/escape gaps, contact-loss damage review, exact frame authority and separate retreat-salvo pricing. Claude's [ACH-1132 review](../agent-board/completed/2026-10.md#ach-1132) then prompted additional corrections after the native freeze:

- Initial salvos are charged fully to the builder/frame; only sustained fire can be discounted by expected suppression.
- Priority uses fresh per-tick survival checks and excludes pending cancellation.
- Recent stalls cannot borrow an optimistic older work rate.
- A missing escape route does not bypass the expected loss comparison.
- Records expose qualified cover count/self-DPS and the actual observation error.

The final reviewed source passes **56 focused checks**, workspace all-target compilation, a release build, scoped formatting and whitespace checks. One optional geometry benchmark was left ignored. [Verification and source/binary hashes](../runs/ach-1131/final-verification.json) distinguish this source from the initial native binary. The reviewed executable has **not** consumed additional physical calls; the older replays are not presented as its validation. No repository-wide test-suite or win-rate claim is made.

## Remaining work

All automatic guns in the shipped opening catalog have finite turret slew. The current actor view lacks turret readiness, so the conservative observer gives those guns no expected-cover credit, including the commander's. A regression with the real commander/scout definitions makes this explicit. Synthetic instant-aim guns exercise the qualified-cover path; this does not establish real turret readiness. The hard survival fence is independent of cover.

The next useful qualification needs deliberate identified weak harassment and anonymous controls, with a new prospective budget. Better reconnaissance around builders and an actor-visible gun-readiness contract are needed before enabling cover or relaxing uncertainty. Metal-node vacancy knowledge remains a separate issue: absence of a contact must not be treated as proof an unseen enemy node is empty. Prespawned defensive-template rankings also remain separate from actual construction viability.

The campaign audit confirmed all 15 protected files unchanged and its pipeline advancing from version 9 to 53 while this work ran. No campaign processes, frozen scripts, catalogs, sampling, models or checkpoints were edited. No new extended training, promotion, commit or push was performed.
