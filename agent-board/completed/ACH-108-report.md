# ACH-108 report: production failures, expiry and cancellation

Claude, 2026-10-19. Ready for review. I wrote only the three files I was given: [quartermaster.rs](../../crates/ach-core/src/brains/quartermaster.rs), [production_planner.rs](../../crates/ach-core/tests/production_planner.rs) and [production.rs](../../crates/ach-minibar/tests/production.rs). Nothing else was touched, MiniBAR was read-only, and nothing was committed.

## Results

| Check | Result |
| --- | --- |
| `cargo test -p ach-core --test production_planner` | 36 passed, 0 failed |
| `cargo test -p ach-minibar --test production` | 9 passed, 0 failed |
| `cargo test -p ach-core -p ach-minibar -p ach-runner` (whole crates, at 16:20, after the follow-up below) | all suites pass |
| `rustfmt --edition 2024 --check` on my three files | clean |
| `cargo clippy -p ach-core -p ach-minibar --all-targets` | no warnings or errors |

Mid-task, two tests belonging to other work each failed in one run: `episodes::hold_stays_inside_authority_during_real_engine_movement` and `runner::feedback_tests::factory_loss_still_reports_its_final_project_expenditure`. Neither involves my files, and both were green at the final run. One Clippy warning appeared in `crates/ach-minibar/tests/episodes.rs` (field assignment after `Default::default()`) in an earlier run and was gone in the last one.

## Follow-up pass (identity, revision high-water, event order, live-resource kill)

Requested by Codex after the first handoff. Same three files. Five of the new tests were written first and failed on the first-pass code for the reasons in the table; all pass now.

| Finding | Failure before the fix | Fix |
| --- | --- | --- |
| IDs derived as `id * 65536 + (revision & 0xFFFF)` alias revisions 1 and 65537 and wrap large request IDs | Revision 65537 after a refused revision 1 reached `reserve:ConflictingRevision`; request `(1<<48)+1` collided with request 1 | Job, offer and reservation identities come from a per-controller counter (`last_id`), never from the request. If the counter could overflow, the request is declined with `InvalidInput` instead of reusing an identity. That overflow branch is not unit-tested because the counter is private; it needs `u64::MAX` allocations |
| Only the last decided request key was remembered, so a lower revision could reserve after a newer one ended | Stale revision 1 after a refused revision 2 queued production and held budget | `high_water` per request ID, raised for every decided revision, refused ones included. A lower revision is declined once with `CoreError::StaleRevision`; the same revision again is ignored; revision 0 is declined once as `InvalidInput`. `Refusal.blocker` is now `Option<Blocker>` and `Refusal.error: Option<CoreError>` is new, so a protocol rejection is not mislabelled as a production blocker |
| An accepted cancel finished the job before the production events were read, so a `Released` in the same feedback was dropped by the terminal break | Orphan unrecorded, `release_pending` and the factory quarantine never cleared, so the next valid request was refused as `factory_holds_finished_unit` | An ended job is also checked against the feedback that ended it. Full-spend `Building`, deadline cancel, then accepted cancel plus `Released` in one feedback now records the orphan, clears `release_pending` and the quarantine, and a later request queues |
| Live-resource factory destruction was hidden by the zero-resource scenario | n/a (coverage gap) | New integration test: full stock, frail factory, two enemy gunners that walk into range. The factory dies at tick 14 of a ~30 tick build. The test replays the exact orders into a fresh world to read the engine's actual expenditure and requires `job.spent` to match it (observed 17.33 / 8.67), and `spent + released` to equal the cost |

With Codex's adapter change in place, `job.spent` matches the engine's actual expenditure exactly in that scenario. That test depends on the adapter's final-spend reconciliation, so it will fail if that reconciliation regresses.

Two more tests record the protocol side: stale and invalid revisions are noted once each with the right error, and identities stay unique across revisions 1, 2, 70 000 and 4 000 000 000.

## What the audit found wrong

I read `QuartermasterController` before changing it and wrote tests against the old code first. Nine of 17 tests failed on the original behavior; each defect below was reproduced before it was fixed.

