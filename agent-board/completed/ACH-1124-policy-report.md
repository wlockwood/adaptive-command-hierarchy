# ACH-1124: Idle-builder work policy

Implemented only new `crates/ach-minibar/src/opening/builder_work.rs` and `tests/opening_builder_work.rs`. Root owns exports, runner scheduling, persistent utility leases, native capability enrollment, command transport and all Cargo/native qualification. This helper made no Cargo/native/Git calls and changed no runner source.

## API and priority

`select_builder_work(snapshot, map, catalog, builder, busy_primary_ids, disclosed_reclaim, unfinished_projects, economy)` returns an optional `BuilderWorkChoice {work, destination, reason}`. The kind is the shared core `BuilderWorkKind::{Assist,Repair,Reclaim}`. `BuilderWorkEconomy` explicitly carries observed capacity, income/upkeep, all existing resource demand and native repair resource factors.

Primary construction always owns its builder first. Only an active owned Builder with actual source builder capability, positive build power/distance and known movement/body facts can receive utility work. The selector proposes, but never sends commands, reserves money or changes leases/ownership.

1. **Assist:** a source-assistable own inactive frame must be explicitly present in the bridge's unfinished-project proof set. Inactivity/health alone cannot establish unfinished work: a factory product may already be complete while blocked or releasing. Positive source assistant build power and a shared one-second marginal resource forecast establish eligibility; native allocation/progress remain final evidence of actual work.
2. **Repair:** an active damaged nonself owned unit uses source build time, build power and an explicit resource factor. The BAR-derived opening baseline is **zero metal / zero energy**, not energy-only; free repair can continue despite unrelated resource stalls. Other native controls can declare nonzero factors and use the same cash gate. Mobile Combat targets beyond two source build distances are skipped unless disclosed realized velocity demonstrably approaches the builder, avoiding speculative frontline chasing. More damaged targets take priority, followed by route length and stable identity.
3. **Reclaim:** only explicit `ReclaimOpportunity {unit,position,metal,energy}` records qualify. No enemy/feature opportunities are discovered by scanning the source catalog or referee world. The full remaining yield must fit actual headroom in both currencies; positive observed net income reduces that room over the greater of one second or nominal public-route travel ETA. Future spending never creates additional eligibility, headroom or cash. Safe declining remainders retain the same action/target. Owned units are not selected for destructive reclaim.

There is no fixed metal-energy exchange or reward proxy in this choice. Malformed opportunities/economy inputs reject; unavailable source/routing knowledge yields no work rather than fabricated access.

## Public movement and safety

Every move derives from the legal snapshot's public terrain, own/observed body geometry and immutable map features. Known enemy weapon reach plus disclosed position error forms a hard exclusion over whole route segments. A current echo without known weapon facts fails closed. Neither hidden occupancy nor a native placement/validity oracle enters decisions.

The destination is the furthest visible waypoint along an already qualified full route, with a fresh full-body and threat-safe segment proof. It is not an unproved direct fallback. The caller moves toward the waypoint, reselects until inside conservative source build distance, then submits the actual utility command. Closed terrain remains unavailable.

Root's integrated qualification exposed a meaningful initial failure: choosing the first route point could chase a starting grid center behind the realized builder position and oscillate every half-second. The policy now advances only along a proved-clear route prefix; a pure regression advances a non-centered builder through repeated selections and requires monotone progress and finite arrival. This failure was retained rather than treated as productive work merely because commands were accepted.

## Verification and review

Six pure tests were written before implementation; root observed missing-module RED and confirmed the first six GREEN. Root subsequently confirmed seven policy tests plus three energy-graph checks after adding explicit unfinished-project proof. Root also reported one registered combined native probe demonstrating actual assist, repair and reclaim. Those are root-owned results, not native calls made by this helper.

The current focused suite has ten pure tests: priority/primary lease; shared cash versus source-free repair; actual body routing/closed terrain; disclosed-only reclaim/headroom; visible versus hidden threat knowledge; actual capabilities/missing facts/malformed opportunities; completed/releasing product exclusion; projected headroom and safe continuing remainders; moving-start-cell oscillation; and bounded mobile repair chase with zero-bank in-range repair. Direct rustfmt passed. Root confirmed **all ten policy tests GREEN** before freezing source for final native qualification.

Read-only review findings sent to root for its runner integration:

- Persisting a same-target Move needs fresh proof that the **previous** segment remains safe. A newly safe detour does not establish safety of the old segment.
- Reaching an old waypoint must permit issuing a next waypoint even if its displacement is at most the normal 16-unit command-change tolerance; otherwise a short final approach can stall forever outside build range.
- Retained assistant demand should include only targets still in the unfinished proof set; completed/activated targets otherwise produce stale forecast demand and unnecessary cancellation.

Root reported all three runner findings fixed before the final release build. The globally conservative unknown-current-threat gate remains an explicit limitation; refining far-away unidentified echoes would require an audited public maximum-reach contract, not a guessed identity.

The policy does not claim that issuing utility commands proves useful builder utilization. Actual HP changes, project progress, native reclaim receipts and shortages remain the root recorder's evidence.
