# Workshop setup, files and troubleshooting

For placing and testing your first defense, start with the [workshop guide](WORKSHOP.md). For result interpretation, use the [outpost assessment guide](OUTPOST-ASSESSMENT.md).

## Open or launch

First try [http://127.0.0.1:8877](http://127.0.0.1:8877). If it loads, use the existing workshop. If it is unavailable, run from the ACH repository root: the folder containing `Cargo.toml` and `tools` (for example, `D:/code/BAR/adaptive-command-hierarchy` in this workspace).

```powershell
python -B tools/serve-defense-workshop.py
```

Keep the terminal running. **Ctrl+C** closes that server and cancels its active evaluation. Serving the app, opening the guide and applying **Quick first test** do not start a battle; **Test defense** does.

The default prepared inputs are `runs/defense-workshop-inputs-v1/bundle.json`, default data is `runs/defense-workshop/`, and the default preserved evaluator is `runs/defense-budget-native-v9/ach-defense-template.exe`. Check those paths in your checkout rather than assuming they exist on another machine.

Check readiness without serving or simulating:

```powershell
python -B tools/serve-defense-workshop.py --check-only
```

For a separate set of examples, use a new data directory and port:

```powershell
python -B tools/serve-defense-workshop.py --data runs/my-defense-examples --port 8883
```

Open `http://127.0.0.1:8883` for that instance. Its library belongs to the selected data directory.

## Prepare another source bundle

The launcher expects a complete prepared bundle. To use a fresh source snapshot, prepare a new directory and choose it explicitly:

```powershell
python -B tools/prepare-defense-workshop.py --out runs/defense-workshop-inputs-v2
python -B tools/serve-defense-workshop.py --bundle runs/defense-workshop-inputs-v2/bundle.json --data runs/my-defense-examples
```

Preparation uses the registered Supreme Isthmus / All That Glitters source-map plan and local BAR source checkout. It never overwrites a completed bundle. Inspect available custom paths before preparing:

```powershell
python -B tools/prepare-defense-workshop.py --help
python -B tools/serve-defense-workshop.py --help
```

Use `--executable PATH` to select another compatible evaluator. The job snapshots its inputs and executable identity; changing them can make later assessments incompatible for comparison. Preserve prior evidence and choose fresh output locations.

## Units, budgets and duration

| Display | Meaning |
| --- | --- |
| M / E | Source metal / energy amounts |
| M + E/60 | Resource value: metal plus energy divided by 60; 570 M + 5,400 E = 660 value |
| Installed value | Sum for every placed gun, barrier and stationary artillery unit; protected extractors excluded |
| Value cap | Maximum resource value allowed for this layout, not a target you must spend |
| Build work / work cap | Separate source construction-work amount and its independent limit; not seconds or watts |
| World X / World Z / nominal range | Horizontal coordinates and distances in elmos, the game's world-distance unit |
| Footprint source square | 16 elmos per side; a 2 × 2 footprint spans 32 × 32 elmos |
| Duration per battle (seconds) | Simulated horizon for each defended or bare battle, 1–600 seconds; internally 30 ticks per second |
| Sampled foothold hold window (seconds) | Required sampled clearing-and-hold duration, 1–60 seconds; independent of battle duration |

The attack target is **installed resource value × percentage / 100**, not the layout cap. The ladder starts at 50%, steps by 10 percentage points and accepts a 50–500% ceiling. Attackers are whole affordable packets: the displayed actual value can be below target and never silently exceeds it. Unaffordable rows consume no native call and do not establish resistance.

The number of levels is `(ceiling - 50) / 10 + 1`. Multiply by selected approaches and then by two for the maximum battle count, because each trial has a separate defended and bare episode. Fresh worlds reset health and damage every time. Outpost runs through the ceiling; Survival can stop at the first qualified mission break. Unsafe/unaffordable rows and cancellation can reduce actual calls.

**Seed** is under **Evaluation settings**. Hold it fixed for a comparison. Older automation and stored settings may show `max_ticks`; 1,800 ticks means 60 seconds, and the default 3,600 means 120 seconds. Simulation duration does not predict wall-clock waiting time.

## Save, import and evidence files

**Save example** creates an immutable example. An edited copy must be saved again. A matching assessment attaches only to the exact evaluated layout and settings, including its name and notes. Set those before testing; editing them afterward also makes evidence stale. **Saved examples** reloads stored layouts and restores evaluation settings for a bound outpost assessment, including seed and hold window. **Export JSON** downloads a portable example; **Import JSON** loads its layout, after which **Save example** adds it to this server's library. Importing does not restore an assessment as current evidence.

The default data directory is `runs/defense-workshop/`:

| Path under the data directory | Contents |
| --- | --- |
| `examples/<id>.json` | Portable layout, designer notes, source hashes and matching evaluation summary when available |
| `jobs/<id>.json` | Job status and recorded wave summaries |
| `jobs/<id>/` | Snapshotted map/catalog/executable, finite preregistration, native claims, requests, results and sampled replay |

Only one native job runs at a time. **Cancel evaluation** stops its owned process and preserves recorded evidence. Interrupted native slots are spent and never silently retried. Restarting with the same data directory preserves examples and completed replay files; interrupted jobs remain labelled accordingly.

Before changing battlefield or faction, loading another example, or importing a design, save work you want to keep. A guide or tour does not replace the current layout. Comparison also leaves the current layout in place.

## Troubleshooting

| Symptom | Next action |
| --- | --- |
| Address does not load | Start the launcher from the repository root, read its terminal error, and run `--check-only` for readiness. |
| Port is already in use | Try the existing workshop first. For an independent instance, choose another `--port` and a separate `--data` directory. |
| Outpost says restart to enable, or Guide is absent | Save or export your draft. Wait for the current job to finish or cancel it, stop the known workshop launcher, restart from this checkout with the same data path, then reload the browser. |
| Missing bundle or evaluator | Verify default paths, prepare a fresh bundle if needed, or select a compatible existing evaluator with `--executable`. |
| Check layout reports errors | Resolve overlap, terrain, bounds and cost/work errors. Use exact inspector coordinates; accepted positions may be snapped to the native grid. |
| Test defense is disabled | Wait for terrain to load, place at least one defense, and let the active job finish or cancel it. |
| Previous test is stale | A layout or settings edit invalidated that result for the current design. Recheck and test deliberately; an earlier replay still shows its original scene. |
| Wave is unknown | Read the reason in its wave card. Outpost's All sampled trials and production effects has per-goal details in Time / evidence. Routing, incomplete evidence, a surviving bare control or a short horizon cannot establish resistance. |
| No useful attack at 50% | Read actual packet cost and replay. Raise the ceiling or duration deliberately; an unaffordable packet or an attack that never reaches the site is not a win. |
| No sampled replay | Some rows have no frames, especially skipped or interrupted ones. Read the recorded outcome and reason rather than treating absence as success. |
| Saved comparison is incompatible | Read the named context differences. Match challenge, targets/region, identities and settings; preserve historical evidence instead of relabelling it. |

For a server started by another terminal or helper, use its launch record to identify the specific instance before stopping it. This workspace may retain that identity in `runs/defense-workshop/server-launch.json`. Avoid starting a second server on an occupied address.

## Scope and technical records

The workshop evaluates finished layouts; construction schedules, repair, mobile QRF and bomber support are outside this editor. Shellshocker and Wolverine use recorded stationary conversions. Range rings are nominal and movement masks approximate; native validation is authoritative for this evaluator, which does not establish full BAR engine parity.

Examples form a dataset of layouts for later search or training. Saving or evaluating does not automatically train a model or promote a policy.

For repository-level implementation and audit details, read `design-docs/ACH-Defense-Workshop.md`, `design-docs/ACH-Defense-Workshop-Results.md`, `design-docs/ACH-Outpost-Assessment-Results.md` and `design-docs/ACH-Workshop-Guide.md` in the checkout.

[Workshop usage and visual tour](WORKSHOP.md) · [Outpost assessment](OUTPOST-ASSESSMENT.md)
