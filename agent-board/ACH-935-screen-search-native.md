# ACH-935 Screen-search native preparation

Status: **phase1 completed and rejected on casualties; phase2 not executed.** This is a causal analytic probe, not new learned weights or a promotion.

| Analytic Direct-then-Screen probe | Off | Advance | Coordinated |
| --- | ---: | ---: | ---: |
| Retained Raid / actor success | no /no | no /no | yes /yes |
| First objective success | absent | absent | 1218 |
| Episode end | 1980 | 1980 | 1219 |
| Friendly losses, including scout | 1 | 2 | **4, budget3** |
| Original main units launching | 0 /6 | 3 /6 | 6 /6 |
| Target damage fraction | 0.00828 | 0.96377 | 1.0 |
| Native rejects / completion disagreements | 0 /0 | 0 /0 | 0 /0 |
| Entire-episode friendly pair minimum | 42.990 | 49.352 | 95.688 |

Coordinated restores participation and completes the original goal before its1980 deadline, but its four losses violate the fixed limit of three. Advance alone fails to finish and leaves both Pawns and Blitz with zero launches. Neither a successful analytic probe nor a shorter time relative to failed Off is a learned-policy speed gain. Root acknowledged rejection; no real-C1 phase2 or broader comparison ran.

## Control and causal trace

The candidate Off final native hash exactly matches old912 compact Off: `6821328199599795279`; both have no objective success clock. Every native hash from ticks1..60 matches original ACH-905 real C1, validating the required initial Direct physical prefix. Raw full-versus-compact summary JSON comparison differs only in three floating health/damage fields: full output emits native f32 decimal strings, while compact metrics promotes the exact f32 value into JSON f64. **Every scalar's native f32 bits, every nonfloat field, outcome and counter match**. No numerical tolerance or ignored outcome field was used. The raw difference and bit-exact normalized proof are retained explicitly in `phase1-analysis.json` rather than described as raw JSON equality.

All probe arms retain Direct initially, Screen from60 onward, and normal Screen/Engaged or Screen/Screen stages; there is no new mask, learned policy switch or timer. Off versus Advance first changes actual native state166, after the blind-search movement begins. Advance and Coordinated remain physically identical through405 and first diverge406, after contact returns391 and the next execution frame405 establishes the live-contact handoff. Off never regains a current contact after scout death155. Advance has nine later current-contact returns, Coordinated two (391 and858).

At return391, both opt-in arms' next planner report396 shifts all three squad anchors **752 units backward**. This is not a752-unit physical retreat: Coordinated's next60 native ticks move all six main units forward by82.43..186.50 units, with zero backward-axis movement. At return858 its surviving three advance28.37..86.52 units over60 ticks; only Shell has1.24 units of backward path. Coordinated's backward-axis paths over the complete episode are0/0/4.37/0/0/46.10 units (Pawn7296, Blitz7297, Rocketeer7298, Centurion7299, Pawn7300, Shell7301). No repeated whole-cohort reversal is observed at these return windows; this does not waive its casualty rejection.

Advance exhibits real repeated backtracking, beyond anchor-only changes. Its return480 is followed by net Pawn7296/Pawn7300 retreat120.06/116.17 units in60 ticks, no launches; return732 yields104.76/92.13 retreat, again no launches. Across the full episode the two Pawns and Blitz each accumulate roughly998..1069 units of backward-axis path. Thus the contact/fallback geometry has measurable movement costs without the coordinated membership handoff; the three-arm evidence is not just an anchor visualization.

Native main-unit launch totals (same unit order): Off0/0/0/0/0/0; Advance0/0/8/64/0/6; Coordinated17/16/4/30/27/4. Actual native Move/Cancel counts are91/6,274/14 and96/7; all arms use zero explicit Attacks and native automatic firing. Coordinated focus is enemy artillery7302 at405..645, then absent while blind, then factory7306 at870; complete focus/station histories remain in the artifact. Extra casualty cause is independently reviewed under ACH-939, not inferred from pair gaps here.

Off's305..765 common-window idle/no-launch counts are321/461/46/136/361/14; Advance40/16/11/14/74/53; Coordinated20/19/0/0/58/43. These are exact zero-displacement frames, not subjective pauses. Coordinated's counts stop at each death, so shorter idle cannot establish efficiency by itself: Blitz dies538, Pawn7296 at614 and Pawn7300 at654, plus scout155. All six do launch before death/end. Advance loses Centurion1708 plus scout155. Physical spacing improves in Coordinated (all alive-friendly pairs>75), but still does not price those additional deaths.

