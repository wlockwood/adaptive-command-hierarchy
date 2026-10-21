# ACH-410: Native parallel training path

Status: implemented for the authorized functional-platoon campaign under ACH-503. The user subsequently requested continued implementation and training through functional platoons. Persistent Rayon workers evaluate whole native episodes with shared parsed map/catalog data and compact metrics; the MiniBAR ES supplies optimization and resumable state. The original backlog proposal below records the starting scope. No simulator physics were accelerated.

Proposed scope: native release Rust batch runner with independent persistent workers; shared immutable data and MiniBAR's generic evolutionary optimizer; one squad formation-selection policy with higher brains/executors frozen. Ordinary evaluations keep compact outcomes/constraints, source identity once per run, and selected diagnostic replays. Preserve native ticks, sensor history, authority and command timing; prove parity with evidence mode. Add checkpoint/resume, matched opponents/seeds, train/development/held-out partitions and useful per-generation progress. Measure scaling; do not infer learning gains from shaped fitness or one seed. PPO can later reuse the task interface. No GPU rewrite is implied.

Starting diagnostic: 49–150 20-simulated-second ACH episodes/s on one worker with full internal traces but no exports, for small synthetic fixtures. First completed platoon experiment: 26,166 episodes and 14,407,500 ticks, about 379 episodes/s with eight workers. This is one workload measurement, not proof of scaling or learned gains.

Depends on fixed/heuristic baselines, a legal selector schema and checkpoint-loading support. See [TODO](../../TODO.md) and [training workflow](../../design-docs/AI-Training-Workflow-v2.md).
