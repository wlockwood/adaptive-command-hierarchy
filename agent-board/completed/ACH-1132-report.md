# ACH-1132 report: construction-risk integration review

Reviewer: Claude. Review only: pure source reading plus one read of the frozen catalog `runs/ach-1126/ridge-rolling-qualified/inputs/catalog.json`. No Cargo, no native call, no source edit. Files read in full: `risk_runner.rs`, `construction_risk_facts.rs`, `construction_risk.rs` (decision section), the monitor/priority code in `adaptive_runner.rs` (792-960, 1030-1130) and the deadline loop in `runner.rs` (~700-745). Line numbers are the current on-disk lines.

## Findings, most important first

### 1. Medium: no weapon in the shipped catalog can ever count as cover (including the builder's own)

`construction_risk_facts.rs:388-394` skips any weapon with `turret_yaw_speed > 0` or `turret_pitch_speed > 0`. In the frozen catalog all 7 automatic weapons have a positive yaw and/or pitch speed, so all are skipped:

| unit | yaw | pitch |
| --- | --- | --- |
| armcom | 300 | 390 |
| armllt | 300.07 | 200.04 |
| armflea | 450 | none |
| armpw | 300 | 300 |
| armrock | 130 | 180 |
| armwar | 200 | 200 |
| armguard | 30 | 45 |

Failure case: the target scenario, a commander finishing an LLT under scout pressure. `observe` returns `self_dps = 0` and `cover = []` for every real contact set, so `host_risk_decision` (`risk_runner.rs:341-347`) never adds the constructor as cover. Friendly turret cover cannot help either. The turret aim-cone branch in `cover_weapon` (`construction_risk_facts.rs:507-532`) is unreachable for these weapons. The pure tests pass only because they supply cover directly or need none (`risk_runner.rs:598-613` finishes against one `armflea` without cover).

Direction is safe: it only makes the policy more conservative, and the survival fence is unaffected. But the benefit the task is meant to deliver (commander and nearby defenses suppressing light harassers) is silently off in every run, and the qualification would not show why. Either record this as an intentional "cover disabled" decision, or model slew time. The time to align is `angle / turret_yaw_speed` plus reload, and cover counts only if that is shorter than the finish horizon. Add a test that uses a real `armcom` and `armflea` definition, not hand-built `RiskCover`.

### 2. Low-Medium: initial salvo is discounted by suppression in the priced path

`risk_runner.rs:216-219` folds each threat's initial salvo into its DPS (`dps += salvo / horizon`). `construction_risk.rs:294-301` then charges `dps * alive`, where `alive` is cut to the cover kill time. A threat killed after `t` seconds is charged `salvo * t / horizon`, not the full salvo it already fired at t=0.

Example: horizon 20 s, a 150-damage salvo, cover kills the threat in 1 s. The model charges 7.5 damage where the unsuppressed fence counts 150. The continue-damage and the 0.25 HP term (`risk_runner.rs:397`) and the project-loss term are all underpriced, which can flip `Withdraw(Priced)` to `Continue(Priced)`.

The hard fence (`risk_runner.rs:283-291`) uses no cover, so lethality is safe. The error is bounded by the 0.5/0.65 reserve, so it is a pricing bias, not a safety hole. Finding 1 currently masks it, because cover is never credited. Fix before enabling cover: charge each reaching threat's salvo in full and let cover suppress only the sustained part.

### 3. Low-Medium: `approved` is stale for up to 14 ticks and ignores pending cancellation

`risk_runner.rs:81` clears `approved` only on 15-tick monitor samples. `adaptive_runner.rs:1092` reads it every tick as `safe ||= current && owned && approved`. Failure cases:
- Approved at tick 30. At tick 31 a tank enters range, or the builder is hit below its reserve. Temporary high priority stays forced "safe" until tick 45.
- Approved at tick 30, deadline reached at tick 31. The overdue loop (`runner.rs` ~722) issues `CancelConstruction`, but `approved` still holds the job and the priority candidate check (`adaptive_runner.rs:1036-1041`) never consults `self.canceled`, so high priority and resource streaming continue to a project whose cancel is pending.

