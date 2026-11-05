# ACH-1035: Offline resource and tactical service scorecard

Status: IMPLEMENTED offline measurement, 2026-10-23. Runtime/reward/scenario behavior unchanged. No Cargo, native episodes, training or E3 access. Root owns integration; ACH-1034 owns engagement behavior.

The retained successful Raid still loses its reconnaissance-capable Flea and both forward light units before the Warrior fires. It loses less build value than the baseline, but its surviving Warrior finishes at 20.827/1590 HP (1.3105%). Success and casualty count alone conceal that near-loss. These diagnostics do not replace the historical mission outcome or its goal/survival/time ordering.

## Reproduction and provenance

```powershell
python -B -m unittest discover -s tools -p test_audit_tactical_service.py
python -B tools/audit-tactical-service.py --output runs/ach-1035/scorecard-side0.json
python -B tools/audit-tactical-service.py --side 1 --output runs/ach-1035/scorecard-side1.json
```

The tool reads `replay.json`, `manifest.json`, `decisions.jsonl`, and `examples/bar-extended-platoons/inputs/catalog.json`. It writes only requested analysis output under `runs/ach-1035`, or emits JSON to stdout. Both retained captures have complete referee rosters, actor contact lists, consecutive stride-1 frames and 30 ticks/second. Baseline spans ticks 0–1800; candidate 0–1633. Outputs retain the original summary unchanged and include input SHA-256 hashes, manifest build/catalog identity, seed, and decision-side sample counts. Both manifests identify catalog fingerprint `523340b64d0a30c1`; the supplied frozen catalog file SHA-256 is `7fe015b5d22c26afd409c7526a0156cb0ac018d01f5e60322f027a9ab8d75acc`. These are different fingerprint schemes, not a claimed direct hash comparison.

Focused validation: 13 tests pass, including a retained-candidate regression test. The first test run failed because the implementation did not exist; implementation then made the focused tests pass. Synthetic tests distinguish missing data from zero, reject reversed/duplicate frame ticks, bracket sampled launches, avoid startup-counter credit, break counter attribution across missing/reset samples, keep memory separate from LOS, preserve near-loss health, and refuse invented hit/observer attribution. The capture regression skips explicitly if the optional local replay is absent. No build caches are produced (`-B`).

## Actual roster losses and survivor health

Build cost is a two-component vector `(metal, energy)`. No conversion rate or single exchange score is proposed. Initial side-0 roster value is `(575, 6200)` in both captures. A loss here is an initial unit ID absent from the final complete referee roster, counted once at its frozen catalog build cost. The side-0 removals agree with the summary's combat loss counts. A removal is not a killer attribution, reclaim-adjusted expense or partial-health valuation. Arbitrary captures with scripted removals need their own destruction-event contract.

| Side-0 unit | ID | Cost M/E | Baseline first absent | Candidate first absent | Candidate final HP |
| --- | --- | --- | --- | --- | --- |
| Warrior | 4294967296 | 270 / 3100 | 1184 | survives | 20.827 / 1590 |
| Rocketeer | 4294967297 | 120 / 1000 | survives | survives | 720 / 720 |
| Pawn | 4294967298 | 54 / 900 | 629 | 568 | absent |
| Flash | 4294967299 | 110 / 900 | 835 | 827 | absent |
| Flea | 4294967305 | 21 / 300 | 137 | 137 | absent |

The fixture has one Pawn and one Flash. Catalog `armflea` is displayed as Tick in this frozen BAR catalog; Flea here follows the user's established unit shorthand. It has 60 HP, sight 600 and recorded weapon range 140.

| Recorded measure | Baseline | Candidate |
| --- | --- | --- |
| Historical Raid success | false | true |
| Historical side-0 combat losses | 4 | 3 |
| Side-0 removed build value M/E | 455 / 5200 | 185 / 2100 |
| Side-0 remaining roster build value M/E | 120 / 1000 | 390 / 4100 |
| Side-1 removed combat build value M/E | 434 / 4900 | 434 / 4900 |
| Side-1 removed factory build value M/E | 0 / 0 | 500 / 950 |
| Side-1 total removed build value M/E | 434 / 4900 | 934 / 5850 |

