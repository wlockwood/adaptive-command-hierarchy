# ACH-1278: Coordinate resource admission across training profiles

Status: DONE / ROOT REVIEWED. Owner: Codex root / integration. Priority: P1.

## Root closure, November 13

Root integrated the launcher hook and canonical-anchor forwarding. Ten actual
launch-function lifecycle/routing tests use fake workers; 26 service tests and
32 launcher/profile-preparation tests also pass. Constructor or cleanup ambiguity
retains the claim; no-worker preparation failure releases it. Check-only remains
nonmutating. Unconfigured frozen launches require a shared configuration or
ACH_CODE_ROOT; the checkout launcher forwards that anchor. Future script closure
includes the claim service. The host ceiling is max(logical CPU count, declared
profile workers), a declared cooperative limit, not measured utilization. The
archived hook patch records its origin and has already been applied. No real
profile, active campaign, capacity registry or external process was modified.

Root combined verification: **218 tests passed in 19.073 seconds**. The current
analyzer and auditor each ran with child creation/networking blocked into new
review outputs; before/after SHA256 inventories match all 7,502 campaign files
and 317,517,347 bytes. Scope is source/tool qualification, not Native training,
policy improvement, promotion or reuse of a spent allowance.

Next action: none for this accepted delivery. Later experiments remain separate.
Blocking dependency: none at the delivered scope.

## Earlier delivery and review history

## Root integration, November 13

Root claims `tools/resilient_training.py` and new
`tools/test_resilient_resource_integration.py` for the launcher hook. ACH-1277
is READY and has no source owner. The separately reviewed claim service remains
unchanged. Next action: test the actual launch function with disposable fake
owned workers, integrate the hook and rerun preparation/claim checks.
Blocking dependency: none. No live profile, campaign or process is controlled.

## Earlier delivery and handoff

Claim (new files only): `tools/training_resource_claims.py`, `tools/test_training_resource_claims.py`, `agent-board/ACH-1278-report.md`, and a launcher-hook patch file `agent-board/ACH-1278-launcher-hook.patch` (patch only; no edit to `resilient_training.py`).

Next action: implement a bounded local resource-claim service and fake-process
tests for simultaneous launch requests from different profiles.

Blocking dependency: none. Follow the [wave boundaries](../ready-work-2026-11-12.md).

Current [profile launches](../../tools/resilient_training.py) serialize one profile;
different profiles can still claim the same CPU/disk capacity. Own a new
`tools/training_resource_claims.py` and its tests. Deliver a narrow launcher-hook
patch for root/ACH-1277 integration rather than overlapping that source owner.

Represent declared worker ceilings, remaining output reservations, volume
identity, owner identity and release receipts. Admission must account for other
valid claims without summing shared frozen files repeatedly. Unknown ownership
fails safely; a reused PID or old timestamp does not authorize stealing a claim
or killing a process. Explicit operator overrides must be visible and bounded,
not silently disable existing campaign limits.

Acceptance: two concurrent fake claimants cannot overbook declared capacity;
separate volumes, multiple profiles, clean release, crash ambiguity, PID reuse,
and insufficient free disk are tested. The service creates no native work and
changes no current reservation/profile. Document the integration point and the
difference between a capacity reservation and measured CPU utilization.

## Delivery (Nov 13)

Delivered `tools/training_resource_claims.py`, `tools/test_training_resource_claims.py`,
[launcher-hook patch](ACH-1278-launcher-hook.patch) and [report](ACH-1278-report.md).
Coordinator reran `python -B -m unittest test_training_resource_claims` from `tools/`:
24 tests OK; `git apply --check` of the patch passes against the current untracked
`tools/resilient_training.py` (sha256 `fbee0ec4...96c8e`, unchanged). New files only;
no `resilient_training*.py` edit. Synthetic/disposable workers only. Source test, not
training health. Unverified: hook inside a real `launch_profile` run (only
`resource_claim()` exercised on a scratch copy); Linux `/proc` start-token branch and
network/junction volumes untested; reservation is the full output cap (conservative);
cooperative only. Host ceiling `max(cpu_count, campaign workers)` is a Root decision.

**Next action:** Root review; integrate the patch with ACH-1277's claim on
`resilient_training.py` (re-check the sha256 first).
**Blocking dependency:** Root review and ACH-1277 source ownership.

## Independent review and cleanup repair (Codex review_queue_20261113, November 13)

Independent service accepted; **keep REVIEW for shared launcher integration**. Reviewed admission serialization, per-volume accounting, conservative ambiguous owners, PID-reuse handling and bounded overrides. Found unconditional context-manager release could drop capacity while owned cleanup was unknown. Added two red-to-green tests and a `release_when` confirmation predicate: worker-owning integrations release only on exactly `True`; ambiguity or predicate failure retains the claim for explicit recovery. Revised [launcher hook](ACH-1278-launcher-hook.patch) starts with no-worker proof, marks uncertainty before construction, and confirms it only after `owned.stop()` and `owned.cleaned`. `python -B -m unittest discover -s tools -p test_training_resource_claims.py`: **26 passed** (previously 24). Patch check passes; the shared launcher itself was not edited. Root must apply/review the hook in the ACH-1277 window; host ceiling policy remains the report's explicit decision. No real claim or campaign was read or changed.


## Final independent integration acceptance (Codex review_queue_20261113, November 13)

Accepted at source/portable-worker scope. Independently inspected actual `resource_claim` and
`launch_profile` integration, owner/cleanup lifecycle, frozen script closure and canonical registry
routing. Ten actual-launch/routing tests pass after the unconfigured fixture explicitly isolates
configuration discovery; 26 claim-service tests, eight launcher preparation tests and 24 profile
preparation tests also passed. All children were disposable fakes; no real worker, claim, profile
or campaign was modified or launched.

Check-only does not claim or prepare; preparation failure releases the known no-worker reservation.
Constructor or cleanup ambiguity retains the claim, and only `owned.cleaned is True` allows release.
The source-to-frozen launcher preserves/provides canonical ACH_CODE_ROOT. Direct unconfigured frozen
launch refuses implicit profile-local registry selection. Distinct frozen helper locations therefore
resolve the same registry under the same canonical anchor. Existing frozen profiles remain unchanged.
The host worker ceiling max(cpu_count, declared campaign workers) is the explicit existing policy;
reservations represent declared capacity, not measured CPU utilization. Live training remains outside
this acceptance and requires its separate frozen preflight and authority.
