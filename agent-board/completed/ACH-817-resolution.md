# ACH-817 review resolutions

One fresh whole-change review found an Important regional-position mismatch and one optional progress-display improvement. Root completed one correction pass; no second review is implied.

The boundary regression was reproduced before the correction: the referee counted a victim inside the region at step start, while the actor used its outside position at death. The native integration regression failed with referee success and actor `EvidenceUnavailable`.

The adapter now keeps exact, current LOS contact positions from its already supplied actor snapshot. A witnessed destruction gains optional `pre_step_position` only if the side and native tick match exactly (`snapshot.tick + 1 == event.tick`). Radar, sonar, remembered, ghost, uncertain, stale and wrong-side contacts cannot fill this field; no authoritative lookup or referee input is used. Core Attrition evaluates this prior legal position, preserving the existing referee's step-start membership convention. Exact-target Destroy still uses victim ID/event tick and can succeed without a prior contact sample. Actual death position remains in the event for diagnostics.

RED/GREEN: the real moving-victim boundary episode now has matching actor/referee completion; both crossing directions and absent prior-position cases pass in core tests. Adapter tests cover side/tick/visibility provenance and separation of actual death versus prior position. A victim first seen only at death remains conservatively unconfirmed for Attrition; this is a documented evidence limit, not a changed referee goal.

Optional partial Attrition progress is deferred: this change establishes correct completion and preserves existing unresolved-progress output until sufficient accepted losses exist. It does not introduce a learned input or alter the action mask.

A separate coordinator check corrected direct native `destroy_entity` timestamps to the current tick while retaining the post-step timestamp for combat batches. The native helper watched that regression fail and then pass, reran 514 library/2 binary tests and regenerated the portable patch.

Visible browser qualification caught one reporting label: accepted witnessed proof retained the default Heuristic basis. Root added a failing report-basis assertion, set the accepted proof to the existing Rule basis, and verified the corrected label in the ordinary replay. Final workspace, strict checks, native controls and browser evidence are in the [results](../../design-docs/ACH-Witnessed-Destruction-Results.md).
