# ACH-1029 report: scout integration review (closed as superseded)

Owner: Claude, 2026-10-23. Read-only; no source, build or native work was done for this ticket.

The ticket asked whether integrating the ACH-1011 explicit reconnaissance/chaff layer addresses early loss of short-range observers while preserving authority and old behavior. That question has been answered by work done since it was written, so the audit is closed with a pointer to the evidence rather than a new patch review:

- **Integration is done and default-off.** [ACH-1032](ACH-1032-integrate-evasive-scouting.md) ported the controller using the actor's effective `own_sight_ranges` (no duplicate `CombatProfile.sight_range`), explicit parent-issued jobs bound to named spawns (nothing is inferred from cost, role or unit id), epoch-safe cancellation, and verified default parity (148 exact comparisons).
- **Does it address the cause?** Yes for survival, with a cost. Across the 68 exposed cases, [ACH-1034](ACH-1034-report.md) measured the Flea lost in 54 of 54 cases without a job and 0 of 54 with a fixed-orbit reconnaissance job.
- **Contraindications that stand:** the job layer alone cost 4 of the 40 historical successes (52 to 50 goals overall) and raised metal lost 16%, so it must stay opt-in; the earlier "jitter" benefit is still unshown (ACH-1032 found jitter lost a previously successful Raid); scout survival does not by itself prove contact freshness or unique-information value (ACH-1035 measures target-specific gaps, not per-observer credit); old survival numbers were under older stats and do not qualify today's behavior.
- **Remaining integration risk:** the scenario-level job is named by spawn (`recon-side-0`), so scenarios without that spawn simply have no scout job; there is no automatic designation, by design.

No further action requested. The Flea starting position in the frozen scenarios (inside the enemy envelope) remains a scenario property, not something this layer changes.