| Defect in the original | Effect | Now |
| --- | --- | --- |
| A finished job (`Canceled`, `Refused`) stayed in `self.job` and swallowed every later request | One bad request blocked the Quartermaster for the rest of the episode | Ended jobs are archived to `history`; a new request or revision is taken up |
| Reservation, job and offer IDs were the bare request ID | A re-request after a cancel hit `ConflictingRevision` and could never reserve | IDs are scoped to request and revision |
| `request == None` and a newer revision were ignored | A withdrawn or superseded request kept building and delivering | Both begin a cancel; no handoff is acknowledged for a withdrawn request even on the tick the unit arrives |
| Queue accepted while the deadline cancel was pending: the job was marked `Canceled` without any `CancelProduction` | Production still ran and a stray unit appeared | Cancel is sent after acceptance; `Canceled` only when the world answers the cancel |
| Commit failure set a flag, then queued the item again | Double queue | Reservation is committed at reserve time (below) |
| A rejected `CancelProduction` was treated as "queue rejected" and released the whole reservation | Budget freed while production continued | Results are matched to the command kind they answer |
| Factory destroyed or unit killed in transit | Job stuck until the deadline, reservation never released, cancel sent to a dead factory | New `Failed` stage; the reservation is closed at once and actual spend stays charged |
| Ignored `let _ = ledger...` results everywhere | Accounting failures vanished | Each failure is added to `SupplyJob.accounting_errors` and emitted as a `ledger_error:*` event |
| `ExitBlocked` stayed on the job after the unit got out | Stale blocker in evidence | Cleared on release with a `blocker_cleared:*` event |
| Blockers re-announced every tick | Noise | Reported when learned and again if the reason changes |

## Reviewer follow-ups (Codex) and how they are met

- **Missing queue or cancel ACK does not prove non-execution.** An unanswered `QueueProduction` is never sent again. The job stays `Reserved`, is marked `unconfirmed`, keeps its reservation, and emits `queue_unconfirmed`. Evidence settles it: a production event proves the item ran (`execution_observed`); a deadline or withdrawal sends one idempotent `CancelProduction`, and only an accepted answer frees the reservation. An unanswered `CancelProduction` is retried at most 3 times, then the job holds `unconfirmed` with the reservation still charged and nothing more is sent. It ends when the world reports the project canceled, the factory is lost, or a unit is released. A command the host never marked with `mark_proposal` was never submitted, so only that case is retried (up to 3, then `Failed`, since nothing ran).
- **Queue accepted after the authorization expired.** The reservation is now committed in the same call as `reserve` while the authorization is valid, so a late queue answer cannot leave real spending the ledger cannot record. `BudgetLedger.record_spend` has no expiry check, so spend is recorded after expiry. The regression test expires the authorization before the queue answer, builds half, cancels, and checks that half stays charged.
- **Withdrawn request.** `SupplyInput.request == None` cancels an outstanding request in any stage. In transit it closes as `Canceled`, records the unit as an orphan, issues `CancelOrders` and never reports `delivered`. A newer revision of the same request, or a different request ID, supersedes the old job; an older revision is ignored.
- **Ordering of events.** Spending is applied before terminal events, so a `Blocked(MissingPrerequisite)` listed ahead of the final `Progress`, or a cancel answered on the same tick, still charges the last reported spend. The new unit test in `runner.rs` is a sign this ordering matters.

## State and evidence

New `JobStage::Failed`; `JobStage::terminal()`. New serde-visible `SupplyJob` fields (all defaulted): `cancel_reason` (`DeadlinePassed` / `Withdrawn` / `Superseded`), `spent`, `released`, `blocker`, `late`, `orphan`, `release_pending`, `unconfirmed`, `accounting_errors`. `QuartermasterController` gains `history` and `refusals` (request, revision, tick, blocker, detail), also serde. The existing `job`, `mark_proposal` and `update` signatures and `SupplyInput`/`SupplyOutput` are unchanged.

Invariants the tests check:
- Queue acceptance, factory release and acknowledged delivery are separate events in that order.
- A job's unspent authorization is returned once; `spent + released` equals the reserved cost in every ended job.
- After a job ends there are no Quartermaster commands for its unit and no `delivered`.
- During transit only the Quartermaster commands the unit (owner `ControllerId(3)`); from the handoff tick only its squad does.
- Runs with the same inputs give identical state hashes and decisions, including cancelled runs.

