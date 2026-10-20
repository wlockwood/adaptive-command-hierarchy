# ACH-603: Observation-legal destruction evidence design

Status: READY. Suggested owner: Claude.

Read-only source investigation and a concrete design report. User points out that witnessed explosions and positively associated wrecks confirm kills in BAR. ACH currently drops feature observations and lacks typed observed destruction events; RAID may be referee-successful while the actor fails with evidence_unavailable.

Inspect MiniBAR's sensor filtering, forget_observed_removal, EntityDestroyed and WreckCreated, the BAR/Recoil evidence contract where available, and ACH observation/mission reporting. Propose exact typed events, identity/visibility filtering at event time (including between controller polls), retention/lifecycle and tests. Cover no-wreck kills, unseen deaths, radar identity uncertainty, nearby unrelated wrecks, reclaim/despawn versus killed, and simultaneous observer death. Do not infer all missing contacts are dead or feed the referee ledger into the actor.

Write findings to ACH-603-report.md. Do not change product Rust/Python/JS code, the sibling MiniBAR checkout, or overnight training inputs; root is qualifying and freezing that bundle. Recommend a bounded implementation for after the overnight run rather than silently changing an active experiment.
