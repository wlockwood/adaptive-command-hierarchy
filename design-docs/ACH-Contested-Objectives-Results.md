# Target protection and contested scenario results

The original HOLD-versus-DEFEND setup exercised controller plumbing but did not give either side a reason to attack. Those fixtures were insufficient evidence of contested mission behavior. This change implements the approved asset-protection definition and gives every shipped scenario an attacker with a reachable opposing objective.

DEFEND means keeping one designated friendly stationary asset alive through the deadline. Enemy intrusion and asset damage do not independently fail it. Loss of the exact asset fails it immediately; a replacement does not count. Defender casualties are separate diagnostics. Automatic troop preservation leaves defense active and reports risk; explicitly abandoning protection, including switching to a different asset, records failed protection for the previous objective.

The defense, reinforcement and developed-base fixtures pair protection with destruction of the same named factory by the same deadline. Their referee outcomes are complementary. Other fixtures oppose holding, withdrawal or delay with a raid, or use opposed raids. Both sides can achieve different tactical subgoals during a fight; those records are not match win rates. Sensor fixtures retain restricted awareness, so entering physical weapon range does not guarantee legal detection or damage.

Open the qualified asset-defense episode:

```powershell
Start-Process .\runs\defense-qualification-final-20261019\defend-7\replay.html
```

To generate another episode, choose an unused output directory:

```powershell
cargo run -p ach-runner --locked -- --scenario examples/defend.json --out runs/asset-defense
Start-Process .\runs\asset-defense\replay.html
```

The inspector now names the actual objective and protected asset, including its legally observed health. Named spawns bind scenario `mission_targets` to adapter-local entity IDs. New DEFEND runs require an explicit own stationary noncombat asset; a named RAID target must be disclosed at its initial legal observation. Legacy recordings retain their original explicit objectives and remain available for action-only reconstruction.

## Qualification

| Check | Result |
| --- | --- |
| Locked/offline Rust workspace | 137 passed; zero failures |
| Explicit Rust/JavaScript identifier integration | 1 passed separately |
| JavaScript presentation model | 11 passed |
| Formatting and strict all-target Clippy | Pass |
| Offline Chromium inspector | Playback, ownership, legal views, new goal/asset labels, combat and mobile checks pass |
| Native release sweep | 26 runs: all 13 scenarios with seeds 7 and 19; zero engine rejections |
| Opposing pressure | Every attacker advances more than 40 world units and reaches opposing weapon range |
| Asset outcomes | Shared target and deadline; protection versus destruction are complementary in all six asset cases |
| Production | Reinforcement still reaches acknowledged ownership on time under attack |
| Legacy evidence | Existing ach-demo reconstructs with original five files unchanged |

The [portable receipt](qualification/2026-10-19-contested-objectives.json) records executable/source identities, native pressure metrics, outcomes and browser qualification. Local episode evidence is in `runs/defense-qualification-final-20261019/`; browser screenshots and receipt are in `runs/defense-browser-qualified/`. Generated runs remain ignored by Git.

The [one-pass review](../agent-board/completed/ACH-302-defense-review.md) found one Important edge case: switching from one protected asset to another canceled the original protection as an ordinary supersede. The coordinator corrected the closure to failed protection abandonment and verified both changed-target and unchanged-target revisions with a failing/passing regression. No second independent review is implied.

## Limits

Withdrawal and overtaking use a 15-tick execution cadence because frequent route replacement can stall the approximate MiniBAR mover against a moving target. Tests qualify these specific fixture approaches rather than arbitrary pursuit. MiniBAR was not modified. The included units remain synthetic, and these results do not establish competitive bot strength or BAR/Recoil fidelity.

The episode horizon now covers the later of both side deadlines, capped by the scenario tick limit. Referee goals are recorded when satisfied: reaching a destination earlier is not erased by subsequent combat, and protection through an earlier deadline is not erased by a later destruction. Use the same deadline for complementary asset missions. Actor RAID reports remain uncertain about destruction when the legal observations supply no death confirmation.

Optional outcome fields report protected target identity, final health fraction and health deficit from the initial fraction. Health deficit is not cumulative received damage. Capture/recapture, mobile escorts, groups of protected assets, trained policies and full BAR hosting remain outside this change. The inspector and this milestone remain uncommitted in the shared working tree.