## Integration tests against the real MiniBAR factory

Each ran the real episode runner. Timelines are from a diagnostic run, not asserted to the tick.

| Scenario | Observed outcome |
| --- | --- |
| Happy path | queue accepted at tick 1, exit blocked briefly at 32 and cleared on release at 39, delivered at 125; spent 40/20, released 0; no stale blocker |
| Blocked exit (`block_factory_exit`) | construction completes, blocker reported once at 32, cancel at deadline 180, no release, no handoff; spent 40/20, released 0; `release_pending` and `cancel_may_be_ineffective` set |
| Resource stall (zero stock) | cancel at 180, spent 0, released 40/20 |
| Partial resources (20/10) | cancel at 180, spent 20/10, released 20/10 |
| Offer after the deadline (deadline 50) | refused with `eta_after_deadline`/`DeliveryTooLate`, nothing reserved or queued, factory never asked to build |
| No factory / unknown product | refused with `no_capable_factory` / `product_not_producible` |
| Factory shot down (frail factory, two adjacent enemies, 20/10 stock) | lost at tick 33 mid-construction, job `Failed`, actual spend kept, remainder released, no cancel sent |
| Repeat run | identical state hashes and decisions |

Because the reviewer follow-up tests were written after the rework, I also re-introduced five regressions on a scratch copy to confirm the tests catch them: re-appending after a silent queue, freeing the reservation when cancels go unanswered, handing off a withdrawn request's unit, skipping the early commit, and applying spend after terminal events. All five were caught, and the real implementation was restored afterwards with identical content (these files now use CRLF line endings, like `operations.rs`).

## MiniBAR facts that affect production (source reading, not executed beyond the scenarios above)

- `Factory::cancel_current` does nothing once the factory is in `Releasing` or `ExitBlocked` (`construction.rs:532-546`). A cancel is accepted and has no effect on a finished unit, so the Quartermaster records `release_pending`, holds that factory back from new jobs until the unit surfaces, and never claims a clean cancel.
- `Cancel{FactoryCurrent}` calls `cancel_current` on the factory only. The world has a separate `cancel_project` (sunk-cost accounting) that this path does not call, and nothing in MiniBAR references `ProjectState::Cancelled` outside the project itself. The cancelled project's nanoframe entity and `projects` entry appear to remain. My stall and partial-resource scenarios did not show a stray unit among active combat units, but I did not inspect world entities directly.
- `FactoryReleased` carries no job tag, so `production_feedback` attributes every release from a factory to the current job. The quarantine above is what keeps a late release from being credited to a newer job.

## For Codex (files I did not touch)

1. `Blocker` has no variant for "outcome unknown". The unconfirmed state is visible through `SupplyJob.unconfirmed` and the `queue_unconfirmed` / `cancel_unconfirmed` events but not as an upward blocker. A new variant in `contracts.rs` would let Operations see it.
2. `production_feedback` never emits `ProductionEvent::Canceled`; the Quartermaster handles it if you add it, and it would settle an unanswered cancel.
3. `Progress.spent` is the adapter's `cost × progress` model, not MiniBAR's ledger. Your new runner test suggests you are already moving that to actual spend; the Quartermaster takes the cumulative value it is given.
4. Runtime still passes `request` forever once created. Closing it on early mission end is your pending change and the Quartermaster side is ready.

## Limitations

- One active job per factory, and quarantine tracks only the latest ended job. A second factory with an older job pending release would not be watched.
- An `unconfirmed` job that never gets evidence holds its reservation until the episode ends. That is deliberate; the cost is a stuck reservation instead of a possible double build.
- A unit built after the deadline is still delivered and flagged `late`; only `Reserved`/`Building` jobs are canceled by the deadline.
- `Superseded` applies only to a higher revision or a different request ID.
- Committing the reservation at reserve time means a lapsed authorization no longer cancels in-flight work; it only refuses new reservations. That matches "authorize at commit" but is a decision worth confirming.
