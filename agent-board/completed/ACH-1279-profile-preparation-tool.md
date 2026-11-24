# ACH-1279: Make frozen training profiles reproducible from a command

Root accepted November 13 after independent per-ticket review and focused
validation. This closes the stated source/tool/report scope only; actual
training, tactical usefulness and separate integration gates are not promoted.


Status: DONE / ROOT REVIEWED. Owner: Claude board_1279. Priority: P1.

Claim (new files only): `tools/prepare_resilient_profile.py`, `tools/test_prepare_resilient_profile.py`, `agent-board/ACH-1279-report.md`, `agent-board/ACH-1279-cli-hook.patch` (patch only).

Next action: inspect the prepared-profile schema and implement a new profile
preparer with construction-only tests and explicit input/output arguments.

Blocking dependency: none. Follow the [wave boundaries](../ready-work-2026-11-12.md).

Read [current launcher](../../tools/resilient_training.py),
[readiness record](../../docs/UNATTENDED-TRAINING-READINESS-2026-11-12.md), and
[storage routing](../../tools/ach_data_paths.py). Own new
`tools/prepare_resilient_profile.py` and tests; deliver shared CLI hooks as a
patch. Do not replace any existing profile or repeat its calibration.

Freeze the complete local helper dependency closure, trainer/build provenance,
catalog/pools/initial actor, matching calibration, declared work supply, worker
allocation and output capacity into a NEW package. Report original versus
copied paths and hashes. Refuse incomplete/mismatched calibration and profiles
that cannot supply the requested duration within their bounds. Preparation must
never execute a trainer or manufacture a calibration from timing guesses.

Acceptance: temporary fixtures cover missing imports, moved source paths,
mutation during copying, existing destination, worker/panel mismatch, and finite
capacity checks. The generated profile passes the existing read-only checker
with fake valid inputs. Document reproducible preparation and explicit launch
as separate actions; old frozen profiles remain byte-identical.

## Delivery (Nov 13)

Delivered `tools/prepare_resilient_profile.py`, `tools/test_prepare_resilient_profile.py`,
[CLI-hook patch](ACH-1279-cli-hook.patch) and [report](ACH-1279-report.md). Coordinator
reran `python -B -m unittest test_prepare_resilient_profile` from `tools/`: 24 tests OK;
`git apply --check` passes for this patch and for the ACH-1278 patch against the
unchanged `tools/resilient_training.py` (sha256 `fbee0ec4...96c8e`). Delivering agent
reports the two patches also apply together in either order. New files only; synthetic
fixtures only; no trainer, real profile or calibration was run or touched. Source test,
not training health.

Limits: calibration truth is unverifiable (completeness/provenance/hash only); static
import closure misses dynamically built names; preparer adds rules the launcher lacks
(requires `max_update_seconds`, `fixed_bytes_per_lane`, workers divisible by slots,
trainer named `ach-train.exe`); it imports `parser`, `settings`, `profile_arguments`,
`capacity_problems`, `profile_report` from `resilient_training` and must follow ACH-1277
changes. The patch makes the preparer part of every future frozen helper closure.

**Next action:** Root review; apply the patch alongside ACH-1277/ACH-1278 integration
(re-hash `resilient_training.py` first).
**Blocking dependency:** Root review and ACH-1277 source ownership.

## Independent review (Codex review_queue_20261113, November 13)

Accepted the independent preparer and its integration patch as the requested source delivery. Reviewed closure discovery, build/calibration binding, before/after copy hashes, rollback/new destination guards and real read-only checker use. `python -B -m unittest discover -s tools -p test_prepare_resilient_profile.py`: **24 passed**; `git apply --check agent-board/ACH-1279-cli-hook.patch` passes against the current launcher. The standalone CLI is usable without applying the convenience hook. Launcher wiring remains root/ACH-1277 owned; no existing profile, calibration or trainer was executed or changed. Root may archive the preparer task with that integration limitation retained in its report.
