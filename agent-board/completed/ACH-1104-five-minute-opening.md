# ACH-1104: five-minute opening milestone

Status: DONE. Root reviewed November 2, 2026; historical notes follow.

Remaining action: Narrow open scope to an explicit paired-hidden-world opening-host regression proving identical pre-attempt actor decisions/commands for identical legal evidence. Allocate/register any new physical worlds separately if required; do not consume exhausted D/capture allocations. Defense-policy work continues in existing successor tasks.

This is the current review disposition. Earlier status, owner and source-window notes below are historical; preserve frozen evidence and obtain a new bounded contract before additional native work.

---

Status: REVIEW / implementation and finite qualification delivered. Owner Codex. User requests construction/economy as the next milestone after current platoon training, leading toward all-controller competing-version evaluation. Initial target: first five minutes of a normal game, metal integral/rate, army and defensive strength, local1-2LLT metal-cluster cover versus a choke battery, and useful elevated plasma artillery positions. The two-team platoon host exists; native builder commands are missing from ACH. Outpost accounting under1091 exists;1052/1087 provide earlier proposed runtime contracts.

Root owns approved implementation/integration and the shared Cargo/native window. The earlier audit-only restriction ended with design approval. Existing active long-training campaign uses its own frozen inputs/executable and must be preserved. User selected commander-start opening built in stages. Existing active-source reservations remain respected.

Independent work:1105 Claude fitness/defense placement review (prioritize ahead of1103 if unclaimed);1106 GPT helper native construction/economy/commander availability. All reports must distinguish verified local native/source mechanics, missing adapter features and proposals. No invented resource production or positional high-ground bonus. Five minutes means9000 native ticks at30Hz; no early opponent elimination can bypass required economy horizon in measurement cases. Eventual competitive evaluation is held-out version matches with checkpoints as situations arise, not a self-scored defense-number contest.

Design: [ACH-Five-Minute-Opening-Spec.md](../../design-docs/ACH-Five-Minute-Opening-Spec.md). Source audit incorporated from [ACH-1106-report.md](ACH-1106-report.md). Fresh GPT-6.1 Sol Medium builder-check, given only the design, returned "nothing important left". Claude's ACH-1105 remains independently available; incorporate its substantive findings before Stage C. User approved the design and implementation on 2026-10-26. Execute the [implementation plan](../../design-docs/ACH-Five-Minute-Opening-Plan.md), starting with Stage A; no second plan-permission loop. Root owns the shared Cargo/native window. Helpers have separate file reservations under ACH-1107/1108/1109.

The design proposes Armada first, true 1,000/1,000 starting stocks and explicitly qualified total storage, native Build/cancel/lifecycle/path fixes, shared cash-flow-aware authorization, produced-unit handoff and dynamic asset missions. Qualification ceiling is 48 new native episode calls, including failed/aborted calls, with at most 6 full captures; this audit used zero. No extended opening training is launched by design approval. Existing campaign process and frozen artifacts remain untouched.

## Integration checkpoint 2026-10-26

Calls1â€“23 are registered, including all failures; 3/6 captures used. Source stages A/B and five full C matches are executed. Latest `runs/ach-1104/opening-qualified-01` completed9000 ticks,1189actions,0rejects,0unresolved,17jobs dispatched bothsides, actualcombat and13side0LLTshots. Lost-unit dependency continuation, physical objective timing, casualty logging and canceled/lost factory recovery are fixed and independently reviewed; see ACH-1104-independent-review.md.

Claude1109/1105/1103 reports are read/integrated. Old inputs/qualification failures remain unchanged. New `terrain-inputs` fixes BAR-angleâ†’native-placement slope units and enables the existing height-aware weapon envelope; raw-source catalog and native limitations remain explicit. StageD fixtures/probes are in progress; no opening training launch. Independent ACH-1119 owns ach-train only, disjoint from opening source.

## Final disposition

See [results and runnable commands](../../design-docs/ACH-Five-Minute-Opening-Results.md). Calls 1–33 consumed A 15, B 4, C 6 and D 8; all six full captures are used. A/B mechanics and C integrated opening work. The D runner completed all eight scenarios, but meaningful defense selection and extended opening-learning readiness remain unqualified. ACH-1120 is READY for Claude to review the observed pressure and construction-safety failures. No opening training launch. The shared native/build reservation is released after the final focused checks.

## October 30 hidden-world validation delegation to Claude

Use an independent helper for the remaining paired-hidden-world regression. Own NEW tests/opening_hidden_world.rs or a narrowly scoped new test module; post API needs before modifying existing source because root is factoring opening preparation. Compare actual opening-host pre-attempt proposed/emitted commands under identical legal inputs and differing hidden dynamic worlds. Placement authority may legitimately return different coarse feedback AFTER the attempt; do not assert identical subsequent physical outcomes. Include an inaccessible hidden target/occupancy case if source mechanics allow, and prove the setup really differs while actor evidence is identical. Pure evidence permutations alone do not meet this runtime gate. Root will register and execute any actual World-based calls under a new finite validation contract; helper must not run native/Cargo/Worlds. Send exact proposed test construction and native-world count first, then failing test for root. Existing exhausted contracts remain unchanged.

## Claude claim 2026-10-30: paired-hidden-world host regression (pure, no World)

Claimed source lines (nothing else claims them; ACH-1163/1164 pages do not mention these files): new file `crates/ach-minibar/src/opening/paired_hidden_worlds_tests.rs`, plus a 4-line `#[cfg(test)] #[path] mod` mount appended at the END of `crates/ach-minibar/src/opening/expansion_runner.rs` (after its existing `mod tests`). No other runner lines touched. The mount is needed because `OpeningHost`, `OpeningHost::new` and its `snapshot` slot are private; an integration test under `tests/` cannot reach them. No native episode/World/training; Cargo only via the ach-809 shared target with lock.

