# Bounded Builder Escape Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans. Complete the review and actual verification gates before claiming a repair.

**Goal:** Let the existing builder safety monitor find a safe destination when all five home-centered destinations are unsafe.

**Architecture:** Extend destination nomination after the unchanged legacy search fails. Preserve the existing owner-authorized movement path and original construction assessment against the builder's actual pose. The extension is optional, deterministic and bounded; it grants no construction permission.

**Tech Stack:** Existing Rust Host, public actor/map geometry, portable Host tests, MiniBAR and the bounded Python qualification collector.

**Spec:** [Reviewed delta design](../runs/ach-builder-escape-implementation-20261111/DELTA-DESIGN.md), subject to its independent review. [Actual diagnostic](../runs/ach-construction-safety-review-20261111/ACTUAL-PAIR-REVIEW.md) establishes a builder-only refusal and five unsafe endpoints, with no original route query.

## Global constraints

- Preserve the complete anonymous public reach bound, position error, body margin, original five destinations, route predicates, ownership, source prices and actual-site admission.
- Default false changes no acting queries, commands, IDs, RNG or cadence. A valid legacy destination always wins.
- Extra search uses at most 64 complete discs, 96 candidates, 32 route calls and 16 extra Moves per Builder ledger. At most eight ledgers, no eviction/rearm; 600-tick absolute lifetime and 90-tick no-progress bound.
- Keep the router's existing 4096-node bound; decline extras above 262144 grid cells or 512 body inputs. Capacity refusal never truncates blockers.
- Native Move can replan. A nomination, Host route or accepted command does not prove actual movement, stopping or execution of a particular polyline.
- Root owns canonical integration, serialized Cargo, matching source/binary freezes and each fresh finite native registration. Preserve all closed inputs, negative evidence and spent allowances.

## Review focus

- A safe destination that crosses another threat disc must remain refused.
- Risk-runtime discs cannot replace the full public actor union for extra routes.
- Existing capture rows describe the original five goals even if an extra goal succeeds.
- New observations, ownership changes or an exhausted search cannot renew the ledger.
- The original construction assessor must still reject an unsafe site or actual unsafe builder after a Move is proposed.

## Task 1: Pure destination producer and finite work ledger

**Files:** New `crates/ach-minibar/src/opening/bounded_builder_escape.rs`; private registration in `opening/mod.rs`.

**Interface:** Consume actual builder pose/radius, complete threat discs and map bounds. Produce deterministic extra endpoints plus an explicit bounded work ledger; endpoints themselves carry no movement or construction authority.

- [ ] Add a failing real test for the new opt-in configuration/Host behavior against the unmodified capture baseline; Root observes RED before implementation.
- [ ] Implement ray exits for 32 fixed directions plus disclosed disc-center directions, strict full-union pruning and deterministic distance/coordinate ordering.
- [ ] Test tangency, overlapping/conflicting discs, out-of-map and nonfinite inputs, complete-union preservation, deterministic results, capacity, expiry, epoch drift and exhaustion without rearm.

## Task 2: Existing-monitor integration

**Files:** `opening/runner.rs`, `opening/adaptive_runner.rs`, new `opening/bounded_builder_escape_host_tests.rs`.

**Interface:** Optional omitted-false `bounded_builder_escape`; after the original five fail, the helper may supply a first noncoincident waypoint through the unchanged route and current-owner emission path.

- [ ] Root/peer accept the narrow delta design before private production edits.
- [ ] Preserve the original five and their capture outcomes; invoke no extra producer after a legacy success or when disabled.
- [ ] For extra routes use the full actor union plus any existing risk restrictions and all original route predicates. Charge every route call and extra emission to its nonrenewing ledger.
- [ ] Test actual Host movement proposals, default-off state/command parity, unchanged legacy success, missing ownership/terrain/class, blocked routes, finite work and original unsafe-site rejection.
- [ ] Independently review the exact patch; Root runs focused and full Host tests plus affected all-target release checks. Integrate only the accepted source delta.

## Task 3: Fresh bounded actual verification

**Files:** New immutable source/binary/input/collector package under the task's `runs/` namespace; no old window reuse.

- [ ] Freeze the exact tested source, compiler artifacts and runtime fingerprint fixtures.
- [ ] Prepare matching preview/capture bounds and a finite new Off/On comparison. Register at most two fresh calls, with durable precharge, no retry/resume and terminal reconciliation.
- [ ] Verify Off continuity and inspect actual On movement, original mandatory MEX dispatch/payment/completion, rejections, losses and the first remaining blocker. Report native route/pose evidence only at the resolution actually retained.
- [ ] A later unsafe prepared site remains refused. Do not retune positions, ranges or thresholds to relabel the original result.

## Parallel work

The separately accepted quiet finance scenario receives its own one-call exploration and allowance. Its actual opening timing, parent phases, expansion commitments and complete quote books answer a different question from the builder escape. Neither experiment alone qualifies broad choice-family coverage or a long optimizer campaign.

No commit or push is part of this bounded implementation step. Preserve unrelated shared edits.
