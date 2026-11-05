# ACH-1095 report: funded mixed-faction Raid failures (Claude, 2026-10-25)

Existing evidence only. No native episode, Cargo build, executable replacement, source edit, training launch or frozen-file change. Read-only scripts and their outputs are under `runs/ach-1095/` (`join_fresh.py`, `actor_profile.py`, `raid_geometry.py`, `dps_budget.py`, `plan_trace.py`, `trace_kill_evidence.py`, `trace_target_visibility.py`; run with `python -I`). Evidence: the 160 fresh compact results and `fresh-analysis.json` under `runs/ach-1094/`, the 32-case `fresh-review/manifest.json` and scenarios, the six capture bundles (bootstrap and update 32 on three cases), and read-only reading of `reward.rs`, `brains/platoon.rs`, `evidence.rs` and MiniBAR `world.rs`.

## Summary

1. **Raid failures are mostly not one thing.** Of 16 fresh Raid cases, six are ever confirmed by any of the five actors, ten are never. Two of the ten are **under nominal time-budget pressure** (a heuristic budget exceeds the deadline; this does not prove infeasibility). Four are **force-loss cases** where every engaging actor loses its whole force before touching the target. The rest are timeouts without enough pressure.
2. **Kill-evidence loss is rare: 1 of 80 Raid rows** (train/0018, update 32). It follows from a conservative contract plus a second legal signal the actor currently ignores; it is not a bug and not a relabeling case.
3. **`evidence_unavailable` is the default deadline reason for every unfinished `Destroy`**, so it cannot be read as "evidence was lost". Use referee success versus confirmed instead.
4. **Slope update 86's zero confirmed Raids come with passivity**: 7 of 16 Raids end with under 10 percent loss, under 5 percent target damage and no success, and its median issued-action count is the lowest. This is outcome statistics only; no policy trace exists for those runs.
5. Defend is saturated (every actor 15 to 16 of 16, mean loss at most 8 percent), so Defend carries little ranking information. The ranking is decided by Raid and pooled loss.

## Q1: separating the failure kinds

Per-case table (fresh Raid, `python -I runs/ach-1095/join_fresh.py raid` reprints it). Columns: `any` = confirmed by some actor; time budget = fastest full-distance straight-line travel plus nominal HP/DPS time, divided by the deadline (a diagnostic heuristic, not a mission-completion lower bound; `dps_budget.py`, `raid_geometry.py`).

| Class | Cases | Evidence | What it does not show |
| --- | --- | --- | --- |
| **Nominal time-budget pressure** | dev/0000 (1 unit, budget 1.20 x deadline), train/0010 (1 unit, 1.17 x) | One unit with nominal 26.9 dps needs 107.7 s to kill a 2,900 hp factory, plus 37 to 45 s travel, against 120 and 130 s deadlines. Observed damage fits: update 32 reaches 0.90 target damage in dev/0000 with 0 loss; slope 86 reaches 0.97 in train/0010 with 0 loss. | Firing range shortens required travel; travel and firing may overlap; an immediately ready first shot invalidates a general HP/DPS kill-time bound. Armor/accuracy also matter. These rows do not prove impossibility. |
| **Lost force before the target** | train/0000 (1v5), 0002 (9v28), 0016 (3v12), 0022 (8v17) | Every non-passive actor loses 100 percent with 0 to 0.01 target damage (train/0022 update 37: 0.73 damage, still 100 percent loss). Time budget 0.12 to 0.54 of the deadline, so time is not the limit. | Whether any plan could win: there is no feasibility oracle or scripted reference in the available evidence. Unit counts or value ratios alone do not decide it (train/0020 and train/0018 are won at similar ratios). |
| **Timeout without pressure** | dev/0002, train/0004, 0012, 0014, dev/0004 (four of five actors) | Run to the horizon with target damage mostly 0 (update 32 reaches 0.38 in dev/0002) and loss 0.36 to 0.96, often with 5x numerical superiority (dev/0004 110 v 22, train/0014 75 v 15; enemy value ratio 0.86). | Where the force dies or stalls (en route, at the target, to a stall). Needs captures. |
| **Solved by some actor** | train/0006, 0008, 0018, 0020; dev/0004, 0006 | Update 32 confirms train/0006, 0020, dev/0004, dev/0006 (four); update 37 confirms train/0006, 0008, 0018, 0020; bootstrap and slope 64 three each. | The sample is 16 cases; the differences between actors are one to two cases each. |

