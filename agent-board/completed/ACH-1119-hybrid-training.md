# ACH-1119: hybrid training experiment

Status: COMPLETE / EXPERIMENT VERIFIED. Owner: Codex. User approved 16 pipeline + 16 batch workers after architecture discussion.

Spec: [Hybrid training](../../design-docs/ACH-Hybrid-Training-Spec.md). Plan: [Implementation](../../design-docs/ACH-Hybrid-Training-Plan.md).

Reservation: new native IPC module and minimal `ach-train` hooks, new Python coordinator/registry and tests; no ach-core/minibar/opening edits. An isolated Cargo target will be used; no shared Cargo output or existing frozen executable changes. Bounded native verification only; no long training launch. Native implementer must coordinate builds through root. Existing opening-source agents keep ownership of their files.

Ledger: user-approved whole-match stage first. Native streaming and in-match tick progress/checkpoints remain deferred. Source checkout is dirty and user requests this exact local runtime, so edits stay narrowly in place; no Git integration or cleanup of other work.

Preflight: native→coordinator IPC contract shares schema/hash semantics, fixed in spec; registry→coordinator API must use complete-only panel ranking; native/registry files disjoint. Root owns coordinator/native integration and prepared profiles, never concurrent edits to implementer files. Historical baseline stays selectable. No other active board task reserves ach-train.

Delivered and reviewed: [Workflow](../../design-docs/ACH-Hybrid-Training.md), [qualification results](../../design-docs/ACH-Hybrid-Training-Results.md). Native IPC, continuous match scheduler, exact-version learner, complete-panel registry, CPU/slot metrics, 16/16 launcher and batch-only fallback. 162 Rust tests and 466 full Python tests passed, including 45 hybrid tests. Final 95-second 32-slot trial committed 3 batch / 11 pipeline updates with no native failure; hard interruption recovered and continued with original deadline. Independent review findings repaired and re-reviewed. Neither architecture is promoted as superior.

No extended training, production promotion or commits. Existing frozen runs hash-verify. Storage verification compressed only this task's 26,735 files with every byte hash unchanged; removed only this task's isolated debug/intermediate release caches, retaining qualified executable and evidence. Disk headroom remains tight near the 10 GiB guard, which can end a requested long run early. Original normal resource limits remain enabled.
