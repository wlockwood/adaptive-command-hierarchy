# ACH-302: Target protection correctness review

One fresh read-only review of the target-protection and contested-fixture changes, layered on the existing inspector implementation. The coordinator owns subsequent fixes and final qualification; this report does not imply a second review pass.

## Important finding

**I1 / P2 — Retargeting DEFEND does not record abandonment of the original asset.** In `crates/ach-core/src/missions.rs:73`, the abandonment test checks only whether the replacement mission kind changes. Accept DEFEND for stationary friendly asset A, then submit the same mission ID with a higher revision, keeping DEFEND but changing both `target` and `ProtectUntil.target` to another valid friendly asset B. The new order is accepted, while A's closure is `Canceled / Superseded`. Protection of the designated original asset has been abandoned, so the old closure should instead be `Failed / ProtectionAbandoned`, as required by ACH-301. Include a changed protected target in the abandonment condition; keep an unchanged-target revision as an ordinary supersede. Add a focused regression for both cases.

## Other reviewed behavior

- The acting core checks only legally observed own asset state. A missing, inactive, or destroyed exact identity fails protection; an identically placed replacement cannot satisfy it.
- Protection is evaluated every actor tick, independent of the normal platoon cadence. Combat-force loss does not by itself fail asset survival, and automatic preservation behavior cannot revise DEFEND into WITHDRAW.
- The native run horizon uses the later side deadline, while survival is latched at the protection deadline. Later destruction cannot rewrite that earlier result. Zero bot deadlines are rejected before execution.
- Named protection targets must be own stationary noncombat assets within authority; named RAID targets require an initial legal contact and are not exposed from hidden enemy world state.
- The shared-target fixtures use the same asset and deadline for survival versus destruction. All thirteen fixtures have native advance/engagement regression coverage rather than relying on mission labels.
- Legacy action-only reconstruction remains separate from starting a new unnamed DEFEND episode.

This review used source and regression-test inspection. The coordinator owns execution of the full Rust suite, browser checks and release scenario sweep. No claim of capture support is made: the current MiniBAR episode path does not implement enemy ownership capture.