Late arrival: even the slowest unit's straight-line travel is at most 45 percent of the deadline in every case (`raid_geometry.py`; a lower bound that ignores terrain and formation spacing). Lateness is therefore not forced by geometry in any case; it can still arise from formation and path execution, which the compact data cannot show.

Evidence loss (below): one row. Policy and formation execution failures cannot be separated from force-loss and stall causes with compact results; the three paired captures contain decisions, but none is a stalled or force-loss Raid.

## Q2: fresh train/0018 (update 32 destroys the factory, reports `evidence_unavailable`)

Traced from the capture bundle (`trace_kill_evidence.py`, `trace_target_visibility.py`):

- The target (leglab, id 4,294,967,374, stationary at (4784, 1856)) is in line of sight from tick 3,416 to 3,792, then a **Ghost** contact with exact position (error 0). Its referee health falls 2,343 to 1,231 to 396 between ticks 3,928 and 3,936 and the entity is gone by tick 4,032. The nearest own unit is about 600 units away through that interval.
- The adapter delivers a `WitnessedDestruction` only for deaths observed in line of sight (`evidence.rs`: `world.take_witnessed_destructions`). No destruction event for the target appears anywhere in the actor's feedback; the only destruction events in the window are for other units. The Destroy report keeps `Feasibility::Unknown` and the code states the rule: "A missing contact is not evidence of death ... no legal enemy death notification" (`brains/platoon.rs:92-96`). At the deadline it closes as `EvidenceUnavailable` (`:107-121`), which is the same terminal reason every unfinished Destroy receives.
- Bootstrap, on the same case, confirms at tick 4,332: it fought closer and had sight of the target at its death.
- **Contract conclusion:** the existing evidence contract explains the result; this is the designed conservative behavior, not an engine defect.
- **A legal signal the actor ignores.** The Ghost contact disappears from the actor's contact list at tick 4,052 (present at 4,048). MiniBAR keeps a ghost of a *living* building indefinitely and removes a *dead* ghost only when a friendly unit gets line of sight to that position (`world.rs:2097-2141`: "Dead ghosts are removed only by a position-LOS recheck, never radar"; the building ghost test at `world.rs:6288` keeps an exact position). So the vanished Ghost of a stationary structure is a legal, engine-faithful observation that the structure is gone, 20 ticks after the physical death in this case. The platoon code does not consume it. Reading it would be a **new evidence rule that needs its own qualification**; it must not be applied to mobile or never-LOS-identified contacts, and the confirmation tick would be the removal tick, not the death tick.
- Also: in this run two long-range units (range 950) came within 90 to 131 units of the empty site by tick 5,400 and still no evidence formed; this confirms the actor had no other channel.

Not established: whether the 4,052 removal is the only way a structure Ghost can leave the contact list in every catalog and sensor configuration (checked in `world.rs` only), and whether an inference rule would ever confirm a kill that did not occur (for example a rebuilt structure with a new id). No claim of a defect or a relabeling.

## Q3: update 32 versus slope 86, using matched Raid cases

Per-actor Raid profile (`actor_profile.py`; 16 cases each):

| Actor | Confirmed | Lost-force | Timeout | Mean loss | Mean target damage | Cases with damage >= 0.5 | Passive* | Median issued actions |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Bootstrap | 3 | 4 | 9 | 0.63 | 0.28 | 4 | 1 | 888 |
| Update 32 | 4 | 5 | 7 | 0.59 | 0.40 | 6 | 1 | 940 |
| Update 37 | 4 | 4 | 8 | 0.50 | 0.30 | 5 | 3 | 1018 |
| Slope 64 | 3 | 5 | 8 | 0.60 | 0.29 | 4 | 0 | 768 |
| **Slope 86** | **0** | 2 | **14** | **0.30** | **0.08** | **1** | **7** | **598** |

*Passive: loss under 10 percent, target damage under 5 percent, not a success.

Matched cases: update 32 beats slope 86 on dev/0004 and dev/0006 (slope 86 times out with loss 0.36 and 0.00 and no target damage), train/0006 (slope 86: loss 0.04, damage 0, runs to the 7,500-tick horizon) and train/0020 (slope 86 loses its only unit against 2; four other actors finish at about tick 1,310). Slope 86 never beats update 32 on a goal; it beats it on loss in train/0004 (0.55 v 0.63) and train/0012 (0.07 v 1.00) while achieving 0 target damage in both. Its low pooled loss therefore comes mostly from not engaging, so the pooled-loss component of the ranking rewards it; the review's rule of ranking confirmed goals first is what prevents it from being picked.

