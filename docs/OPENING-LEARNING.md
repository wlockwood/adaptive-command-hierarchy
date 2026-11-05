# Opening policy development

The commander opening can construct economy, produce units and run several objectives. The new opening policy chooses **when to defer or invest in an extractor, power or an LLT**. Builder, site, route and safety decisions remain with the existing host. It does not yet choose factories, army composition or arbitrary building layouts.

The overnight hybrid campaign trains platoon behavior on its frozen inputs. It does not train this opening policy. Leave that campaign running independently.

## What runs today

`investment_policy` is optional in an opening configuration. Absent preserves the existing scripted behavior. Teacher mode records legal decisions and follows the first legal scripted offer. Greedy and sampled modes use a validated four-action, 51-input model. Inputs come from actor knowledge; rewards and casualty accounting stay outside the actor.

Teacher instrumentation passed a paired physical check: results were identical after removing only the display name and added decision records. The two sides had 10 and 12 decisions with more than one legal choice, including legal LLT choices. This establishes a usable decision boundary, not a learned improvement.

The offline optimizer is available with:

```powershell
cargo run --target-dir runs/ach-809/target -j2 -p ach-train --bin ach-opening-learn -- --help
```

It supports `init`, `reserve`, `update` and `fail`. All transitions write a new directory containing `checkpoint.json`, `actor.json` and `receipt.json`, and refuse existing outputs. Inputs remain unchanged. Checkpoint arguments name the file, not its directory.

`init` requires an explicit `OpeningPpoConfig` JSON, actor file or `identity`, seed and maximum episode count. Reserve learning episodes before an externally metered rollout; failed reservations remain consumed. `update` requires arrays of validated `OpeningEpisode` and `PairedReference` records. Teacher and greedy records can train the critic but cannot update the actor. Checkpoints preserve actor, critic, optimizers, sampling state and episode budget for exact optimizer continuation.

The command launches no simulation. Its file receipts use labeled, noncryptographic FNV-1a-64 fingerprints. Frozen native qualifications separately retain SHA256 receipts. The learning episode ledger is not a substitute for a global budget that also counts reference and evaluation calls.

## Validate real opening results

The adapter now converts a frozen opening result into checked optimizer evidence. Its command is read-only and prints JSON:

```powershell
cargo run --target-dir runs/ach-809/target -j2 -p ach-train --bin ach-opening-evidence -- --help
```

`reward-id --reward FILE` computes the full reward-contract identity. `convert` requires `--binding`, `--reward`, `--result`, `--manifest`, `--actor` and `--catalog` files. The binding registers expected SHA256 receipts, native source identities, scenario/seed/side/horizon and actor update index separately from the files being checked. Hashes identify consumed bytes; they do not authenticate who produced a run. The frozen catalog validates source costs, and the actual model validates every recorded investment logit and probability.

The checked output contains an episode, raw reward components, receipts and a scripted reference only for Teacher behavior. Sampled or greedy output cannot become its own reference. Feed episode/reference arrays into the existing optimizer command only after the external call ledger and paired baseline agree. Generic replay decisions may be thinned, but the investment trace must be retained intact.

Rewards require explicit temporal normalizers/weights, energy-to-metal exchange, casualty/spend/time normalizers and penalty weights. Active losses use catalog replacement costs. Canceled/lost unfinished projects use actual spend; a destroyed active frame is not also charged its construction spend. Unassigned builder time is separate. Native resource acquisitions include reclaim and usable-time includes retained resources; it does not prove that extra power was productively consumed. Do not add reclaim a second time.

`horizon_work` has no default. `require_terminal` refuses unfinished jobs. `allow_recorded_wip` accepts honest censored work at the exact full finite horizon, reports its spend separately, and invents neither completion nor an abandonment penalty. An incomplete run always refuses. This is a terminal five-minute objective; it is not a bootstrap estimate for a continuing game.

The [offline audit](../runs/ach-1154/offline-audit.json) converted both sides of the existing capture, preserved evidence across a derived compact result, and completed a critic-only optimizer update. All 126 rows are Teacher evidence: zero actor samples, zero actor optimizer steps, actor unchanged. Its reward coefficients are validation fixtures, not a selected production objective or learned improvement.

## Next required integration

Do not start a long opening PPO campaign yet. The evidence adapter and `tools/opening_pilot_plan.py` call-accounting helper are implemented. A bounded external rollout driver must connect them to actual sampled runs and the optimizer, register each call's actor checkpoint/update identity, verify whole-layout membership, preserve failures, compare paired references, and enforce process deadlines/output limits. The accounting helper records reservations; it cannot kill a runaway process or stop an external writer. Learning retries require new episode reservations, and failed native calls remain counted. The declared reward still needs prospective qualification as BAR utility.

Whole-layout generation and a finite scripted baseline sweep planner are implemented and tested. Generated layouts still need native qualification. Selection and held-out layouts must remain separate; testing more seeds of a training layout is not held-out evidence. See [the sweep guide](OPENING-SWEEP.md) and [current results](../design-docs/ACH-Contested-Opening-Results.md).
