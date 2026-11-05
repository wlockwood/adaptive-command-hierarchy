# Runnable procedural training and overnight launch

Goal: finish the minimal scale/value-aware training path and run fresh sampled encounters until **2026-10-24 07:00 America/Los_Angeles (14:00 UTC)**, as explicitly requested. Preserve old experiments and E3.

Architecture: versioned v3 observation-legal platoon inputs and native resource-loss outcome/reward feed the existing PPO trainer. Immutable sampled batches transfer the raw actor, critic, Adam states and sampler RNG through a new explicit fork operation; changed input fingerprints are never slipped into ordinary resume. A Python controller freezes its scripts, executable, catalog, pool and initial model, generates new seeded batches, owns its child process and enforces the absolute stop time.

Tech stack: existing Rust core/native adapter/gradient trainer and Python standard-library Windows supervisor. Reuse `runs/ach-809/target`. No new cache, automatic production promotion or replay per episode.

Ruling: remain in the authorized shared checkout so the existing uncommitted integrated runtime, maps and training primitives are preserved; independent file ownership prevents concurrent writers. No Git operations are required by this request.

## Work and acceptance

- [x] ACH-1060: v3 appends useful scale/value inputs, supports v1/v2 exact logit-preserving migration, raises generic input bound without weakening model shape validation. Test singleton through hundreds, unknown costs and old semantic compatibility.
- [x] ACH-1061: source-cost initial/lost/surviving accounting and minimum initial unit value, identity-based losses, opt-in resource-preservation score and bounded successful-completion efficiency. Old reward profiles remain exact. No invented sensor utility or nominal-shot damage credit.
- [x] Gradient fork: explicit new data identity, source checkpoint integrity, compatible PPO hyperparameters, exact actor/critic/Adam/RNG transfer, reset batch-local evaluation selection/counters with parent lineage recorded. Test valid transfer, tampered source, incompatible config and fork resume determinism.
- [x] Fresh-batch controller and config: domain-separated batch seeds, range 1..hundreds, all factions, usual resource parity and explicit imbalance, varied initial squads and recon jobs. Same cases within an update, new cases in later batches. Preserve unsuccessful sampled encounters; no universal win requirement. Full optimizer state transfers, exploratory learner remains separate from batch-best candidates.
- [x] Absolute 7 AM deadline: no work scheduled after cutoff, terminate only owned children if still active at deadline, preserve last committed checkpoint and actual exit receipt. Resume cannot extend deadline or start duplicate children; changed executable/scripts/config/catalog/model bytes fail closed. Disk floor and compact artifact ceiling enforced. Exceptions and child failures are explicit stop reasons.
- [x] Useful telemetry: current batch/stage, completed episodes/ticks/updates, actor-eligible decisions, measured throughput, last accepted batch-best, source hashes and real child exit. Avoid a status loop that keeps polling completed work.
- [x] Green focused and workspace checks, native train/fork/resume smoke, independent review, release freeze, then actual overnight launch. Verify progressing native counters and at least one weight/optimizer update before final handoff.

Ledger/receipts: `runs/ach-1063/`; current board ownership announced before shared edits. Keep existing fixed controls as regressions and fresh batch data as exposed optimization material. No construction/terrain-action learning is claimed; this vertical slice trains the existing four platoon plan choices on sampled ground encounters.

## Verified launch progress

The native short campaign completed 34 fresh batches / 544 episodes / 2,028,953 ticks in its 75-second window and stopped at its absolute cutoff. The first update changed 572 parameters; consecutive batches advanced actor Adam 120→227 and critic Adam 120→228. Resuming after cutoff created no child. Actual Windows tests also exercised hard child cutoff and controller-death cleanup. Receipts: `runs/ach-1063/native-smoke-receipt.json`, `owned-smoke.json`.

Workspace checks: 827 passing Rust tests plus one subsequently added passing parallel-evaluation equivalence test; one existing ignored test. Nine focused gradient/resource tests pass, strict Clippy/fmt/release pass. Thirty-three focused Python tests pass. Independent controller review found no remaining critical blocker.

The broad frozen campaign launched at 2026-10-23 23:10 Pacific under a hidden supervisor: `runs/procedural-overnight-2026-10-23`. Its first sample spans 1..226 and eight faction pairings; all frozen hashes verify. Initial native evaluation committed 24 episodes / 126,802 ticks; first PPO rollouts are active. The first broad update then committed 48 episodes / 264,218 ticks with 2,271 actor-eligible decisions, both Adam steps 524 and 572 changed actor parameters. Its child exited 0 and a new independently sampled batch began. The short campaign already verifies live batch forks; the broad second-batch fork is still evaluating its fresh baseline. Basic live phase/count reporting is implemented; actor eligibility and throughput remain in per-update `training.jsonl`, rather than the controller status aggregate.

Launch receipt: `runs/ach-1063/overnight-launch-receipt.json`. Live ledger: `runs/procedural-overnight-2026-10-23/state.json`; status and supervisor logs are in the same root. The initial frozen generator manifest retains its historical count-weighted-reward disclaimer; for this campaign the explicit `training.json` and checkpoint select `resource_value_v1`, as verified by the receipt. Frozen bytes remain unchanged.
