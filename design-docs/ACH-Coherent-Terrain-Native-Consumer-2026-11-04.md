# Complete-group terrain choices: native consumer results

The real executor now applies Shortest and Safer choices to complete named platoons in MiniBAR. Explicit Default preserves the ordinary controller's actions and physics. This qualifies the first consumer integration, not a trained terrain policy, useful high-ground Station behavior or coordinated passage through a choke.

The fixed test has two friendly platoons with separate Destroy objectives and live opponents. The main platoon has two Pawns; the secondary has one. All five arms use the same seed, units, goals and public map. This is an implementation check, not a resource-parity training curriculum or a general combat benchmark.

| Arm | Main objective tick | Secondary objective tick | Episode end | Own losses | Actual selected main-group choices |
| --- | ---: | ---: | ---: | --- | --- |
| Off | 200 | 303 | 307 | One Pawn | Ordinary controller |
| Default | 200 | 303 | 307 | One Pawn | Default |
| Shortest | 183 | 309 | 313 | One Pawn | Shortest on three decisions, then guarded fallback |
| Safer | 200 | 303 | 307 | One Pawn | Safer on four decisions, then guarded fallback |
| Station | 200 | 303 | 307 | One Pawn | Station unavailable; Default retained |

All original friendly objectives succeed. The lost Pawn costs 54 metal and 900 energy. Shortest finishes the main objective 17 ticks sooner, but the secondary objective finishes six ticks later and the complete episode is six ticks longer. Safer has the same actions, referee data and native frames as the control. These observations do not establish a general tactical advantage.

Every case has zero rejected actions, complete full-rate frames and an exact offline replay of actual Core inputs/outputs. The scoped native audit finds no public-terrain, original-region or current foreign-friendly-body violations. It correlates actual issued proposals with next-tick accepted receipts. Same-group traffic capacity, every cached tactical guard and universal future collision safety are outside this consumer qualification. Station remains explicitly unqualified.

The original five-call window stopped after two completed cases because its summary comparison forgot that the added diagnostic events also increase the Unit event counter. Those cases contain exactly fourteen added top-level Unit events. Independently subtracting that mechanically derived count, and removing only those diagnostic events, gives complete summary, decision and replay equality; actions and referee files are byte-identical. The original failed window remains closed at two spent and three retired. A separate three-call window ran only the unexecuted forced arms and closed at three spent, zero retired. No old allowance was reused, no optimizer ran and no policy was promoted.

Review playbacks, rendered offline from the retained captures:

- [Default](../runs/ach-coherent-terrain-20261104/native-stage-a-v1/review-default.html).
- [Shortest](../runs/ach-coherent-terrain-20261104/native-stage-a-v2/review-shortest.html).
- [Safer](../runs/ach-coherent-terrain-20261104/native-stage-a-v2/review-safer.html).

Evidence: [original closure](../runs/ach-coherent-terrain-20261104/native-stage-a-v1/native-output-v1/disposition.json), [independent control comparison](../runs/ach-coherent-terrain-20261104/native-stage-a-v1/root-offline-parity-v1/receipt.json), [three-call closure](../runs/ach-coherent-terrain-20261104/native-stage-a-v2/native-output-v1/disposition.json), and [independent raw audit](../runs/ach-coherent-terrain-20261104/native-stage-a-v2/independent-raw-audit-v1/receipt.json).

Next is a separately frozen three-member choke comparison, followed by a source-qualified useful Station case. Larger-group staging and contextual learning headroom remain explicit prerequisites for extended terrain training.
