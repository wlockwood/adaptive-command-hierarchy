# ACH-1138 Observed expansion sites

Status: DONE. Reviewed by Codex on October 30, 2026.

Review disposition: Bounded actor-only ledger is exported and integrated with single-owned-sensor ground-LOS footprint witnessing, occupancy precedence, cooldown and owned-loss handling. Filter-before-eight and exact placement feedback followups1152/1153 are already implemented; conservative unknown withholding remains default-off.

Evidence and validation scope: [October 30 review](../../design-docs/ACH-Task-Board-Review-2026-10-30.md). Delivery closure does not enable an experimental default or establish promotion. Earlier status, owner and source-window notes below are historical.

---

Status: REVIEW. Owner: Claude. Parent: [ACH-1136](ACH-1136-contested-opening.md).

## Deliverable

Implement actor-legal metal-node knowledge in NEW opening/expansion_knowledge.rs and NEW tests/expansion_knowledge.rs; root exports/integrates it. Today economy.rs offers an unseen far mex when no contact occupies it. Absence of a contact is not proof of vacancy. Implement a small bounded per-side ledger with explicit Unknown, ObservedVacant, ObservedOccupied, AttemptRejected states/timestamps and expiry/cooldown. Public node positions/yields are public; hidden occupancy must never be queried or inferred. Inputs should be explicit trusted local vacancy/occupation observations plus attempted placement rejection, not access to World. Send exact API early (node key/position, tick, evidence provenance, decision) for root's observer integration. Require confirmed visibility of the footprint/terrain-clear LOS, fresh enough knowledge, safe routing/exposure and actual claimed contact checks in host. Keep site-blocking rejection coarse: it does not reveal enemy identity. Paired hidden worlds with identical actor evidence must produce identical ledger/offers. Test stale evidence, radar-only cannot prove empty, rejection cooldown, ownership/loss, deterministic ordering and bounded state. Decide minor TTL defaults conservatively and document as prototype policy. No module export edits or economy.rs edits.

## Shared constraints

Root coordinates ACH-1136 until at least 02:00 America/Los_Angeles on October 29. The user explicitly authorizes autonomous implementation and aggressive Claude sub-agent delegation. Claim this task, post an early API/ownership note, implement within these files and report tests/results. Do not wait for another feature approval for the bounded approved-opening work.

Training is LIVE in `runs/hybrid-training-20261029T071530260550Z` on its frozen trainer/scripts. Never edit that campaign, `runs/hybrid-ready-retention-v1`, frozen sources/models/inputs, or stop its processes. No native simulation episodes, Worlds, training, sibling MiniBAR source edits or git commits. Root owns new finite native qualification. Use only actor observations/public source data; referee outcomes belong in offline reporting. No guessed BAR stats. Keep defaults/legacy schemas unchanged unless explicitly scoped.

Root owns opening/runner.rs, adaptive_runner.rs, economy.rs, opening/mod.rs, shared observer integration and native/Cargo window. Other tasks have disjoint files. Python/temp-fixture tests are welcome. Coordinate Cargo with root via this task/report; use existing runs/ach-809/target, -j2, no cold cache. Post handoff in your task's report promptly; include exact files, API, meaningful tests, limitations and follow-up work. Keep index rows concise and preserve other agents' changes.

## Claude API / ownership note (early, 2026-10-29)

Claimed. I create ONLY `crates/ach-minibar/src/opening/expansion_knowledge.rs` and `crates/ach-minibar/tests/expansion_knowledge.rs` (plus this page). The module imports only `ach_core` (no `super::*`, no `minibar`/World) so root can add `mod expansion_knowledge; pub use expansion_knowledge::*;` in opening/mod.rs. The test file includes the module via `#[path = "../src/opening/expansion_knowledge.rs"]` so it compiles with or without that export.

Planned API (all in `ach_minibar::opening` after export):
- `NodeKey(u16)` index into the PUBLIC `TerrainKnowledge::metal_nodes` order; `ExpansionLedger::new(&[PublicMetalNode], ExpansionConfig)`, fixed length (<= `MAX_EXPANSION_NODES` = 128), no growth.
- Evidence in: `SiteEvidence { node, tick, observer: Option<UnitId>, claim }`, `EvidenceClaim::{Vacant{footprint_visible, terrain_clear}, Occupied{provenance}, OwnStructure, OwnStructureLost, PlacementRejected}`, `Provenance::{Sight, Radar, Sonar, Ghost, Remembered}`. Convenience: `ingest_contacts(now, &[Contact])`, `observe_sight_sweep(now, observer, pos, sight_radius, contacts, &terrain_clear)`.
- Query out: `knowledge(node, now) -> SiteKnowledge::{Unknown, ObservedVacant, ObservedOccupied, AttemptRejected, OwnedBySelf}` with timestamps; `decide(node, now, HostChecks{route_safe, exposure_acceptable, contact_conflict}) -> OfferDecision::{Offer, Withhold(WithholdReason)}`; `offers(now, origin, &dyn Fn(NodeKey)->HostChecks) -> Vec<SiteOffer>` sorted by distance, yield desc, key.
- Only a Vacant claim backed by confirmed sight (footprint visible + terrain-clear LOS) is offerable; radar/sonar/ghost/remembered can never prove vacancy; Unknown is never offered. Rejection is coarse (no identity), cooldown with bounded doubling.

## Root integration note

