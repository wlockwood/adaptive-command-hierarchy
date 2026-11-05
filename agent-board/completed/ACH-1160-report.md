# ACH-1160 Frozen opening force allocation audit

Status: DONE. Owner: Codex / opening allocation audit. Parent: [task](ACH-1160-opening-force-allocation-audit.md). Evidence inspected October 29, 2026. Read-only offline diagnosis; no native calls, captures, Cargo, source edits, fixture changes, or commits. The qualification remains exhausted at 8/8 calls and 3/3 captures; the live campaign was not touched. ACH-1150 concerns a different frozen pressure fixture and is not duplicated here.

The tick4500 empty defenders are explained by lack of active eligible force. The later forward losses expose a separate completion-to-defense continuity weakness: escorts allocated to distant construction are released before arrival, reassigned to older home objectives, and never protect the completed extractors. This follows the current explicit policy; it is not evidence that reserve ownership/reset machinery dropped units. A bounded policy improvement is justified, but preventing the recorded losses is an untested counterfactual.

Evidence: `runs/ach-1136/final-ridge-observed-teacher/{replay.json,result.json,scenario.json}`. Replay has 1501 sampled frames (stride6), 1403 retained decision rows, horizon9000. Decision events provide exact ticks; sampled positions are identified below. All unit ids are full decimal ids. Referee destruction data is used only to establish outcomes, not to assert what an actor knew. No claim of broad qualification or promotion follows from this one smoke.

## Available force and the displayed missions

At tick4500 each side has one active mobile combat unit: its reconnaissance flea (side0 `4294967312`, side1 `4294967313`), already assigned to factory Defend platoon2 with an explicit scout job. The visible armwar frames `4294967318` and `4294967319` have health864 and1337 respectively but are **inactive** (max1590). They are not available defenders. Side1's armwar activates/reserves at4729; side0's at5183. Builders/commanders have Builder role; the LLTs have Structure role. None qualifies as a transferable mobile Combat reserve. Counting these icons as a home army produces the wrong diagnosis.

Tick4500 missions:

| Side | Platoon | Kind / exact target | Priority | Assigned |
| --- | --- | --- | --- | --- |
| 0 | 1 | Defend home mex4294967298 | 100 | 0 |
| 0 | 2 | Defend factory4294967304 | 100 | flea4294967312, detached for recon |
| 0 | 3 | Defend mex4294967314 | 100 | 0 |
| 0 | 4 | Defend mex4294967316 | 100 | 0 |
| 0 | 5 | Raid radar contact4294967309 | 180 | 0 |
| 1 | 1 | Defend home mex4294967299 | 100 | 0 |
| 1 | 2 | Defend factory4294967305 | 100 | flea4294967313, detached for recon |
| 1 | 3 | Defend mex4294967315 | 100 | 0 |
| 1 | 4 | Defend construction builder4294967309 | 220 | 0 |
| 1 | 5 | Defend mex4294967317 | 100 | 0 |

Thus home defense does not consume an available combat army at4500. Later it does consume real force by deterministic priority and age/id ordering. Ordinary Defend requests desire70 source-value, Raid400. Combat values are metal + energy/60 scaled by current health: war321.667, rock136.667, pawn69. One pawn misses the70 threshold; a second can overshoot it to138. War and rock can each overshoot a70 request substantially. This indivisible-unit allocation explains uneven counts without double allocation.

At7500 side0 assignments are: platoon1 pawns7331/7334; platoon2 flea7312, rock7328, pawn7335; platoon3 war7318; platoon4 empty; Raid6 war7337. Here and below abbreviated ids retain prefix429496 when unambiguous. Side1: platoon1 war7319; platoon2 flea7313 and rock7326; platoon3 pawn7329; platoon5 empty; Raid9 pawns7332/7336. Both sides also have a second war still under construction at7500 (side0 next rock7340 is also inactive). The older empty fourth home defense is not an undispatched reserve pool. Side1 has no qualifying unallocated active unit in that snapshot.

## Exact lifecycle that leaves forward assets empty

