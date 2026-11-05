# Multiple platoons and simultaneous objectives

User direction, October25,2026: prioritize **multiple platoons managing simultaneous objectives**. This is the first Operations milestone from Hierarchical-Brains-v2 sections8.4/M5. The existing single-platoon learner continues independently; no frozen campaign is changed.

## First visible result

One side concurrently raids an enemy asset and protects its own named asset, with separate platoons and an explicitly held reserve. Operations sends suitable reserve units to a platoon whose legal reports show a capability shortfall. Both native sides remain real opponents, with meaningful forces and objectives; these are not extra MiniBAR sides or two cooperating bots that each own the whole army.

The replay shows both objectives, each platoon's membership and orders, the reserve, and transfers over time. A completed Raid cannot end the episode while the Defend deadline is still pending. Each objective retains its own physical result and actor-confirmation result. Team losses and economy appear once, with per-platoon losses attributed by assignment at the time of loss.

## Architecture

- **One team host per native side.** One legal team snapshot, native ActionEmitter/sequence stream, PendingActions instance, destruction-event collection and command-result routing. The host never invents allied native sides or leaks referee facts.
- **Team-owned services.** One authoritative Roster, assignment registry, BudgetLedger, Quartermaster, global checked identity/proposal allocators and final command authorization. Initial milestone uses supplied units: no production commitments, duplicated budget grants or free spawned reinforcements. Existing factory delivery is a later connection to this owner.
- **Persistent platoon contexts.** Each has an independent mission book, planner/policy context and RNG, squad controllers, navigation/positioning/pacing/fire state, scout assignments and reports. Reuse the existing coordinated tactical pipeline. Do not make a weaker second combat implementation or discard its persistent state on every Operations tick.
- **Knowledge is not authority.** All contexts can inspect the complete legally disclosed team snapshot, including sibling scouts, armed support and the exact protected asset. An explicit assigned set determines local force statistics, arrival obligations, formation participants and command authority. Seeing a sibling does not enroll it. Nonmembers remain collision/spacing reservations and legal observers.
- **One parent identity, distinct recipients.** Operations retains ControllerId2. Each platoon/squad/scout/reserve controller receives a checked, team-unique identity. Mission IDs and Proposal IDs are team-unique; no arithmetic controller ranges or per-child native sequence counters. MissionBook keeps legacy recipient10 by default and supports an explicit team recipient.

The existing HierarchyBot entry path and omitted scenario fields preserve current single-platoon behavior, serialized defaults and qualified native hashes. First extract/reuse the tactical execution boundary with exact parity controls; add the optional team runtime behind it. Do not modify the running trainer or replace its frozen executable.

## Initial Operations policy

Use a deterministic baseline before training an Operations network. Scenario configuration supplies two or more distinct objective contracts, priorities, initial platoon assignments, desired source resource value and legal reserve staging. Source value uses the existing disclosed convention `metal + energy / 60`; it is a sizing heuristic, not a claim of combat power or a new reward.

On the Operations cadence, calculate a platoon's shortfall against its desired **living, health-adjusted assigned value**. Only active armed mobile combat units are reserve candidates. A candidate must have a known profile and movement class, a legal body-clear route to the receiving mission's assembly region, and an estimated arrival before that mission's deadline. Record the estimate separately from actual arrival; public geometry does not prove native steering or future occupancy. Unknown/unreachable candidates stay in reserve with an explicit blocker; proximity alone does not qualify them. Select requests by objective priority, then request time and stable platoon ID; within a request select shortest valid ETA, then UnitId. Allocate until the shortfall is met or no eligible reserve remains. Do not take units from an active protected-asset mission in this first policy.

