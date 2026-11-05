# ACH-1112: opening replay economy and jobs

Status: DONE. Reviewed by Codex on October 30, 2026.

Review disposition: Replay panel is integrated into app.js and supports historical own-side selection, strict referee/final-horizon gating, safe text and truthful lifecycle identities. Reported early browser integration gaps were closed by root's integrated recording checks; ACTIVE page is stale.

Evidence and validation scope: [October 30 review](../../design-docs/ACH-Task-Board-Review-2026-10-30.md). Delivery closure does not enable an experimental default or establish promotion. Earlier status, owner and source-window notes below are historical.

---

Status: ACTIVE. Owner GPT helper. Independent UI component for the approved opening milestone.

Own only NEW `crates/ach-runner/viewer/opening.js`, `opening.test.js` and `ACH-1112-report.md`. Root owns Rust payload/capture/HTML assembly and the existing viewer hook. No edits to other viewer files, Cargo or native episodes. Node pure tests allowed.

Public interface `ACHOpening.render(data,tick,side,referee)` renders optional `data.opening.samples` and events. Each sample has tick and side records with economy, income, capacity and job evidence. Use latest sample at or before selected tick; no future samples in actor display. Actor mode shows selected side only; referee may show both. Show actual income separately from stocks, build state/progress, spending and first income. Use safe DOM text, keep old replay behavior when opening data absent, and retain existing firing/damage/terrain display.

Root/helper froze payload fields in messages. Deliver focused time/side/missing-history tests and a report. No claim of browser validation from Node tests.