Mechanism, not established: no policy or decision trace exists for the slope runs (compact `evidence: metrics`). The platoon plan timeline of the paired captures shows update 32 alternating Pincer staging and Direct approach every 60 ticks early in train/0018 (bootstrap Screen then Direct), but plan choice for slope 86 is unobserved. A reward-side hypothesis (not tested): for an unqualified Raid, `resource_value_v1` pays `12 x` surviving value fraction and at most `20 x` retained target damage against `1000` for a qualified goal (`reward.rs:369-373`, description at `:503`). With success probability under about 2 percent on a hard case, preserving the force outscores trying; at the observed 19 to 25 percent confirmed rate it should not. Passivity may arise from sparse success, not from the reward formula alone.

## Q4: smallest bounded experiment, acceptance declared before collection

The evidence does not identify a training-side lever that would raise Raid success, and the review is right that no reward or hyperparameter change is justified. The smallest steps that follow from what was found:

1. **Nominal time-budget diagnostic (no native episodes).** Label the two fresh cases whose full-distance travel plus nominal HP/DPS estimate exceeds the deadline. This is a heuristic pressure label, not proof that no actor can win and not authority to reject generated cases. A sound feasibility rejection would require a separately reviewed bound accounting for firing range, travel/fire overlap and initial shot timing. Preserve the frozen campaign and report the label alongside outcomes, including counterexamples.
2. **Passivity monitor (no new episodes).** Add to the per-checkpoint review: Raid confirmed rate, passive Raid fraction (loss under 10 percent, damage under 5 percent, failed), median issued actions. Rule to declare now: a checkpoint is ineligible when its Raid confirmed count is below bootstrap's and its passive fraction is at least twice bootstrap's on the same cases. Slope 86 meets this on the fresh set (0 v 3; 7 v 1 passive).
3. **Six-capture diagnostic (needs root's native budget, about 0.8 GB at the observed 0.13 GB each).** Capture update 32 on the four force-loss cases (train/0000, 0002, 0016, 0022) and two timeouts with strong numerical superiority (train/0014, 75 v 15, and dev/0004, 110 v 22, which have compact results only so far), with `policy_trace` on. Pre-declared outputs per case: tick and place of first loss and of first target damage, losses before first target damage, plan timeline, and whether the force reached engagement range. Acceptance: each case is classified into en-route loss, at-target loss, stall, or too late, with counts, and no actor-completion or reward is changed. Add two slope 86 captures on train/0006 and train/0018 to test the passivity reading with the plan timeline.
4. **Evidence rule qualification (separate, low priority).** One row in 80 does not justify spending effort before the above. If pursued: a pure unit-test fixture first (structure Ghost removed with own LOS at a known site, a mobile contact vanishing, a structure whose Ghost is replaced), then one native confirmation with train/0018 under `destruction_evidence` witnessed, with the removal-tick rule opt-in. Existing opt-in `maintain_target_sight` (ACH-1027) addresses a related symptom and remains separate.

Controls for any future collection: same scenarios, seeds and frozen native runtime; Defend must stay at 15 to 16 of 16; valuable-unit preservation by pooled loss and per-case loss must not worsen versus update 32; scouting and evasive scouts stay off; a tradeoff is not a win by dropping a case or an unlost unit.

## Limits

- Compact results have no decisions for four of five actors; captures cover only bootstrap and update 32 on three cases (the rescued 4 v 15 Raid, the evidence case train/0018, and the first common successful Raid), none a force-loss or stall.
- Time budgets use nominal damage per catalog (damage x projectiles x burst / reload) and straight-line travel; they ignore accuracy, armor classes, range closing, travel/fire overlap, initial shot timing and defenders. They are nominal diagnostics, not certified mission-feasibility bounds.
- The ten never-solved cases are a sample of 16 from one generator stream with a small count of distinct maps; the result is not a prevalence estimate for Raids in general.
- I did not run or modify any code in the repository; the dead-ghost removal reading is from source (`world.rs`) and the observed capture timeline, not a dedicated test.

October 30 review correction: unsupported universal time-infeasibility language above has been replaced by a nominal diagnostic interpretation. No active generator rejection gate was found. Original frozen scenarios, raw outcomes and diagnostic scripts are unchanged.
