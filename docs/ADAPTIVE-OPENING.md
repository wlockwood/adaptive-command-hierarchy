# Adaptive opening qualification

The optional opening controller now chooses further metal, power and local defenses after its commander/factory/constructor bootstrap. It runs real MiniBAR construction, streamed spending, production and combat. These are finite qualification episodes; they do not train or promote a learned economy policy.

The sibling MiniBAR checkout must include the [opening protocol](../patches/minibar-opening-protocol.patch), [builder utility](../patches/minibar-builder-utility.patch), [canonical build priority](../patches/minibar-build-priority.patch) and [nearest discrete metal](../patches/minibar-discrete-metal-nearest.patch) layers. These are already applied in the current qualified workspace. The older combat bootstrap's eight patch flags do not install these additional opening layers. For another checkout, inspect their baseline hashes and run `git apply --check` before application; never force a patch over unrelated edits. The canonical priority patch includes its incremental and expiry-test fixes, so do not apply those again. Baseline/application details are in the [priority integration report](../agent-board/completed/2026-11.md#ach-1127).

Current power forecasts also require the read-only
[owned current-work API](../patches/minibar-own-current-work.patch), applied
after those opening layers. It exposes only an owned live unit's currently
applied construction, repair and reclaim orders. It changes no resource income,
unit statistics or command behavior. This lets the Adapter distinguish confirmed
zero-expense reclaim from an unconfirmed request; expected future reclaim income
is still excluded. The patch includes four native API regressions. Check it with
`git -C ../minibar apply --check ../adaptive-command-hierarchy/patches/minibar-own-current-work.patch`
before applying it to another compatible checkout. Frozen older trainers retain
their original Native source and must not be silently rebuilt or replaced.

Build the runner with `cargo build -p ach-runner --release --bin ach-opening`. Use a fresh output directory for each episode. Frozen qualification contracts and their ledgers must never be edited or reset.

Scenarios live in `examples/bar-opening/expansion/`: open variable-wind and ridge no-wind layouts, each with scripted baseline, rolling construction and protected forward construction. Inputs and starts are matched within a layout. The maps deliberately include contested public metal. A scripted baseline may fail on terrain; report its actual outcome rather than moving its sites afterward.

For a new bounded evaluation, copy the qualification template into a new run directory before executing any episode:

```powershell
New-Item -ItemType Directory runs/my-opening-review
Copy-Item examples/bar-opening/expansion/qualification-template.json runs/my-opening-review/qualification.json
target/release/ach-opening.exe --scenario examples/bar-opening/expansion/open-protected.json --out runs/my-opening-review/open-protected --qualification runs/my-opening-review/qualification.json
```

The template allows at most six physical calls and four capture attempts. Each attempted episode counts, including failures. The runner records executable, source-input and native-patch identities. Replay captures are enabled by the scenario; compact scenarios record outcomes/checkpoints without a replay. Existing development runs may use a separately frozen executable and target directory.

Open the output `replay.html`. The opening panel shows actual job milestones, income and recorded builder assignments. Priority history shows which builder/project was elevated, expiry and clear reason; economic history explains offers, admission deferrals and retirement. Perspective controls preserve the selected historical actor view; referee data is an explicit developer view. Controller failures retain `failure.json` and, when available, owned `failure-diagnostics.json`; failed partial runs are not teaching evidence.

Priority uses native streamed resource demand, never a full-cost cash reserve. One project and at most two builders can be high per team. Leases end after 30 seconds at most, or after three seconds without progress; completion, cancellation, loss, unsafe work and reassignment also clear them. A ten-second cooldown prevents constant priority rotation. Lifetime investment authorization remains separate from the native metal/energy bank.

Construction requires legal public terrain/body clearance and a source-backed placement. Forward work requires real armed non-scout escorts; the commander stays tethered to home. Pending economic offers expire even if the selected builder vanishes or the site becomes unsafe. Expired undispatched offers spend no resources and do not consume dispatched-work quotas; their sites have a cooldown before reconsideration.

The current production queue supplies a bounded source-backed unit mix. Factory composition, construction strategy and guard allocation are not yet learned together. Do not infer a defensive improvement from tower count alone: require actual pressure on assets/builders, retained income, losses and temporal resource/combat metrics. See [implementation results](../design-docs/ACH-Protected-Expansion-Results.md) for observed limitations.

Land-factory placement also reserves a source-sized front apron and a short class-specific route beyond the base. Compact power/defense planning and scripted Build orders share this guard. [Factory egress validation and measured cost](../design-docs/ACH-Factory-Egress-Results.md).
