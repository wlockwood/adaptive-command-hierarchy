# Quartermaster Economic-Shock Stress Fixtures

Deterministic, source-only stress scenarios and validation suite for `ach_core::QuartermasterController` and `BudgetLedger` scheduling and accounting invariants (`ACH-1295`).

## Scope & Lawful Observation Rules

All 10 fixtures under `fixtures/` use costs, build times, build powers, and speeds checked against these BAR catalogs:
- `examples/bar-opening/strategic-v1/inputs/catalog.json` (Armada units, economy buildings, build speeds)
- `examples/bar-multiple-platoons/inputs/catalog.json` (Armada, Cortex, and Legion factories & units)

The Cortex scenarios use an Armada `armck` as the observed constructor alongside the Cortex factory. Fixture health and the subset of available build options are authored scenario inputs. The manifest hashes the exact fixture bytes across checkouts.

Each fixture declares deterministic seeds, finite `max_ticks` / `max_events`, bounded high-priority windows, lawful observation timestamps, and exact expected accounting/lifecycle invariants (rather than imagined tactical winners):
1. `01-zero-wind-solar-fallback.json` — Armada zero wind (`0.5` speed), firm solar floor & `armpw` completion.
2. `02-high-wind-surge-production.json` — Cortex high wind (`22.0`), `corak` stream & conservation.
3. `03-variable-wind-energy-stall.json` — Legion variable wind + mid-build `EnergyStall` block -> deadline cancel with sunk spend retained & unspent released.
4. `04-reclaim-windfall-acceleration.json` — Armada reclaim windfall causal check (`observed_tick = 120`, strictly forbidden earlier).
5. `05-constructor-and-factory-loss.json` — Cortex `corlab` destroyed mid-job -> `Failed` (`missing_prerequisite`), unspent returned, sunk cost preserved.
6. `06-blocked-factory-exit-quarantine.json` — Legion `ExitBlocked` cancel quarantine (`factory_holds_finished_unit`) until `orphan` released (never handed off).
7. `07-urgent-capability-supersede.json` — Armada urgent supersede (`CancelReason::Superseded`) and late cancel-rejection orphan handling.
8. `08-insufficient-tech-refusal.json` — Cortex T2 (`corcan`) & missing tech refusal BEFORE budget reservation (`refusals = 2`, `reserved = 0`).
9. `09-changing-priorities-bounded.json` — Legion transient `SetBuildPriority { high: true }` explicitly bounded & cleared before trace end.
10. `10-competing-deadlines.json` — Armada tight infeasible `armwar` ETA refused at intake alongside feasible `armpw` reservation & delivery.

## Running Validators (No World or Trainer Launched)

Python schema, causality, conservation, duplicate-assignment, and priority-escalation validator + adversarial self-test:

```powershell
python -B examples/quartermaster-stress/validate_quartermaster_stress.py --self-test
```

Rust `ach-core` direct `QuartermasterController` + `BudgetLedger` fixture replay tests:

```powershell
cargo test -j 8 -p ach-core --test quartermaster_stress_fixtures
```

The Rust replay supplies authored resource snapshots to the controller and checks its production lifecycle and accounting. The Python validator checks the authored observation timing, resource deltas, and priority lease trace. Wind and ordinary income are scripted inputs to these tests.

## Later Finite Evaluation Proposal (Unexecuted)

**Status: Unexecuted and NOT a prerequisite for this fixture-family delivery.**

When ready to evaluate a learned or rule-based Quartermaster priority selector:
- Run a bounded A/B trace evaluation across these 10 stress fixtures x 2 paired seeds per fixture (20 finite evaluations max, no open-ended search or live simulation launch required until host wiring is validated).
- Compare baseline deterministic FIFO/EDF priority vs candidate scheduler on:
  - Feasible on-time delivery rate
  - Sunk waste fraction under cancellation/loss
  - Refusal calibration (`eta_after_deadline`, `missing_prerequisite`)
  - Hard-gate zero tolerance on `accounting_errors`, duplicate unit assignments, future-event leakage, or unclosed high-priority escalations.