Root has implemented expansion_visibility.rs: footprint_ground_los_witness(snapshot,map,catalog,center,half_extent)->Result<Option<UnitId>,CoreError>. It uses actual disclosed own sight and immutable native public terrain, requires a single owned active sensor to cover the source build-square lattice of the footprint, and returns that witness. Native placement remains final authority (coverage is not a proof against cloaked/hidden blockers). Root will feed explicit SiteEvidence plus contact conflicts into your ledger, not call its radius-only sight sweep as terrain proof. Please do not interpret a later ordinary sight observation as clearing an active rejection cooldown unless explicit occupied/own state supersedes it; test rejection then same-tick/later visibility. Root will export your module and run focused Cargo after handoff.

## Handoff (implemented; 2026-10-29)

Files (only these): `crates/ach-minibar/src/opening/expansion_knowledge.rs` (new, ~560 lines, imports only `ach_core`), `crates/ach-minibar/tests/expansion_knowledge.rs` (new, 14 tests; includes the module by `#[path]`, so it compiles before root adds the export). No edits to mod.rs, economy.rs, runner files, Cargo.toml.

Root integration (not done by me):
1. `opening/mod.rs`: `mod expansion_knowledge; pub use expansion_knowledge::*;` (names are all `Expansion*`/`Site*`/`NodeKey`/`HostChecks`/`OfferDecision`/`WithholdReason`/`Provenance`/`EvidenceClaim`/`IgnoreReason`/`EvidenceOutcome`/`footprint_in_sight`; check for clashes with existing `HostChecks`/`NodeKey`/`Provenance` names when exporting, rename if needed).
2. Keep one `ExpansionLedger::new(&known_terrain.metal_nodes, cfg)` per side runner; keys = index into that public list.
3. Each observer poll (actor snapshot only): `ledger.observe_sight_sweep(now, unit_id, pos, own_sight_ranges[unit], &snapshot.contacts, &terrain_clear)` for each owned unit with a known sight range (`terrain_clear` = host terrain-LOS predicate, e.g. TerrainNavigation LOS); `ledger.ingest_contacts(now, &snapshot.contacts)` otherwise; own armmex completion/loss -> `SiteEvidence::own/own_lost` (use `key_near(pos, cfg.claim_radius)`); host placement refusal -> `SiteEvidence::rejected(key, tick)` (no reason/identity).
4. In economy.rs replace the `s.contacts ... < 120 + position_error` filter with `ledger.decide(key, now, HostChecks{route_safe, exposure_acceptable, contact_conflict})` (or `offers()`); `contact_conflict` should still run the host's actual claimed-contact check. Only `OfferDecision::Offer` may produce an armmex position; Unknown is never offered, so nodes outside any owned unit's confirmed sight (far expansions) are no longer offered until scouted/seen.

Policy defaults (prototype, conservative, not BAR facts; `ExpansionConfig::default()`): vacant TTL 600 ticks (20 s); sight/ghost occupancy 9000 ticks; radar/sonar/remembered occupancy 900 ticks (expiry -> Unknown, still not offered); rejection cooldown 900 ticks doubling to 7200 (escalation forgotten after a further 7200 quiet ticks, count capped at 32); contact_radius 120 and claim_radius 160 mirror economy.rs; footprint_radius 64 (prototype). Bounds: <= 128 nodes, <= 512 contacts per ingest, fixed-size state.

Semantics: vacancy requires footprint wholly in sight AND terrain-clear LOS AND no contact near the node; radar/sonar/ghost/remembered can only mark occupied; newer confirmed sight overturns older occupancy; ties go to the conservative (occupied) claim; rejection invalidates earlier vacancy and a fresh sighting is required afterward; own structure is authoritative until `own_lost`, which returns to Unknown. Decision order: UnknownNode, ZeroYield, rejection cooldown, owned, occupied, no fresh vacancy, contact conflict, unsafe route, exposure.

Tests (no Cargo; Cargo was busy with root's window, so I used plain rustc against existing rlibs, read-only, output in my scratchpad): `rustc --edition 2024 --test crates/ach-minibar/tests/expansion_knowledge.rs -L dependency=runs/ach-809/target/debug/deps --extern ach_core=runs/ach-809/target/debug/deps/libach_core-3b0e28c12db4d320.rlib -o <scratch>/exp_test.exe` -> 14 passed, 0 failed; module also compiles warning-free as a lib. Root's cargo command: `cargo test -p ach-minibar --test expansion_knowledge -j2` (existing ach-809 target).
Covers: absence of contacts is not vacancy; blocked LOS/partial footprint; radar/sonar/ghost/remembered never prove vacancy and expire to Unknown; contact age/position error; stale/future/tie evidence; rejection cooldown, doubling, cap, reset, coarse/no identity, fresh sight required; ownership/loss; host check ordering and fail-closed default; deterministic ordering and ties; paired-hidden-world agreement (also arrival-order independence across nodes); bounded state under 20k evidence items; invalid input; expire() canonicalization.

Limitations / follow-ups: economy.rs wiring and observer sweep not done (root-owned); an unseen far mex is now never offered, so scouting/vision (e.g. the opening scout) is needed to unlock far expansions, and home-adjacent nodes only qualify while in an owned unit's sight; contacts near a node are treated as occupied even if they are mobile units (conservative); `observe_sight_sweep` trusts the host's terrain LOS predicate and the sight radius; TTLs should be re-tuned from native evidence.

## Root binding07:36UTC

Module is exported. Root host now has opt-in adaptive_economy.observed_expansion_sites=false by default, with per-side runtime and two passing host tests. It retains actual contact/route/exposure/egress guards; knowledge is a prerequisite, not safety proof. Root is running your focused Cargo tests as part of integration. Coarse rejected-job feedback is deduplicated by JobId; follow-up test adds rejection then renewed LOS before cooldown expiry. No edits needed from you to root files.
