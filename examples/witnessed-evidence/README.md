# Raid with witnessed kill confirmation

Run from the repository root after bootstrap has verified the native witnessed-destruction patch:

```powershell
pwsh -NoProfile -File tools/bootstrap-minibar.ps1 -ApplyEvidencePatch
cargo run --release -p ach-runner --locked -- --scenario examples/witnessed-evidence/raid-observed-target.json --platoon-model models/platoon/coordinated-ppo-2026-10-20.json --seed 31 --out runs/my-witnessed-raid
Start-Process .\runs\my-witnessed-raid\replay.html
```

This is the existing ringed-nest development geometry with the same BAR catalog, map, objective, units and deadlines. Both bots explicitly use Coordinated execution; side 0 additionally sets `destruction_evidence: "witnessed"`. The command loads the saved, unpromoted best640 model. This is a reporting/lifecycle comparison, not a new independent test family or a model-performance gain.

An actual hostile-unit kill witnessed in line of sight is delivered through side-scoped feedback. The actor can then complete its exact-target raid and withdraw under the existing terminal behavior. The replay timeline shows when that side received the witnessed event, with the original event tick in its detail. Referee results remain a separate final-tick view.

The default policy remains `off`, so historical controls still behave as recorded. An unseen or radar-only kill is unresolved by this first evidence implementation, and missing contacts alone never prove destruction. Some BAR kills leave no wreck; witnessed confirmation does not require one. Wreck association and the full BAR adapter remain future work.

Regional Attrition retains the referee's existing step-start membership rule. It needs an exact LOS position from the immediately preceding step as well as the witnessed death; a victim first seen only at death remains unconfirmed for that regional goal. This limitation does not prevent exact-target Destroy confirmation.
