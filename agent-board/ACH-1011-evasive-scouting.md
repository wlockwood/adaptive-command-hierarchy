# ACH-1011: evasive scouting and explicit chaff assignments

QUEUED / HOLD. User requested this task after wrapping implementation. Unassigned; suitable for Claude when work resumes. Do not start implementation or training from this task's creation alone.

Scouts should usually preserve themselves and provide useful intelligence. Unless explicitly assigned as chaff, they should avoid committing to combat and use irregular circling around discovered enemies when that can safely maintain observation. This is the user's requested behavior; the details below guide implementation and validation.

## Behavior

- Distinguish an assigned reconnaissance job from an explicit chaff/screening job; do not infer expendability merely from a cheap unit definition. Chaff may deliberately draw fire under its assignment. Release that exception when the assignment ends or changes.
- For reconnaissance, favor observation and survival over firing or pursuing enemies. Shared platoon engagement must not automatically turn a detached scout into an assault unit. Preserve existing treatment that prevents detached scouts from stalling the main force.
- When feasible, circle or make lateral passes around discovered forces near useful observation range, outside known weapon reach with a margin. Add bounded, irregular changes of direction, speed or orbit radius so movement is harder to predict. Use reproducible seeded variation, finite motion persistence and command throttling; avoid tiny alternating orders that merely stop the unit or waste its turning time.
- Consider all legally known nearby threats and the route between positions, not just distance from the chosen contact. Respect movement capability, terrain, map bounds, mission authority and unit footprints. Use existing BAR-backed unit and weapon data.
- If sight range cannot safely exceed enemy reach, threats overlap, or the scout is cornered or damaged, prefer escape, another observation angle, or a bounded peek followed by withdrawal. Losing contact is preferable to orbiting inside a lethal firing envelope. Handle stale/uncertain contacts conservatively without referee knowledge.
- Continue the reconnaissance objective: report discoveries and refresh valuable contacts, then move on when appropriate. Do not circle an irrelevant target forever or count survival without useful intelligence as success. Incidental fire is acceptable only when it does not compromise reconnaissance movement or safety.

## Implementation and evidence

First trace the existing scout assignment, platoon engagement and unit movement paths. Propose a bounded role-aware change at the appropriate hierarchy level; avoid unit-ID rules, scenario-specific coordinates or a separate learned brain per scout by assumption. Log reconnaissance/chaff assignment, observed threat, chosen orbit/escape action and fallback reason so replays explain the decision.

Compare matched ordinary MiniBAR runs against the current controller using actual unit statistics. Cover a lone defender, multiple overlapping threats, slow artillery versus fast/direct weapons, insufficient safe sight range, contact loss, map/terrain confinement, and explicit chaff assignment and release. Include a mixed platoon case to verify scouts neither charge with it nor prevent its engagement.

Measure scout survival/time alive, damage taken, useful discoveries/contact freshness, reconnaissance objective progress and command churn; report combat results separately. Require zero rejected commands and legal observation use. Watch full replays to verify actual evasive motion and continued scouting. Jitter is a proposed tactic, not an assumed counter to every weapon: retain failures and demonstrate a useful survival/information tradeoff before promotion or substantial training.

No blanket combat reward, mission-goal relaxation, omniscient threat avoidance or default promotion is authorized by this task brief. Coordinate with the pending station-recovery qualification and preserve its existing evidence.