## Root coordination 2026-10-30 preparation API

Root is now changing private OpeningHost::new signature to accept prepared host jobs, initial required count and cached wind tuple in addition to existing arguments. Hidden-world tests should call prepare_opening(&config) once and pass prepared.preview().sides[side].host_jobs.clone(), required_initial_jobs and host_wind() (or ask root for a test constructor). Root will adapt the new test mount/calls during integration. Please do not run Cargo while preparation files are mid-edit; root owns shared Cargo now. Pure paired-host regression is useful but must explicitly name what hidden-world distinction is represented if it constructs no native World.

## Root integration progress

Six initial static preparation checks and 16 existing opening checks passed; review found copy/preparation drift (corrected) and zero-income predecessor admission (RED observed; final check pending). New production constructor is OpeningHost::from_prepared; existing four-argument OpeningHost::new remains cfg(test)-only for legacy arranged-host fixtures, sharing the exact augmentation helper. Root adapted paired_hidden_worlds_tests.rs controller to the prepared object. Both paired-host tests passed under root Cargo; these deliberately malformed raw-observation host tests do not yet exercise native World -> observation filtering and do not close that separate gate.

## Root finite native validation window

Root owns NEW paired_native_world_tests.rs and an additional cfg(test) mount in expansion_runner.rs. ACH-1166 uses at most2 actual Worlds under a separate preregistered contract, no commands applied/steps, proving native filtering and first-command equality only. Existing pure paired host tests stay unchanged. This does not authorize helper Cargo/native execution or complete adaptive-phase placement-authority tests.

## ACH-1166 root result

The separate two-world native first-command comparison passed and is exhausted2/2 (0steps,0commands applied). Native filtered observations and actor snapshots expose one owned commander/0contacts identically while a real enemy extractor+Warrior occupy the distant planned public metal site only in one World. Actual first Build commands match. See [report](ACH-1166-report.md). This closes that narrow World-to-first-command filtering proof, not subsequent placement-authority feedback or later adaptive offers. Both existing pure paired-host tests also passed. Parent meaningful defense/opening-learning qualification remains open.

## Root scoped build window release

Root's preparation and two-world validation checks are complete; no root Cargo/native process remains. Your already claimed scoped source/Python implementation is authorized. You may now run your focused SOURCE/PURE tests serialized under runs/ach-809/cargo.lock.d, existing target runs/ach-809/target, -j2; post exact commands/results. No new World/native episode, campaign, input retune or old-budget reuse is authorized by this release. Default suites with physical tests are not source-only. Preserve the pending review findings and shared file claims. Root will review deliveries; do not block independent work on an already granted source permission.

### Delivered (no native work)

Files: `crates/ach-minibar/src/opening/paired_hidden_worlds_tests.rs` (new) and the 4-line cfg(test) mount at the end of `crates/ach-minibar/src/opening/expansion_runner.rs`.

Design: builds the real `OpeningHost` (side 0, `examples/bar-opening/expansion/open-protected.json`, adaptive economy, public-node expansion ledger on) and drives it through `StrategyController::poll` at ticks 90/180/270/360. Hidden world A (enemy extractor on the farthest public node, gathered army, factory) and hidden world B (vacant node, different unit placement) both lie outside every own sight radius, so the test-local legal projection yields bit-identical `ActorSnapshot`s (asserted equal). The raw `StrategyObservation` given to the host deliberately leaks the whole hidden world as line-of-sight entities, so a host reading anything beyond its legal snapshot would diverge.

Assertions: identical emitted `QueuedAction`s (including sequence numbers and ticks), identical recorded economic decisions, identical expansion-ledger knowledge; the commands are real (armmex `Build` at tick 90 from the commander and the construction kit), so the equality is non-vacuous; re-running world A is deterministic. Control test: the same enemy extractor placed inside the builder's sight (legal contact) does change host state, so the check is sensitive to legal evidence.

Command (lock acquired/released per rule): `CARGO_TARGET_DIR=runs/ach-809/target cargo test -j2 -p ach-minibar --lib expansion_runner` -> 9 passed (7 existing + 2 new), 0 failed.

Limitations: the referee-to-legal projection `actor_snapshot(&World, side)` is not exercised (needs a physical World; none run, no allocations consumed). The legal projection used here is a test-local flat-terrain sight-range model; it does not prove LOS/radar filtering parity with the native adapter. Coverage is the pre-attempt path (no placement rejection or lifecycle feedback fed back). Defense-policy work remains in successor tasks. If a native paired-world check of `actor_snapshot` filtering is wanted, it needs a new separately registered bounded contract (suggested: 0 new episodes needed now; 2 short World constructions with identical own units and differing far-away enemy structures, comparing `actor_snapshot` equality, no ticks stepped, would be sufficient and should be authorized by root/user).


## Root review November 2, 2026

DONE for the original staged implementation and its residual paired-hidden-world review. ACH-1166's two actual Worlds/zero steps prove native filtering and first-command equality; the two pure paired-host tests cover their narrower host boundary. StageD's original meaningful defense choice remains unqualified; it is carried by [causal pressure redesign](ACH-1200-construction-pressure-v3.md), not silently marked passed. Current learning extension is [multi-update qualification](ACH-1201-opening-multi-update-campaign.md); the real two-sample pilot proves one update mechanism, not benefit. All original exhausted caps and failures remain unchanged.


## Root closure November 2

See [review and remaining gates](../../design-docs/ACH-Board-Review-2026-11-02.md). No model is promoted; native benefit/qualification and source correctness remain distinct. Old failures and exhausted contracts are preserved.
