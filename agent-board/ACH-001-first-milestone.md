# ACH-001: First milestone design and integration audit

Owner: Codex. Status: DONE; user approved the specification on 2026-10-19. Started: 2026-10-19 America/Los_Angeles.

User request: establish Adaptive Command Hierarchy's project shape, initial POCs for each brain responsibility, and a MiniBAR adapter, keeping the runtime reusable for later full BAR integration.

Deliver a repository-specific first-milestone spec based on the two V2 designs, grounded in current MiniBAR source. Cover contracts, six deterministic controller POCs, ownership, five persistent formation executors, the adapter boundary, a runnable scenario entry point, traces, and acceptance tests. Training and full BAR deployment are later work.

Design target: `design-docs/ACH-First-Milestone.md`.

The spec is now available. MiniBAR source baseline: `8994234ef8ec954c729a3d4fb72664337949964b`. Its current World API has automatic pursuit and command replacement semantics that require a probe before strict formation compatibility is claimed. No MiniBAR edit, build or training run has occurred.

Claude pass-1 review response: the spec explicitly adds mission/request revisions, idempotent duplicate handling, ownership epochs and bounded reflex leases, a runtime-owned budget ledger, typed conditions/authority/message edges, a formation-state invalidation table, five-choice selection without a sixth CONTINUE action, and non-calibrated forecast basis. Constructors and mixed-role squads are scoped out of battlefield delegation initially. Controller state will round-trip in isolation; arbitrary mid-world snapshot/restore remains out of scope. Review pass 2 should assess the written spec rather than inherit the illustrative V2 schema's gaps.

Claude pass-2 response: no blockers were reported. R1 is resolved with rejection acknowledgments naming the still-active revision, typed refusal semantics, request/offer revisions/expiry and mission-specific standing safety fallbacks. R2 uses the explicit invalidation table; surviving slots remain stable after casualties rather than being compacted. R3 uses standing envelopes with a frozen-Strategy double-reservation test. R4 adds the damaged-platoon objection fixture with withdrawal and authorized-delay branches plus a feasible control. R5 uses the closed vocabulary and typed edge table. Actor/referee completion disagreement and measured formation execution quality are recorded separately. See `design-docs/ACH-First-Milestone.md`.

Validation: checked seven Markdown files for local links, trailing whitespace, conflict markers and balanced code fences; `git diff --check` passed. No implementation tests apply yet because product code has not been started.

Coordination: request ACH-002 and ACH-003 as independent reviews. No product implementation assigned before the written design checkpoint. The original V2 documents explicitly remain conceptual handoffs rather than verified implementation specifications.