| Tick | Side1 decision / outcome |
| --- | --- |
| 2971 | Job1000042 stages guard platoon4 at public center2048,2048; no eligible combat. Absolute deadline8071. |
| 4217 | Real mex frame4294967324 observed; guard becomes Defend exact active builder4294967309. |
| 4729 | War4294967319 enters reserve and is allocated to guard4, priority220; public route ETA44.703 seconds. |
| 4731 | Native reset acknowledged. |
| 4944 | Job completes; guard4 retired, war returned to reserve. Sampled war position2976,3140, still far from center; mex health270 but active=false in this frame. |
| 4945 | Active mex creates ordinary Defend platoon6, priority100. |
| 4946 | Release reset acknowledged; older home-mex platoon1 takes war. Allocation ETA0.033s. Transfer reset acknowledged4948. |
| 4951 | Job1000043 stages guard7 for second mex at2304,2176, protects same builder; no available combat. |
| 5220 | Rock4294967326 activates/reserves and goes to guard7, priority220, ETA32.495 seconds. |
| 5222 | Reset acknowledged. |
| 5625 | Second mex job completes; guard7 retired. |
| 5626 | Completed mex4294967327 creates ordinary Defend platoon8, priority100. |
| 5627 | Reset acknowledged; older factory platoon2 takes rock, ETA3.424s; reset acknowledged5629. At sampled5628 rock is3156,3360, still at home. |
| 5771 | First pawn4294967329 goes to older mex platoon3, value69; arrival recorded6379. |
| 6282 | First current enemy radar contact4294967318 yields Raid9, priority180. |
| 6290 / 6444 | Pawns4294967332 / 4294967336 allocated to Raid9; resets acknowledged6292 / 6446. |
| 6385 | Referee: completed forward mex4294967324 destroyed; empty Defend6 retired as TargetLost. |
| 6636 | Referee: completed forward mex4294967327 destroyed; empty Defend8 retired as TargetLost. |
| 6793 | Referee: builder4294967309 destroyed. |

Neither guard has an arrival event before retirement. Given the admission ETAs, the first would require roughly1341 ticks from4729; only215 elapse before release. The second would require roughly975 ticks; only405 elapse. Admission routes therefore exist, but assignment is not arrival or proof of protection. No root-cause evidence supports a reset deadlock: the resets above complete in two ticks throughout. Lack of an arrival event and sampled home positions are stronger evidence than the allocator's ETA alone.

Normal mission order after guard retirement is Raid180 first, then Defend100 by platoon id. New forward Defends6/8 cannot take war/rock already committed to older objectives. `fill_combat` takes only explicit reserves and does not steal from ordinary Defend contexts. The later Raid9 also cannot recover the already committed home force. This is deterministic lifecycle/priority behavior, not a missing global allocator invocation.

## Actor knowledge, tactics, and actual outcomes

Side1 has no contacts at4500,4944,5220 or5628. The current enemy radar contact at6282 justifies creating Raid9 under existing observed-contact policy. By sampled6384 the war is identified in line of sight at1943,1804; the first mex is down to9 health. At6636 the war is at1996,2160 and the builder at2280,2314. At6792 the builder has2 health at2358,2391 and the known war is2084,2314. These observations support reacting to a real forward threat late, but they do not retrospectively justify using hidden enemy positions at4729.

Side0's successful Raid5 was created4124 on the legally current radar contact representing side1's constructor. Its first war arrives at assembly5237, rock5679. The first sampled shot by side0 war7318 occurs6348. Referee confirms the three side1 deaths at6385/6636/6793. This audit does not infer individual projectile attribution from a mission target or shot count. Raid5 retires completed6798 after witnessed destruction; its two units return via reset and go to home factory/expansion Defends at6800. Consequently side0 war7318 at7500 is already returning to defend an own asset, not a stalled outgoing Raid. It records assembly arrival7819.

Side1's combat units have zero shots through9000. Its home war/rock/pawn are assigned ordinary Defend missions on exact own assets and use bounded, non-chasing defense anchors. They are expected to stay near those assets. Raid9 pawns eventually reach center; by7500 the war target is only remembered (age7.57s, identity known), and at9000 remembered age57.57s. They do not have authority to use its hidden live location. Current-contact-based tactical choices and the large ridge transit distance explain why having a later Raid is not evidence it can rescue the earlier assets.

