# Finite terrain refusal: native protocol qualification

Four separately registered 120-tick native cases passed. The explicit request temporarily cancels movement and clears the firing preference, waits for actual delivery receipts and physical stopped observations, and expires without replacing or completing the original mission. The option remains off by default.

| Case | Resets issued | Both acknowledgments delivered | First stopped claim | Original movement resumes |
| --- | --- | --- | --- | --- |
| Control | None | Not applicable | None | Continues normally |
| Dense feedback | 15 | 16 | 21 | 90 |
| Six-tick polling | 18 | 24 | Never: adjacent observations unavailable | 90 |
| Clear-fire receipt withheld | 15 | Never | Never: clear-fire delivery unknown | 90 |

The dense stopped claim follows both acknowledgments and two consecutive known stopped observations. Native acceptance of the withheld clear-fire command does not count as delivery to the bot. Sparse native poses are available to the auditor, but the executor cannot use observations it did not receive. All treatments retain the original mission and regain more than 75 world units of displacement during ticks 90–119. All 13 native actions were accepted.

The new allowance is closed: four calls spent, zero retired, no retry, optimizer update or promotion. The [controller closure](../runs/ach-terrain-refusal-live-20261103/native-v2/controller-v1/closed.json), [root contract](../runs/ach-terrain-refusal-live-20261103/native-v2/root-contract.json) and per-case audits preserve the raw qualification. The frozen driver receipt is `6d6d07a6f92b639bebc9c379b7fb8091554c033f29e44d5a6f65f55a22da5065`.

Source regressions also verify expiry resumes the original mission with complete or missing clear-fire acknowledgment. This evidence covers an explicit finite refusal protocol. ACH-1054 remains open for a coherent same-context five-choice executor, coordinated staging and useful terrain choices; it does not justify route-model training.
