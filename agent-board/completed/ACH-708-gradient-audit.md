# ACH-708: Independent gradient and execution audit

Status: DONE; Claude completed one independent pass, coordinator resolved findings. The user explicitly asked to use Claude/cheap helpers. Claim the row in index.md and preserve other agents' entries.

Read design-docs/ACH-Gradient-Training-Plan.md and inspect the current working tree. Root owns implementation and source integration. Review only; write agent-board/completed/ACH-708-report.md. Focus on reproducible correctness findings and add a minimal failing probe if useful under ignored runs/ach-708. Do not edit product source or frozen overnight files. MiniBAR sibling is read-only for you; root applied patches/minibar-splash-surface.patch after isolated 503-test qualification.

Priorities: (1) actual plan intent to routing and structured diagnostics, (2) actor-only policy trace data and correct behavior log probability/masks, (3) supervised teacher validity on learner states, (4) PPO clipping, return/advantage/value math, sampling and exact-resume/source identity. The trainer module is currently being implemented by a helper; math module and compact native API are available now. Do useful independent review immediately, then inspect completed trainer once visible. Avoid treating lack of useful learned behavior as a math bug without evidence. Preserve schema/reward/fixtures and development-only selection.

Relevant new files: crates/ach-core/src/navigation.rs, platoon_policy.rs, runtime.rs; crates/ach-minibar/src/runner.rs; crates/ach-train/src/gradient.rs and gradient_training.rs. Root will perform full workspace verification and actual campaigns. Report severity, exact path/line, triggering case and bounded recommendation. One fresh review pass; no endless review loop.
