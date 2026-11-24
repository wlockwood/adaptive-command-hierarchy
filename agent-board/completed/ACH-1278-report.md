# ACH-1278 report: cross-profile resource admission

Worker: Claude board_1278. Date: 2026-11-13. Status proposed: REVIEW (awaiting Root/ACH-1277 wiring).
Source tests below are not training health, qualification or permission to train.

## Files written (all new; nothing else touched)

- `tools/training_resource_claims.py` (service)
- `tools/test_training_resource_claims.py` (24 tests)
- `agent-board/ACH-1278-launcher-hook.patch` (patch only; `resilient_training.py` unmodified)
- `agent-board/ACH-1278-report.md` (this file)

The task page and `index.md` were not edited. `tools/resilient_training.py` is untracked in git,
so the patch is against the working file with sha256
`fbee0ec48eaf250e806799e7cca434181d50fc6f7942712050446a16a9596c8e`; re-check if ACH-1277 changes it.

## What the service does

A cooperative, single-host registry under `ach_data_paths.profiles_root()/resource-claims`
(`default_registry_root`; no drive is named, nothing is created until a service call locks it).
A claim records: profile, campaign, declared worker ceiling, per-path remaining output bytes with
volume identity (`st_dev`), shared frozen files keyed by identity, owner identity (pid, process start
token, host, instance), a secret digest, overrides applied, and timestamps.

- Admission (`ClaimService.admit`, or `hold` as a context manager) runs under the registry lock
  (reused `OutputLock`; atomic writes use `overnight_fixed_training.persist`). It sums all other valid claims'
  workers against the declared ceiling and, per volume, their remaining output bytes plus the
  new request plus the floor (default 10 GiB, matching the campaign manifest) against measured free
  space. A shared file key is counted once per volume however many claims name it.
- Release (`release`) needs the per-claim secret, writes `receipts/<id>.json`, removes the claim, and is idempotent.
  `update_remaining` can only lower reservations.
- Claims never expire. Old timestamps, heartbeats and reused PIDs grant nothing.
  The module contains no process-control code (a test scans its AST for kill/terminate/Popen/subprocess/signal).
- Owner states: `live` (pid + start token match), `gone`, `reused` (pid present, token differs), `unknown`
  (other host, no token, access denied). Non-live claims keep counting until `reclaim` with a typed
  `Attestation`: `confirmed_no_workers` always, plus `accept_unproven_owner` for `unknown`/`reused`.
  A `live` claim can never be reclaimed.
- A damaged/unknown/mismatched claim file makes admission refuse for everyone (fail closed); nothing is repaired or
  deleted. Unpublished `.tmp` writes are ignored and listed by `inspect`.
- Overrides (`OperatorOverride`) are typed, need operator + reason, and are bounded by
  `ceiling//4` extra workers and `floor//2` relaxed bytes. They apply only to the extent needed, never clamp
  silently (over-bound requests refuse), never cover duplicate-profile, shared-key conflict, ambiguity or ownership
  refusals, and can never let reservations exceed measured free space. They appear in `Decision.overrides_applied`,
  the claim file and the release receipt. They give later claimants no headroom. The claim's own declared workers
  (1..256) and byte limits are validated as before.

## Capacity reservation versus measured CPU utilization

A claim is a declaration: "this campaign may run up to N workers and write up to B more bytes". The registry
never samples CPU, never knows whether claimed workers are busy, and never throttles. An idle campaign still holds
its workers; unclaimed work is invisible. Disk free space is measured at admission, but only to test that declared
remaining reservations of all claims still fit; it is a gate, not a utilization meter. Callers that skip the
registry (direct `prepare`/`run`, other tools, non-cooperating processes) are not counted.

## Integration point

`agent-board/ACH-1278-launcher-hook.patch`: adds `resource_claim()` and wraps the existing `with OutputLock(launch.lock)`
block of `launch_profile` (frozen-entry branch only) in `ClaimService.hold`. Admission happens after the profile
report is ready and before `prepare`, so a refusal creates no campaign folder, and the claim is released in all exits.
Declared workers = `report['controls']['workers']` (the scheduler caps `running` at `controls['workers']`); output
reservation = `report['cap_bytes']`; shared files = none, because `fixed.prepare` copies trainer/catalog/pools/actor
into each lane's own `frozen/` (those bytes are really separate). Use `SharedFile` only for files physically stored once.