Bounded by 14 ticks and by the unchanged priority expiry, so low harm. Fix: store `approved` as `job -> tick` and accept only the current sample tick, and remove the job when it is inserted into `self.canceled`.

### 4. Low: the lease clock runs while unengaged

`risk_runner.rs:299-305` creates the lease on the first engaged approval and it is never reset or paused. `construction_risk.rs:444-446` expires it by wall-clock ticks. Failure case: one scout brushes the site at tick 100 (lease starts at 100); at tick 1000 an affordable pressure appears on the same job and the decision is `LeaseExpired`, abandoning a nearly complete turret. The lease test covers flicker only within the lease window. If the intent is "bound exposure", accumulate engaged ticks. If it is "bound the job's lifetime", document it. Not a safety problem.

### 5. Low: realized-rate window can be optimistic for up to 90 ticks after a stall begins

`risk_runner.rs:47-54` uses the average rate over a window of about 90-105 ticks, and the stall rule fires at `>= 90` (`risk_runner.rs:292`). Example: progress 0.80 to 0.88 over 60 ticks, then flat for 30 ticks. `remaining()` still reports about 4.5 s, so the fence horizon (`risk_runner.rs:215`) is 4.5 s instead of the 45 s cap, until the 90-tick rule trips. At most about 3 s of exposure, but the damage bound is understated meanwhile. Fix: take `remaining = max(window estimate, estimate from the last 30 ticks)` or treat "no progress in the last 30 ticks" as unbounded.

### 6. Low: `Blocked` escape turns pricing off

`risk_escape` returns `Blocked` when none of five home goals has a proved route (`risk_runner.rs:162`), when home is itself inside a threat disc, or when `own.speed <= 0` (127-129). `construction_risk.rs:474-476` then returns `Continue(NoEscape)` without comparing loss. "No proved route to home" is not "trapped". The 0.6 unsuppressed fence, 0.5/0.65 reserve, 90-tick stall, 35% health loss and 900-tick lease still bound it, so the worst case is up to 45 s of exposure under a sub-lethal bound. Record it as an accepted limitation or have the host also try routes away from the threat before reporting `Blocked`.

### 7. Low (qualification hygiene): all observation failures look identical

`risk_runner.rs:306-308` records "withdraw: invalid or unbounded observation" for any `observe` error. `prepare_bounds` also sets `valid = false` for a single automatic weapon with `reload <= 0` (`construction_risk_facts.rs:189-192`), which would silently disable the whole feature. I checked the frozen catalog: no automatic weapon has `reload <= 0`, so this does not happen now. Use a distinct reason string per error cause and add a test over the shipped catalog so a future catalog change is visible in the matched run.

## Checked, no defect found

- Salvo and retreat math (`risk_runner.rs:354-394`): `rate - alpha/h` recovers the sustained DPS, and for anonymous threats `prior + p*(worst-prior)` is consistent with the folded salvo. The same `clamp(0.001, 45)` is used at 215 and 355. The withdrawal term replacement at 392 correctly swaps the pure policy's death-risk term.
- Alignment of `threat_salvo_bounds` with `threats` (`construction_risk_facts.rs:296-300`, `349`): pushed together, skipped together.
- Builder fire is not credited in retreat: the host builds `building` with `self_dps = 0` and passes the constructor as continuation-only cover.
- Authority: `current_projects` match plus a live, inactive owned frame is required (`risk_runner.rs:208-212`). Leases and windows are dropped once a job leaves the live set (93-94). Deadline-expired (`Unresolved`) jobs have no window, so they fail closed at 292.
- Radar flicker: leases are keyed by job and `or_insert`, and the window uses ticks, so a vanished and returned contact does not renew either; covered by the existing test.
- Site reach uses `simulation.radius` (llt 16, mex 24, solar 25) while the old geometry uses `hypot(footprint)*8` (22.6, 45.3, 56.6). The shared `+32` margin closes the difference in all three, so this is not a gap.
- Stall boundary is `>= 90` at 15-tick sampling and is exercised at ticks 30 to 120.

## Missing tests to add with the fixes

Real catalog definitions through `observe` (finding 1); suppressed-salvo pricing (2); approval cleared on cancel and on the next tick (3); lease behavior after an unengaged gap (4); stall onset inside the window (5).
