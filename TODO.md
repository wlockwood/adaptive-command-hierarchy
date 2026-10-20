- Ensure that we try starting conditions other than "two forces facing each other within firing range". We need:
  - Head-on, crossing, or overtaking.
  - Neither side is aware of the other, one side is aware of the other, both sides know about the other. And within each of these is radar vs LOS contacts.
- Late game starting snapshots so we don't hyper-optimize for the first five minutes. We could probably base these off of replay data.

## Implementation sequence

Plan position: [checkpoint after initial S1 comparisons](design-docs/ACH-Plan-Checkpoint.md). Full S1 qualification and S2 learning remain ahead.

- [x] **Initial fixed formation comparison (ACH-401/402):** compare each applicable fixed formation with the current heuristic under matched scenarios, seeds, opponents and executors. [Results](design-docs/ACH-Formation-Baselines-Results.md); this is the initial infrastructure for [training workflow S1](design-docs/AI-Training-Workflow-v2.md#42-s1--establish-selection-baselines-and-headroom).
- [ ] **Qualify useful selection headroom:** strengthen the mission-aware heuristic and add separate scenario families for range disadvantage, mixed ranges, force ratios, terrain, seed-sensitive mechanics and mode changes within an engagement. Current seeds 7/19 yield identical reported metrics; one reinforcement fixture favors ENCIRCLE while authorized DELAY regresses. Keep development and future held-out families separate before drawing learning conclusions.
- [ ] **Small trainable squad selector:** define legal mission/role-conditioned features and five outputs, preserve executor state, and add checkpoint loading before optimizing weights.
- [ ] **Native parallel training path (BACKLOG, ACH-410):** persistent Rust worker pool, compact metrics, MiniBAR evolutionary optimizer reuse, sampled replays, checkpoint/resume, held-out promotion and useful generation progress. Preserve native physics/sensors/command semantics and measure scaling. User requested backlog; do not start this ahead of baseline/selector foundations.
- [ ] **Learning comparison and promotion:** compare learned selection against fixed modes and the strongest qualified heuristic; keep the heuristic if gains are insufficient.
- [ ] **Higher hierarchy learning and full BAR adapter:** follow the staged [training workflow](design-docs/AI-Training-Workflow-v2.md) after lower-level competence and mechanics qualification.

Completed foundations: [first POC](design-docs/ACH-First-Milestone-Results.md), [offline inspector](design-docs/ACH-Replay-Inspector-Results.md), and [target protection/contested scenarios](design-docs/ACH-Contested-Objectives-Results.md). The first POC plan's old unchecked bullets are historical; completion evidence and declared limits govern delivered scope.