## Execution closure

Authorized runner SHA256 `a109876aab9743cec96caea4c62ea1e4d8ca0d1bc438182e2f7bd3787a7366f7`, root-supplied145-source archive `d22748dd0e1f38cf65f82e77ea3538284f5160a14ef4eea90c56d6a2d201fe13`. All four native subprocesses returned0. Original/frozen inputs, declared manifest, prelaunch pilot and candidate runner passed post-run SHA closure. Both old/full evidence and all failed episodes are preserved. `phase1-handshake.json`, `phase1-execution-receipt.json`, `phase1-analysis.json` and `phase1-causal-summary.json` bind provenance, raw/bit-normalized parity, motions, launches, spacing, gates and the phase2 prohibition. Source934 remains isolated; this task changed only its own scripts/evidence/report.

## Frozen preparation record

I read the ACH-933 supplement. Root's explicit scope replaces its literal fixed-Screen requirement with a legal policy that preserves initial Direct observation before retaining Screen. A literal Screen from tick0 would not establish the retained observed factory search point and would test the wrong mechanism.

The frozen hidden0 `DensePolicy` retains C1's exact43 feature names, four action names and policy schema. Its176 parameters implement:

- Direct logit0.
- Screen logit`-1 +2*current_direct[25] +2*current_screen[26]`.
- Pincer and Regroup logits-100.

Analytical checks establish initial free Direct, then free Screen whenever the previous plan is Direct or Screen. Existing sixty-tick planner dwell preserves initial Direct until its legal free choice; no timer, extra action, feature, reward or hidden knowledge is introduced. Model SHA256: `639d72d613f9c28c17e8af4e437147c215ae532e64df04bcbfe566fca4032215`. The native runner must still validate/load it during authorized execution; preparation has not executed Rust or native code.

`runs/ach-935/manifest.json` was declared before outcomes. SHA256: `03efea20e8faf0ea5b3c274a70c8d29eb97e67ef0a55ed1d8908b85a0e010fdc`. It binds original ACH-882 C1 ringed43 resources, C1 model, locally frozen catalog/map, analytic model and paired scenarios. Within each policy, only side0 `raid_screen_search` changes; nominal prediction, stable Assigned, All mask, v3 separated transit, opponent, stats, seed43, retained target/goal and1980 deadline remain unchanged. Legacy old912 Off omits the unsupported new key; new Off declares explicit`off`, with semantic equivalence documented.

| Phase | Cases | Gate before continuation |
| --- | --- | --- |
| 1, analytic probe | Candidate Off/Advance/Coordinated full captures; old912 probe Off compact | New Off matches old912 summary/final native hash/objective clock; new Off native prefix through60 matches ACH-905 C1; Coordinated goal by original1980 deadline, actor agreement, losses<=3, all six main fire, no harmful reversal |
| 2, real C1 learned | Candidate Off/Coordinated full pair | Separate root review after phase1; Off exact ACH-905; Coordinated first objective<=1508, losses<=3, shorter no-fire idle and all six main fire |

Phase1 contrasts blind anchor geometry (Advance) with additional current-contact engagement membership (Coordinated), retaining the analytic policy's plan choice. Current contact/anchor return, re-anchor magnitudes, actual movement reversals, cohort intents, native commands, focus/stations, per-unit launches, goals/losses and physical pair spacing require inspection after capture. A prettier approach or a faster time relative to a failed probe Off is not a learned timing gain. Advancing toward a hidden search point is not live target authority.

The standalone `pilot.py` defaults to preparation only. Explicit phase and candidate runner/hash are required; phase2 additionally requires a separate root-review flag and completed phase1 artifact. Maximum two own workers and >=1GiB before every new episode; evidence directories are never overwritten, and frozen inputs/binary are rechecked after execution. Old912 runner SHA256 is `62b8fd167baa2b2a040913928eeba98d8cb31875656cac5c8178cd30082dc7fa`.

Cost: phase1 four episodes (three full plus one compact), conservative210MiB; phase2 separately two full,140MiB. Free disk at preparation was1.893GiB, leaving headroom above the1GiB guard under this forecast. `preparation-cost.json` binds manifest/script/model hashes and zero launch count. Python syntax and model-layout/formula/input parity assertions passed. No source/build/native, prior-run or observer mutation occurred; candidate outcomes and source934 correctness remain unverified here.