The baseline Rocketeer ends at 310.171/720 HP. Side-1 losses are enemy roster outcomes, not damage credit assigned to side-0 individuals. The factory is separate because the historical summary's combat-loss count excludes it. Partial HP deficits are reported as health, never described as resource spending or attributed damage.

## Launch participation and unsupported opening

A launch is a positive cumulative `shots_fired[weapon]` increment between adjacent recorded states. It proves a launch, not target selection, hit, effective damage, fire lane, target-specific support or a kill. For stride 1, the launch tick is exact. With sparse sampling it is bracketed as `(after_tick, by_tick]`; no exact timing or simultaneous-fire claim is fabricated. Missing/reset counters break the chain and make totals unavailable, while retaining known deltas as lower bounds.

| Unit | Baseline first launch / total | Candidate first launch / total |
| --- | --- | --- |
| Flea | 97 / 3 | 97 / 3 |
| Pawn | 509 / 26 | 509 / 17 |
| Flash | 509 / 81 | 509 / 69 |
| Rocketeer | 634 / 10 | 624 / 9 |
| Warrior | 890 / 30 | 881 / 63 |

Both Fleas launch at exactly 97, 115 and 133, then are absent at 137. In the candidate, Pawn and Flash start 115 ticks (3.83 s) before the Rocketeer and 372 ticks (12.4 s) before the Warrior. The Pawn's 17 launches occur 509–562; it is absent at 568, 56 ticks before the Rocketeer's first launch. The Flash launches eight times before the Rocketeer starts and all 69 times before the Warrior starts. No Warrior launch occurs during either light unit's lifetime; this does not prove the Warrior exerted no movement or threat influence.

Actual same-tick candidate launch overlap occurs for Pawn+Flash at 509, 512, 516, 519, 522, and Warrior+Rocketeer at 1455. Baseline has eight Pawn+Flash overlap ticks and no same-tick heavy pair. Reload phases make same-tick overlap a narrow diagnostic.

The tool also reports participation in nonoverlapping 30-tick windows anchored at tick 0. A window lists units that actually launched within it; sharing a bin is not simultaneous fire or a shared victim. Candidate Rocketeer+Flash co-participate in 600–629 and 720–749; no window has a Warrior and either light unit. Candidate heavy-pair windows are 960–989, 1080–1109, 1200–1229, 1440–1469 and 1560–1589. The tool emits ordered per-unit comparisons of launches before another unit's first launch; it infers no tactical role from their IDs.

Geometric exposure is a separate referee diagnostic: horizontal center distance within any enemy's positive recorded range. It does not establish LOS, firing gates or actual incoming fire. Candidate sampled intervals are Flea 69–136, Pawn 498–567, Flash 496–826, Warrior 880–1633 and Rocketeer 945–1633. The Flea shows its first observed HP decrease at 128; Pawn at 517; Flash at 632. The light opening interval before any heavy launches is 509–623, with observed light-unit exposure beginning earlier. This documents the unsupported opening without claiming that a unit not launching was incapable of support. The tool gives per-unit cost alongside exposure; no loss probability or expected resource loss is inferred from a range circle.

## Shared contact continuity and reconnaissance limits

Use only the actor's `line_of_sight` visibility enum as current shared LOS. Remembered and ghost contacts are distinct states, not current targeting sight. Intervals are inclusive consecutive observed ticks and never bridge sampling gaps. First LOS is recorded once per enemy ID, not rewarded repeatedly on rediscovery. Total LOS sample counts describe coverage; they are not useful-reconnaissance scores.

| Enemy contact | First shared LOS, both captures | Candidate shared LOS before Flea loss | Next LOS after tick 137 | Initial post-loss LOS gap |
| --- | --- | --- | --- | --- |
| Pawn 4294967300 | 67 | 67–136 (continues) | 137, uninterrupted to 258 | none at 137 |
| Warrior 4294967301 | 79 | 79–136 | 462 | 137–461 |
| Flash 4294967302 | 64 | 64–136 | 441 | 137–440 |
| Rocketeer 4294967303 | 41 | 41–136 | 510 | 137–509 |
| Lab 4294967304 | 0 | 0–136 | 401 | 137–400 |

