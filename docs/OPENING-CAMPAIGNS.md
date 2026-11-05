# Bounded opening campaigns

`tools/opening_native_campaign.py` runs several opening PPO updates through the existing opening pilot executor. It retains one optimizer continuation and one global native-call ledger. This first version chooses the final checkpoint in advance, then freezes it before evaluating the held-out layouts. It does not select an earlier monitoring winner or promote a model.

The underlying opening simulator applies one investment policy to both sides. Each episode trains only its explicitly declared focal side. Scores describe that symmetric shared-policy setting; they do not establish strength against a fixed opponent.

## Prepare the inputs

A campaign spec pins an executor spec by absolute path and SHA256. The executor spec pins the native simulator, evidence adapter, learner, layout manifest and its actual native qualification, reward/config, independent Teacher actor and initial actor/checkpoint. Use a new authorization ID and an unused optimizer initialized for exactly the declared learning episode count. Consumed pilot budgets cannot be extended by creating another campaign directory.

The spec has format `opening-native-campaign-spec`, schema_version1, and these remaining fields:

```json
{
  "format": "opening-native-campaign-spec",
  "schema_version": 1,
  "executor_spec": {"path": "D:/absolute/executor-source.json", "sha256": "REPLACE_WITH_SHA256"},
  "cohorts": [
    {"orientations": ["train-layout#A", "train-layout#B"], "simulator_seed": 11, "focal_side": 0,
     "action_seeds": {"train-layout#A": 101, "train-layout#B": 102}},
    {"orientations": ["train-layout#A", "train-layout#B"], "simulator_seed": 11, "focal_side": 0,
     "action_seeds": {"train-layout#A": 201, "train-layout#B": 202}}
  ],
  "monitoring": {"orientations": ["monitor-layout#A", "monitor-layout#B"], "simulator_seed": 33, "focal_side": 0},
  "held_out": {"orientations": ["final-layout#A", "final-layout#B"], "simulator_seed": 44, "focal_side": 0},
  "safety": {"max_approx_kl": 0.05},
  "limits": {"max_wall_seconds": 1800, "episode_timeout_seconds": 120,
             "max_bytes": 1073741824, "min_free_bytes": 10737418240},
  "candidate_rule": "final_checkpoint"
}
```

Replace the example layout IDs with whole-layout mate IDs from the pinned manifest. Train, monitor and final layouts must be disjoint and qualified against the exact simulator. Every cohort contains both orientations with one physical seed/focal side, and every sampled action seed is unique. A lower learning rate and a KL limit are safeguards to qualify prospectively, not evidence that training improves play.

The example needs a fresh four-episode optimizer. Its exact physical cap is14: two cached Teacher references, four sampled training episodes, six initial/post-update monitoring episodes and two final evaluations. Different physical seeds require new references and increase the cap automatically. `check` reports the exact count.

## Check, freeze and execute

```powershell
python tools/opening_native_campaign.py check --spec ABSOLUTE/campaign-spec.json
python tools/opening_native_campaign.py prepare --spec ABSOLUTE/campaign-spec.json --out runs/NEW-prepared
python tools/opening_native_campaign.py create-plan --prepared runs/NEW-prepared --plan-dir runs/NEW-run
python tools/opening_native_campaign.py execute --prepared runs/NEW-prepared --plan-dir runs/NEW-run --summary runs/NEW-summary.json
```

`check` and `prepare` launch no child, simulator or optimizer. Prerequisite preflight uses discarded system-temp plan metadata; `prepare` writes immutable specs to a new directory. `create-plan` starts the original wall-clock budget. Execute promptly afterward. All launches remain bounded by that ledger, including optimizer tool timeouts. The final candidate, per-call registrations, journal and checkpoints stay in the run directory; summaries must use new paths.

## Resume and stop

Repeat `execute` with the same prepared/run paths and a new summary filename. Completed work is hash-checked and skipped; a published update is reconciled once. Success does not reset the deadline or allow more updates. Native failure, failed conversion/update, missing/nonfinite KL, or a declared KL-limit breach creates a durable stop. Ready unused experience is accounted as failed, without replacement episodes. A failed call remains spent.

If the result says `recovery_required`, inspect the interrupted work before using `--resolve-orphans`. A live recorded native or optimizer PID prevents recovery. When a launch intent lost its PID, independently verify that the child has stopped, then pass its exact invocation/optimizer operation ID with `--acknowledge-unknown-pid ID`. Acknowledgment does not override a live recorded PID, refund an episode or bypass a durable stop. Retained optimizer output is adopted only after termination and input/receipt/lineage checks; it is never recomputed as a retry.

Source/fake-child tests establish accounting and recovery semantics. A small separately registered real run must qualify the mechanism before using new inputs or a longer campaign. More updates alone do not establish economic or tactical benefit.
