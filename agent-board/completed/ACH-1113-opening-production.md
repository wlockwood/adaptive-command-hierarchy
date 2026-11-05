# ACH-1113: factory production lifecycle

Status: DONE. Reviewed by Codex on October 30, 2026.

Review disposition: Exclusive factory production bridge, queue acknowledgment guards, exact-frame release and independent owned-active-product proof are implemented and integrated. Missing final spend is refused; producer loss retains orphan evidence. Stage-B/C native results cover production integration; ACTIVE page is stale.

Evidence and validation scope: [October 30 review](../../design-docs/ACH-Task-Board-Review-2026-10-30.md). Delivery closure does not enable an experimental default or establish promotion. Earlier status, owner and source-window notes below are historical.

---

Status: ACTIVE. Owner GPT helper. Stage B of approved opening implementation.

Own only new `crates/ach-minibar/src/opening/production.rs`, `tests/opening_production_bridge.rs` and report. Root owns bridge field/module hooks, opening controller, Cargo and native qualification. No sibling changes or native calls.

Extend the owned opening project recorder for exclusive factory jobs through QueueProduction acceptance, owned factory state/project, nanoframe/progress, FactoryReleased and activation. Use actual native costs/progress. An accepted queue is not a completed unit. No adoption before queue acknowledgement or from a mismatched product. Leases, stable identities and duplicates remain truthful; factory loss may leave an orphan product and is not free cancellation. Empty/foreign release events must not manufacture units.

Pure tests first, root observes RED, then implement. Root will qualify source lab/constructor/mixed mobile release within Stage B's eight-call allocation. Production uses the same team roster, proposal allocator and shared permission ledger as construction.
