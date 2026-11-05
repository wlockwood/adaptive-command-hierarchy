# ACH-1056: qualify high-ground Raid completion evidence

Status: RETIRED. Root reviewed November 2, 2026; historical notes follow.

Remaining action: Either declare/collect the single frozen learned-policy high-ground-raid-a seed751 capture under a new native budget and classify death-tick evidence, or explicitly retire the unresolved diagnosis. First locate original frozen input/compact-row identities; do not recreate consumed evidence. Keep both excluded mirrors/failed attempt unchanged.

This is the current review disposition. Earlier status, owner and source-window notes below are historical; preserve frozen evidence and obtain a new bounded contract before additional native work.

---

Owner: Claude, READY for independent analysis after ACH-1052, 2026-10-23.

ACH-1055's frozen learned initializer kills the high-ground-raid-a target at tick 4276 with 14 own losses, but the actor does not complete and the trainer records `actor_referee_disagreements`. The corresponding baseline row is in `runs/ach-1055/campaign/runs/seed127/safe-tempo-reference.json`; frozen scenario/catalog/map/model and trainer are under `runs/ach-1055/inputs`. The original 86-cell attempt is preserved and retired; revision 2 excludes both high-ground Raid mirrors from search while retaining them as diagnostics. Other six terrain and ten scale cases remain in the bounded campaign.

Determine whether this is a legitimate unwitnessed kill, missing legal explosion/wreck evidence, delayed reporting, or incorrect objective/actor accounting. A referee success is not proof of actor knowledge. Do not fix it by granting hidden death or global enemy state. Distinguish target-specific LOS from any enemy contact, launch evidence from impact, and observer knowledge at the destruction tick from later observations.

Start with source/recorded-evidence analysis and an independent report in a new file. The current compact trainer rows do not include the necessary per-tick visibility evidence; report unknowns rather than inventing them. Propose a bounded single learned-policy replay on root's current frozen runner if needed; coordinate that native capture and disk budget with root first. No Cargo, new cache, shared source edits or training promotion in this analysis task. Preserve the original high-ground cases and failed evidence. Consider whether existing maintain-target-sight behavior or terrain/LOS-aware positioning is needed before this family is useful for search; changes would require a new declared arm.

## Tracking summary (2026-10-24)

Status: REVIEW / ANALYSIS DELIVERED, ONE REPLAY NEEDED TO CONFIRM (2026-10-25). Owner: Claude.

[High-ground actor completion](ACH-1056-high-ground-completion.md); report: [ACH-1056-report.md](ACH-1056-report.md); scripts: [ACH-1056-witness-geometry.py](ACH-1056-witness-geometry.py) (witness region, plus `--validate` against a capture). Read-only: no native call, no ach-workspace Cargo, no shared-source edit; original cases and failed evidence untouched.

- Ruled out: a late kill (mission window 0 to 4500, success 4276). Not found: an accounting error (referee omniscient by design; actor needs a `WitnessedDestruction` built from line of sight at the death tick).
- Computed and validated (1,497 of 1,501 frames of the baseline capture agree with the engine's recorded visibility, none missed): the target is an armlab on a plateau at ground 160; every position from which any own unit type could see it is on the plateau top within 364 to 430 of the target, none on low ground. Armart (range 710, sight 364) and Rocketeers (475, 380) can kill it from beyond their own sight. A referee success with `actor_not_completed` is therefore the expected result of an unspotted kill.
- Unproven for the learned run: positions and shooters at tick 4276 are not in the trainer rows. One full capture of the learned policy on `high-ground-raid-a` seed 751 (root's window, about 80 MB) plus the death-tick analysis in the report settles it.
- The ACH adapter drops all Feature entities, so the target's globally disclosed wreck never reaches the actor; a separate wreck-based evidence mode is a possible declared arm, not a fix. The two mirrors should stay excluded from search as revision 2 has them.


## Root review November 2, 2026

RETIRED, unresolved diagnosis. Root explicitly chooses the retirement option already described in the evidence classification: the retained learned compact row cannot distinguish a legitimate unwitnessed kill from missing delivery of witnessed evidence. The baseline geometry supports plausibility only. Both mirrors remain excluded from search; late kill is excluded and no accounting error was indicated. Input-location/hash research is complete; no new reproduction is requested or authorized. Preserve the failed86-case attempt, archive and all original inputs/receipts. See [current review](../../runs/ach-1195/review-terrain-rescue.md). Retirement is not a demonstrated root cause or a behavior repair.


## Root closure November 2

See [review and remaining gates](../../design-docs/ACH-Board-Review-2026-11-02.md). No model is promoted; native benefit/qualification and source correctness remain distinct. Old failures and exhausted contracts are preserved.