Transfers are atomic at a tick boundary: validate that the destination squad/scout controller belongs to the destination platoon, remove old membership, advance ownership epoch, and record the receiving membership. Before the receiving context may issue tactical orders, the team emits CancelOrders and ClearFireTarget under the **new** epoch and waits for their acknowledgments. Clearing Rust caches alone does not revoke an order already held by MiniBAR. Failed/unknown resets leave an explicit blocked transfer; stale proposals and delayed old acknowledgments cannot restore previous authority. Transfers on an unchanged request do not repeat. A fixed-allocation control uses identical forces and combat settings but leaves its initial reserve allocation unchanged. Reserve units hold separated formation stations rather than converge on one point.

## Scenario and evidence contract

- Add optional per-side `teams` configuration; omission preserves legacy config serialization. Team objectives refer to stable spawn names and resolve to actual owned/hostile entities after construction. Invalid duplicate assignments, unknown names, foreign/noncombat members, empty/duplicate identities, illegal targets and unsupported team settings fail before an episode starts.
- Every initial own living combat unit must be declared exactly once as a platoon member or reserve. Scout jobs may name only that platoon's members. Unexpected later own combat units enter the explicit reserve with an event rather than being adopted by every context. Noncombat assets remain visible and quartermaster-owned.
- Preserve initial legal target disclosure: knowing a scenario spawn name does not grant current enemy LOS or identity. Supplied sensors can establish the briefing target. Separate the broad movement authority region from an objective's local success/assembly region.
- Retain a single side-level DecisionRecord for each `(tick,side)`. Add an omitted-by-default team extension containing distinct platoon decisions, mission keys, assignment/transfer history and Operations decisions. Never append competing same-side DecisionRecords to the current flat stream.
- Keep the two native ActorView frames: fog and contacts are team knowledge. Add per-objective outcomes keyed by side, platoon, MissionId and revision, with independent success ticks, violations and terminal reasons. Initial team mode supports **Raid/Destroy and Defend/ProtectUntil only**. Team Hold/Withdraw/Delay/Reach/occupation are rejected until their assignment-cohort contracts are separately implemented; legacy missions remain supported unchanged. Deaths stay charged to the assignment at destruction and cannot be deleted to improve an outcome.
- Native actions reconstruct replays without rerunning the AI, and every native state hash must still match. All team configuration, policy identity and assignment settings enter provenance/fingerprints. Team mode is rejected by the current single-platoon PPO trainer until a separately versioned multi-objective learning contract exists.

## Acceptance

1. Two platoons issue concurrent, differently directed orders and maintain separate mission/report state. Sibling sensors and protected-asset knowledge remain available without sibling command authority.
2. Duplicate assignment and stale-epoch commands are rejected. Cross-platoon feedback cannot mutate another context. A failed/expired/completed objective does not close or reset its sibling.
3. Under changed **legally observed** pressure/loss, adaptive Operations transfers eligible reserve once, and records unmet requests when force/path/time is insufficient. The fixed control remains fixed. A path failure is never counted as successful arrival.
4. Casualties and success clocks use correct membership histories, and arrival readiness cannot be claimed from allocation or acknowledgment. Unsupported team Reach/occupation configurations fail clearly. Native success and actor confirmation stay separate; no full-side casualty total is repeated for every platoon.
5. Replays visibly identify platoons/objectives/reserve and preserve exact action reconstruction. Legacy config/decision/model behavior and frozen controls remain unchanged when team mode is omitted.

Freeze finite fixtures and budgets before native outcomes. Begin on reachable, inspected terrain, plus explicit unreachable/blocked negative tests. Vary faction mixes and sizes in a later development matrix; a demonstration using one layout is not proof of general strategic superiority.

## Boundaries

This milestone delivers runnable deterministic Operations with prebuilt forces and reusable platoon controllers. It does not train Operations, revise platoon rewards, implement economy/technology planning, add constructor Build, or promise that every existing single-platoon tactical weakness is fixed. The first extractor slice continues independently under ACH-1091/1087. The diagnosed terrain-corner stall remains an explicit routing issue; qualification must not hide it by disabling terrain or relabeling outcomes.
