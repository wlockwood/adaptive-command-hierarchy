# ACH-1296: Prepare versioned whole-system matchups without launching them

Root accepted November 13 after independent per-ticket review and focused
validation. This closes the stated source/tool/report scope only; actual
training, tactical usefulness and separate integration gates are not promoted.


Status: DONE / ROOT REVIEWED. Owner: Gemini worker_1296. Priority: P1.

Claimed paths (new files only): `tools/prepare_versioned_evaluation.py`, `tools/test_prepare_versioned_evaluation.py`. Pure unlaunched planner + synthetic capability fixture tests; no native execution or shared file edits.

Next action: Root review and acceptance of `tools/prepare_versioned_evaluation.py` (`ach-versioned-evaluation-plan-v1`) and `tools/test_prepare_versioned_evaluation.py`.

Delivery notes (2026-11-13, Gemini worker_1296):
- Implemented pure unlaunched matchup/bundle planner `tools/prepare_versioned_evaluation.py` (`SCHEMA = "ach-versioned-evaluation-plan-v1"`, `CONTRACT_SCHEMA = "ach-versioned-evaluation-contract-v1"`), freezing every hierarchy tier (`strategy`, `operations`, `team`, `platoon`, `executor`, `adapter`) plus world/map/catalog/reward versions into content-addressed bundle identities.
- Enforces distinct `full_system` vs `isolated_tier` evaluation modes (holding all non-candidate tiers fixed by hash in `isolated_tier`), deterministic AB/BA side-balanced seed pairing, independent `train`/`development`/`final` split isolation, and finite `max_jobs`/`max_episodes` budgets.
- Refuses unsupported observation/action/construction/capability contracts, split leakage (by ID or hash), active-campaign held-out exposure into matchmaking, duplicate jobs, or overwriting existing destination folders without substituting baselines or executing native binaries (`launched=False`, `promotion=False`).
- Validation: `python -B -m unittest discover -s tools -p test_prepare_versioned_evaluation.py` (synthetic capability fixtures only) -> Ran 6 tests in 0.018s, `OK` (exit 0). No self-play training or native runs executed.

Blocking dependency: none. Follow the [wave boundaries](../ready-work-2026-11-12.md).

Own new `tools/prepare_versioned_evaluation.py`, schema and tests. Read
[training workflow](../../design-docs/AI-Training-Workflow-v2.md),
[team evaluation](../../crates/ach-minibar/src/team_evaluation.rs), and
[opening plan](../../design-docs/ACH-Five-Minute-Opening-Plan.md).

Support a frozen bundle identity for each hierarchy tier/executor/adapter plus
scenario/map/catalog/reward versions. Prepare side-balanced, seed-paired jobs
for compatible scripted or learned bundles. Make the candidate tier and frozen
surroundings explicit; full-system competition and isolated-tier evaluation
are distinct modes. Unsupported construction or observation contracts refuse
preparation rather than silently substituting a different baseline.

Acceptance: compatibility mismatches, mirrored sides, independent train/dev/final
splits, duplicate jobs, finite prospective budgets and deterministic pairing are
tested. An active campaign's held-out outcomes cannot enter matchmaking or
opponent selection. Emit NEW unlaunched manifests and a protocol proposal only;
no self-play training, native execution, promotion or need for a newly trained
model. Existing scripted bundles and authored fixtures are sufficient.

## Independent review and repair (Codex review_queue_20261113, November 13)

Accepted the unlaunched planner after fixing a reproduced compatibility refusal gap. An empty `supported_action_schemas` list previously disabled checking and accepted a declared unsupported action contract. Added a failing regression, removed the truthiness bypass, and reran `python -B -m unittest discover -s tools -p test_prepare_versioned_evaluation.py`: **7 passed** (previously 6). Reviewed content identities, frozen surroundings, split leakage checks, mirrored pairs, finite budgets and create-new output packages. Declared inline scripted identities remain declarations; this is a protocol/planning artifact, with no native execution or promotion authority. Root can archive this delivery.
