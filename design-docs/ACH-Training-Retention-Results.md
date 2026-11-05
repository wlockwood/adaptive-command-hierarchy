# Long-run training and bounded history

Implemented the [accepted retention specification](ACH-Training-Retention-Spec.md)
and [implementation plan](ACH-Training-Retention-Plan.md). The new launch profile
is `runs/hybrid-ready-retention-v1`; its 24-hour readiness check passes with 32
slots and October 28 pipeline version 45 as the selected actor. No extended
training or existing-run cleanup was started. See the
[launch, storage and pin guide](../docs/TRAINING-STORAGE.md).

The previous eight-hour request stopped after 3h24 at its 12 GiB artifact cap,
with about 10.2 GiB of raw experience. Both previous launches also restarted an
older initializer. New managed runs reclaim durably consumed/stale experience,
compress retired generated inputs, and select evaluated learned weights from
their completed lineage. Actor warm starts reset critic/Adam; exact in-session
resume retains optimizer state and the original absolute deadline.

Completed managed history compacts automatically, preserving three recent
sessions' small diagnostics, selected models, original evaluation evidence,
frozen inputs and saved replays. Full-run pins prevent reclamation. Defaults are
4 GiB working, 12 GiB session, 20 GiB managed history and 10 GiB actual free disk.
Limits remain finite; pins or protected evidence can cause a recorded stop.

Focused verification passed **168 tests**: 105 training retention/history/source/
storage/progress tests, 57 hybrid controller/registry/scheduler/launcher tests and
6 preparer tests. Regression coverage includes durable-commit authority, pending
input protection, atomic-file races, Windows sharing retries, crash replay,
archive recovery, pins, lineage and full-panel source validation. Independent
source review found no remaining material issue after fixes; it did not execute
native work.

Two new native qualification sessions used at most four slots, with prospective
limits recorded in [the qualification contract](../runs/ach-1135/qualification.json):

| Session | Budget | Batch commits | Pipeline commits | Raw experience reclaimed | Outcome |
| --- | --- | --- | --- | --- | --- |
| 1 | 90 seconds | 24 | 39 | 158,570,812 bytes | Normal deadline, exit 0 |
| 2 | 140 seconds | 30 | 44 | 171,289,083 bytes | Interrupted at pipeline 11; exact resume to same deadline, exit 0 |

Neither session reported failed jobs or disabled branches. They retained about
61 and 67 MiB respectively, including two and four still-referenced raw payloads.
All 52 generated-case archives were independently unpacked and hash-verified:
40,169,029 original bytes compressed to 1,860,353 bytes. Warm actor hashes matched
the selected source exactly. These small-force smoke sessions qualify workflow
and recovery, not day-scale throughput, strength improvement or universal disk
bounds. The later scalar-label preview fix was tested with fixtures and real
read-only previews; no additional native session was used.

[Preservation verification](../runs/ach-1135/verification.json) passed 128 hash
checks against previous campaign metadata, frozen inputs and qualified profile
data. Old frozen scripts were not rebound. Current tool bindings were published
only in the new prepared profile. The defense-budget study, native simulator and
shared Cargo caches were outside this work's mutation scope.

Exact old-run cleanup previews are saved under `runs/ach-1135/preview-oct27.json`
and `runs/ach-1135/preview-oct28.json`; they are **not applied**. They identify
8.298 and 10.239 GiB reclaimable respectively, retaining 10 and 9 selected models.
The combined estimate is **18.537 GiB**; see the
[cleanup summary](../runs/ach-1135/cleanup-summary.json). Applying one
exports and verifies kept evidence, retires the old controller and loses full-run
resumability. Old unmanaged runs never enter automatic cleanup merely because
they are old. The compact-history reader validates original evaluation evidence
and keeps retained actors usable as future warm-start sources.

This remains single-platoon whole-match PPO. It does not enable construction
training, multiple-platoon learning, streaming games or production promotion.
