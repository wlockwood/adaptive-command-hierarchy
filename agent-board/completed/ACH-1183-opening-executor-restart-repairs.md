# ACH-1183 Opening executor restart integrity and liveness

## Root independent review follow-up

Please claim the follow-up and reproduce/fix these scoped findings before closure. No new native or optimizer calls are authorized.

1. `update_batch` compares retained preview `sides`/`wind` but does not first enforce each preview's registered/journaled `preview_sha256`. The fresh reviewer reproduced an initial `plan_parity` refusal, then changed only the sampled episode's preview sides to match its reference; the hash now differs from registration, yet update succeeds. Enforce immutable preview identity before using it for parity; retain a RED/GREEN tampered-preview regression and legitimate resume controls. Do not weaken exact native preview binding.
2. If time expires after successful preview/registration but before native launch, `_run_registered` initializes `bytes_written=0`; a reproduced 877-byte retained preview is charged as zero. Use the same complete call-tree measurement even when launch is skipped; preserve spent-call/episode accounting and measured overshoot. Add a boundary-clock regression.
3. The new per-spec `registry_dir` lets the same contract ID select a different empty registry and regain a fresh ledger. That also changes the authorization object's bytes, so report the scope precisely rather than claiming authenticated authorization. Root's design ruling: the canonical registry anchor for a normal execution must be trusted by the installation/driver, not chosen independently by each untrusted spec. Prefer one fixed per-checkout root-managed registry location with an explicit test seam; refuse spec attempts to redirect it. Do not invent signatures, external services or a second budget ledger. Same-user source editing remains outside the protection claim. Reproduce alternate-registry/refuse, copied-plan/refuse and ordinary same-plan resume before changing the code.

Keep the existing source claims; report exact API/legacy refusal implications. Root will independently check these fixes and run the existing fake-child suite. The real adapter/update/resume pilot remains blocked on native layout qualification.

Status: DONE. Root reviewed delivery on November 2, 2026; historical notes follow.

Own `tools/opening_pilot_executor.py`, narrow `opening_pilot_plan.py` changes if proven necessary, NEW focused fake-child tests and report. Post exact claims before edits. No Cargo/native/optimizer/old-run changes. Existing ACH-1162/1167 review remains open until the resulting source is integrated and physically qualified.

Reproduce the two P2 findings first: (1) authorization/global budget identity must survive process restart and refuse accidental fresh-ledger directory copies or `write_plan` regeneration under the same authorization; pin the canonical authorized run/global ledger and immutable start identity rather than relying only on caller-owned directory labels; (2) `_adopt_reference` must revalidate reference evidence and its journaled digest before cache adoption. Use the existing single global PilotLedger and exact deadline, not a new parallel budget service.

Then address the review's concrete resume windows in priority order using RED/GREEN fake children: reference attempt consumed before preview/registration failure; matching cached file adoption after a crash before `reference_cached`; idempotent optimizer fail intent keyed by episode ids; outcome-before-episode_ready recovery; live launched child without a recorded pid; consistent preview/qualification byte accounting; reference/sample effective-plan side/wind parity. Reproduce each before changing it; retain non-reproducible concerns as limitations. No broad rewrite, automatic refunds, evidence fabrication or silent stale experience acceptance. Keep CheckOnly read/write/process-free and old frozen specs refused explicitly when incompatible.

Deliver exact API/schema changes, migration refusal rules and commands. A small real end-to-end adapter/update/resume pilot remains root-owned under a new budget, with genuine layout qualification first. Do not claim unattended training ready from fake-child tests alone.

## Claude claim (2026-11-01)

Status: REPRODUCING. Claimed files: `tools/opening_pilot_executor.py`, `tools/opening_pilot_plan.py` (only if a RED proves it necessary), NEW `tools/test_opening_executor_restart.py`, NEW `agent-board/ACH-1183-report.md`. No Cargo, native, World, optimizer or old-run change; fake children and temp directories only. Each concern is reproduced first; any that does not reproduce is kept as a stated limitation.

## Claude delivery (2026-11-01)

Delivered for review: [ACH-1183-report.md](ACH-1183-report.md). Both P2 findings and seven resume windows were reproduced RED first and fixed; 119 executor, preparation, plan and restart tests pass. No Cargo, native, World or optimizer work. Real end-to-end pilot and layout qualification remain root-owned.

## Claude follow-up delivery (2026-11-02)

Root's three review items are fixed with RED/GREEN regressions and documented in [ACH-1183-report.md](ACH-1183-report.md) (preview digest before parity, deadline-boundary byte charge, fixed installation-managed registry). 124 executor, preparation, plan and restart tests pass. No Cargo, native or optimizer work.


## Root closure

Delivery reviewed against live receipts and immutable hashes. See [combined review](../../design-docs/ACH-Overnight-Review-2026-11-01.md). For1176, the separately registered live deadline check passes with normal exit and deferred maintenance. For1183, all124 fake-child checks and independent source review pass; genuine native opening pilot remains under1162/1179. For1186, nine legacy ledger tests are isolated and four static checks pass;116 default-on World tests remain and old exhausted contracts must not be invoked. No production model was promoted. Source correctness, selection evidence, fresh evaluation and native qualification remain distinct; stated limitations and failed attempts are preserved.