The statement in the earlier Claude trace that the team loses all unique enemy information for about 313 ticks is not supported as a team-wide LOS blackout. Shared Pawn LOS persists through 258, returns at 296–305 and 337–575, and cannot be credited to a particular observer. Candidate intervals with no current LOS to any enemy are 259–295, 306–336, 827–830, 1224–1302 and 1632–1633 (153 frame samples). Baseline has 228 such samples over its longer capture. These totals have different denominators and different living enemy rosters; neither is a normalized superiority claim. Contact disappearance can also mean witnessed destruction, not sensing failure.

After the Flea disappears, the Warrior/Flash/Rocketeer become remembered and the lab a ghost at 137. That temporal association and geometric sight reach do not establish the Flea's unique contribution, its exact observer set, or what a counterfactual surviving scout would have seen. No exact per-observer visibility or terrain visibility is serialized. Useful future information service remains unavailable, even though preserving it is a legitimate requirement.

## Required capture contract and role-sensitive interpretation

The scorecard explicitly emits null for inflicted resource damage per unit, marginal observer information, future information value, actual target-specific fire support and expected resource-loss risk. None is reconstructed from nearby HP changes, turret headings, counters or range eligibility.

For authoritative damage credit, capture unique event ID, tick, attack/projectile origin and owner, victim ID plus life/generation ID, weapon and impact type, damage stages (including shield absorption), real hull HP immediately before impact, effective applied hull damage, max HP, overkill and destruction event. Serialize the frozen victim cost identity. For a proposed diagnostic, allocate `(metal_cost, energy_cost) * effective_hull_damage / max_health`, capped at remaining real HP per impact and at one build-value vector per unique victim life across the aggregate. Never add a second full kill bonus to already credited damage. Repairs/resurrection and shield accounting need explicit policies. This contract is a proposal for later measurement, not an implemented reward or a claim that this replay contains attributed damage.

For sensing, capture observer ID, target ID/life, exact native visibility result and sensor channel each tick, observation timestamps/age/error, known identity, and the resulting legal shared contact update. To assess actionable service, link that update to declared mission relevance and downstream consumer decisions/target launches, including whether the consumer had its own sight or another observer supplied equivalent information. Separate first actionable discovery, maintained targeting support and advance warning; count a contact's rediscovery only if it adds new relevant information. Observer-set differences can measure redundancy, but causality and future value still require an explicit evaluation method. A harmless orbit or repeated refresh of irrelevant contacts must not accumulate unlimited credit.

Jobs must be parent-issued and time-bounded: ordinary reconnaissance preserves useful sight and avoids armed threats; an economic raid explicitly permits attacking named economic opportunities subject to resource/risk constraints; screening/chaff is an explicit combat service. The old captures serialize all five units with role `combat`, and the manifests omit scouting jobs/policy. Capability or low cost cannot retroactively declare a screening assignment. Do not automatically enable evasive behavior or reinterpret a lost scout as a good cheap trade.

Referee positions, health and removals are evaluation-only facts. Runtime actors may use their own roster, legal shared contacts, known profiles, declared jobs and authority constraints. Hidden referee targets, actual unseen HP and omniscient envelope estimates must not become actor inputs. Native firing eligibility should be captured explicitly if needed; sight or range geometry alone cannot stand in for it.

## Remaining uncertainty

This is two historical captures of one scenario/seed, not a matched qualification of ACH-1034 changes, generalization evidence or a resource-aware reward validation. Individual damage/victim credit, killer identities, exact observer contributions, terrain occlusion, prospective scout service and expected loss risk remain unmeasured. Source inspection of the existing reward and scout controller establishes current contracts; this task changes neither. Runtime behavior and any future training remain separate work.