This does not prove home protection was strategically optimal. It demonstrates that stationary behavior largely follows the selected doctrine and membership, while the completion handoff removes the only forward protection continuity before combat arrives.

## Labels and source chain

`opening/runner.rs:556-583` uses Fixed team allocation when adaptive economy is enabled; `OpeningOperations::update_construction_security` supplies ordinary missions explicitly, so Fixed does not mean allocation is disabled. `opening/operations.rs` creates ordinary exact-asset Defends at100, observed-contact Raids at180, with desired values70/400. `opening/protected_sites.rs:169-201` retires on finished/active frame; `:220-232` fills normal objectives by descending priority then id; `:439-507` excludes scouts, inactive and non-Combat roles and transfers only reserves. `:510` qualifies public terrain routes with own/observed structure obstacles and remaining-deadline ETA. These are actual admission gates, not evidence of physical arrival.

`opening/adaptive_runner.rs:817-842` collapses Completed/Canceled/Lost/Rejected to `finished=true`, explaining why generic finished cannot safely mean successful handoff. `brains/platoon.rs:28-57` emits InsufficientForce for empty protection; detached reconnaissance does not contribute a tactical squad. `runtime.rs:952-963` converts empty opening Raid's LostForce failure into nonterminal Blocked while replacements can still arrive. Thus tick4500 AT RISK/insufficient_force and BLOCKED/insufficient_force match the tactical state. AT RISK here is not proof that a known enemy is currently attacking that asset: even side1 with zero contacts gets it for an empty Defend. At7500 a populated mission can be ACTIVE with `execution_drift`; that means its squad quality report differs from requested execution, not that its ownership transfer failed. Displaying these distinct underlying blockers is useful; interpreting every AT RISK as local enemy danger is not supported.

## Smallest bounded improvement and regression proposal

Preserve an **existing allocated construction guard** across successful activation of its own exact completed economic frame. Revise that same platoon to ordinary Defend of the completed frame, ordinary priority100 and desired70, register its asset mapping, and preserve membership rather than retiring it through reserve. Do not globally change all Defend priorities, transfer scouts, duplicate controllers, or direct-reparent units. This addresses the observed abandoned transit commitment while leaving broad strategic allocation for separate work.

The activation boundary matters: at4944 completion is reported before the frame becomes active4945. A successful job must permit a bounded pending-activation handoff under its original deadline; an inactive frame must not become an illegal ProtectUntil target. Finished currently also includes cancellation/rejection/loss, so carry explicit successful-completion state or another equally strict success distinction. Canceled, lost, rejected, removed, invalid-identity, unavailable-frame, and deadline-expired cases must still release guards. Once converted, a stopped construction request must not later retire the independent completed-asset defense. Do not claim the builder is protected after its guard has legitimately become an asset defense.

Recommended offline regression in `tests/expansion_escort_lifecycle.rs`: older empty home Defends coexist with a forward job and an allocated escort still in transit. Complete the job with one inactive-frame observation followed by valid active-frame observation. Assert no premature reserve/home assignment, same authoritative escort membership and epoch (mission revision may change), exactly one exact-frame Defend, ordinary priority/value, no false guard-arrival credit, and bounded pending activation. Retain existing cancellation-without-frame release regression around line405, builder-loss isolation, original deadline, frame identity replacement, multiple-job builder reuse, and next-request allocation. Add a separate frame-never-activates case to establish cleanup. This proposal changes policy deliberately; existing lifecycle tests explicitly support completed/canceled guard release, so the current behavior should not be described as a violated old contract.

No implementation or tests were run for this proposal. A successful source regression would establish membership continuity only. New separately authorized native qualification must establish whether the escort actually reaches the site, whether it fights, whether both asset survival and economic/defense tradeoffs improve, and whether ongoing builder safety needs a separate bounded response. The exhausted frozen qualification cannot answer that counterfactual.