Decisions left to Root: the host ceiling in the hook is `max(os.cpu_count(), this campaign's workers)` so a lone campaign is
never newly refused (preserving current behaviour); replace with a configured declared host ceiling if wanted.
No CLI exposes overrides or reclaim; add flags deliberately if desired. The reservation is the full cap and is not
reduced as the campaign writes (conservative double count with already-written bytes); a launcher poll loop could call
`update_remaining`. Frozen closure: `script_closure` follows imports inside functions, so new profiles will freeze
`training_resource_claims.py` automatically; already-frozen profiles are unaffected.

## Commands and results

All run from `d:\code\BAR\adaptive-command-hierarchy\tools` with Python 3.10.11, `-B`.

- `python -B -m unittest test_training_resource_claims`: Ran 24 tests, OK (1.8-1.9 s), run 5 times in total, all OK,
  after fixing one test of my own (a drive-letter scan matched the word "SAFE:"; replaced by a regex).
- Mutation checks on scratch copies (module and tests copied to the scratchpad; real files untouched), 9 mutations, each
  caught by at least one test: no shared dedupe, no-op lock, PID-only liveness, no secret check, reclaim of live claim,
  unbounded override, no duplicate-profile check, ignored free space, ignored corrupt claim.
- Patch: `git apply --check -v agent-board/ACH-1278-launcher-hook.patch` from the repo root: OK;
  `patch -p1 --dry-run`: OK; `resilient_training.py` sha256 unchanged afterwards. Generated from a scratch copy.
- Hook smoke on a scratch copy of `tools/*.py` with the patch applied: `py_compile` OK; `resource_claim()` with
  `ACH_DATA_ROOT` set to a scratch folder admitted two profiles concurrently, routed the registry to
  `<data>/profiles/resource-claims`, left both released with receipts, and did not create the campaign root.

## Tests cover

Two real child processes admitting at a barrier (exactly one of two 3-worker claims fits in 4; the owner probes as live;
clean release leaves 1 receipt); 8 threads over a ceiling of 5; busy lock refusal; free-disk and floor overbooking;
real `disk_usage` refusal; shared files counted once and key-size conflict; separate volumes (fake volume map, since
temp dirs share one volume); multiple profiles and duplicate profile; clean release/idempotent release/wrong secret;
`update_remaining`; crash (fake worker killed, claim still counted, attested reclaim, other worker untouched);
foreign-host unknown owner; PID reuse (same pid, different start token) with year-2000 timestamps and an impostor secret;
live owner not reclaimable; damaged and mismatched claim files fail closed with bytes preserved; override bounds,
visibility, non-inheritance and floor relaxation; input validation; storage routing; no process-control code; writes confined
to the registry.

## Not run

Cargo, any native/World work, training, optimizer, calibration, replay, repo-wide test discovery, other Python test
modules (including `test_resilient_training*`), any real campaign, real run folder or real PID, git stage/commit/push. The
only processes started were disposable `python -c "time.sleep"` workers and the two test claimant children, all in temp dirs.

## Limits and unverified assumptions

- Process start tokens were exercised only on Windows 11 / Python 3.10 (`GetProcessTimes`); the Linux `/proc` branch
  is written but untested here; other platforms report `unknown` (claims still count, reclaim needs acceptance).
- Volume identity uses `os.stat().st_dev` of the nearest existing ancestor (volume serial on Windows). A volume with
  `st_dev == 0` is refused. Network shares, junctions and mount points were not tested; distinct volumes were simulated.
- Registry locking uses the existing byte-range lock; thread and two-process contention passed on this Windows host only.
  A held lock for more than `lock_timeout` (10 s) refuses admission rather than waiting forever.
- A lost claimant secret (launcher crash) means only an attested operator reclaim can free the claim; there is no auto-expiry by design.
- Shared-file dedupe trusts the caller to declare only physically shared files; a shared key conflict (different size or volume) refuses.
- Shared bytes stay counted while any claim names them (conservative); there is no "materialized" retirement.
- The hook's behaviour inside a real `launch_profile` (frozen entry, real profile) was not run; only `resource_claim()` was
  exercised on a scratch copy.
- Registry folder is created on first service call (`mkdir`), not by `default_registry_root`.
