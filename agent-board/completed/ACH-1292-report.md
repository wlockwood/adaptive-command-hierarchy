# ACH-1292 report: delivery forecast versus realized-event joiner

Worker: Claude board_1292. Status of delivery: ready for review. No calibration,
threshold tuning, recapture, Cargo or native run was done, and no real log was read.

## Changed paths (new files only)

- `tools/analyze_delivery_forecasts.py`
- `tools/test_analyze_delivery_forecasts.py`
- `agent-board/ACH-1292-report.md`

## What the tool does

`python tools/analyze_delivery_forecasts.py CAPTURE.jsonl [...] [--json-out PATH
[--replace-existing]] [--no-jobs]` reads JSONL event captures read-only and prints a
summary; with `--json-out` it writes the full structured report through
`tools/report_output.py` (`publish_reports`, create-only, input paths protected).
Inputs are never opened for writing; the tool records their SHA-256.

Event schema `ach-delivery-forecast-events-v1` is documented in the module docstring.
Field names follow the real types: `DemandBinding`/`SupplyOffer` (capability_supply.rs:
`nominal_completion`, `release_at`, `assembled_at`, `ready_at`, `delivered_at`, `cost`,
`key.count`/`definition`), `CapabilityRequest`/`ProductionEvent`/`OwnLifecycleEvent`,
`SupplyJob` (id, request, revision, unit, cancel_reason, spent, late, orphan) and
`Refusal` (quartermaster.rs). Unit identity is `unit` plus optional `generation`.

### Kept distinct

Offered composition, offered cost, and five ETAs (build, release, assembled,
combat-ready, delivered) are separate fields in each job record and are scored
separately: `forecast`, `realized`, `stages.<stage>.error`, and `cost`.

### Joins

`(request, revision)` -> offer (by offer id, else the single offer) -> `job` -> full unit
identity `(unit, generation)`. Never by position or definition string. An event with a
missing/unknown job, a request/revision claim contradicting the job, a unit not
released by the named job, or an identity matching more than one job is counted under
`missing_observations["unjoined:*"]` and used for nothing. Definitions are compared to
the offered composition only after the identity join (`composition_mismatch_units`).

### Credit

Only `combat_ready_ack` or `delivery_ack` (aliases `delivery_acknowledged`,
`handoff`, matching the Quartermaster's `delivery_acknowledged`/`handoff` events) from a
joined unit counts. It must follow a valid factory exit, precede any loss of that exact
identity, and precede job termination (a release at or after a cancel/failure tick is an
orphan). `build_complete` (nanoframe), `release` (factory exit), `allocation_intent`
and a `job_end: delivered` claim without acks are reported under `uncredited_evidence`.

### Censoring (never zero)

Per stage and job: `scored`, `no_forecast`, `invalid_excluded`, `not_due_censored`,
`overdue_censored` (with a lower bound), `terminated_before_due`, `terminated_overdue`,
`unobserved_gap`, `missing_observation`. Only `scored` enters the error statistics
(signed ticks, actual minus forecast, plus relative error over forecast lead time).
Deadline results are `success`, `late`, `miss_*`, `excluded_superseded|withdrawn`, or
`unknown_*`; the summary gives the known-only rate and lower/upper bounds that treat
unknowns as all-miss/all-success. A capture without `capture_end` only counts as
observed through its last tick minus one, so it cannot prove a miss at its last tick.

### Also reported

Refusals by blocker/error and decisions by outcome/reason, requests with no response,
cancellations by reason and stage, casualties (before/after ack, with unattributed
losses split into ambiguous, incomplete-identity and not-a-delivery-unit), delivery gaps
(expected, credited, gap units, pending), impossible commitments (non-monotone ETAs,
ETA before offer, expired offer at commit, forecast beyond request deadline, stale
revision commit, job before request), observation anomalies, and invalid events by reason.

## Validation

From `tools/`:

```
python -B -m unittest test_analyze_delivery_forecasts
Ran 63 tests in 0.1s   OK
```

Coverage of the named acceptance cases: late release; reused unit IDs with new
generations, without generations, and with a generation-less loss; superseded requests
(excluded from the deadline, orphan release not inherited by revision 2, stale-revision
arrival and commit); interrupted/truncated captures and declared gaps; impossible
commitments and impossible observations; no-realized-outcome jobs, refused/failed jobs
and unanswered requests; cancellation reasons; partial composition delivery; CLI refusal
to overwrite an input or a second input; create-once and explicit replacement of a report.

Throwaway mutation checks were run on scratch copies outside the checkout (14 mutations,
all killed by the suite): release counted as credit, nanoframe/exit credit fallback,
a delivered claim credited, unit join ignoring generation, unique-owner check removed,
ownership check on explicit job removed, orphan release kept, ack after loss credited,
unknown stages scored as zero error, impossible commitments scored, interrupted capture
not penalized, deadline miss forced without horizon, gap ignored, superseded counted as miss.

## Real logs

None read. The tool's schema is a neutral derived event stream. The native team input
trace (`team_input_trace.rs`) records post-adapter inputs and `TeamStep` outputs, in which
Quartermaster activity is only free-form `supply` event strings and `ProductionEvent`
feedback; it does not carry offered ETAs or composition, so a faithful native adapter is a
separate design task. No file under `runs/` was opened.

## Limitations

- Needs an exporter or adapter from native traces/`CapabilitySupplyReport` to this schema;
  none exists, so no real-data result is claimed.
- A batch stage (release/assembled/ready/delivered) uses the latest unit; `build_complete`
  is job-level and means the whole composition (the last of several is used).
- Same-tick orderings are conservative: an ack or release at the tick a job ends
  unsuccessfully, and an ack at the tick of a loss, are not credited.
- A cancel with no stated reason before the deadline is `unknown`, not a miss.
- Pooled statistics keep identities per capture; no cross-capture join exists.
- These are source tests on authored data, not tactical qualification or permission to train.


## Independent review and repairs (Codex, November 13)

Accepted as an offline synthetic-schema diagnostic, not real ETA calibration. Independently reran
66 portable tests after three reproduced fixes: one oversized JSONL line can no longer bypass the
whole-input byte cap; composition diagnostics count excess copies of an allowed definition against
the offered multiset; malformed/invalid captured records censor absence-based stage/deadline conclusions
instead of proving a miss. Explicit joined acknowledgements remain usable, as inside declared gaps.
Composition mismatches are diagnostics separate from the number of observed acknowledged units.
No real capture was read or modified. All output boundary tests use owned workspace scratch paths.
The native trace exporter remains unimplemented and requires a separate task before real-log use.
