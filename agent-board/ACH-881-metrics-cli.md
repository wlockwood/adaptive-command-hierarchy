# ACH-881: compact exact native CLI evidence

Owner: Codex helper. Status: ACTIVE.

Add `ach-runner --evidence full|metrics`, full default, using existing PreparedEpisode.run_metrics / run_episode_metrics. Physics and per-tick execution unchanged. Root needs disk-efficient exact native qualification sweeps. Own ONLY crates/ach-runner/src/main.rs and new CLI metrics integration test file; Claude owns runtime/positioner/artifacts. No changes there, no dependencies, no fake replay/EpisodeResult.

Metrics mode writes NEW out directory metrics.json containing schema_version, evidence=metrics, typed native summary/objective_success_ticks/final_state_hash, resolved configuration and build identity, profiling if existing API exposes. Validate same scenario/model/seed/side overrides as full mode. Reject --inspect and comparison combinations explicitly. Never overwrite outputs or leave partial output on simple argument/load failures. Full default output and console behavior unchanged. Include resolved config/model hashes via existing PreparedEpisode APIs; if identity API inaccessible, document exact limits for root instead of inventing one.

TDD: full vs metrics CLI summary/final hash parity, correct clock vs typed direct metrics API, learned-model override, invalid evidence and conflicting modes and existing output. Use focused tests/debug0; rustfmt owned files only; no release build until root requests. Report ACH-881-report.md. Do not mutate board index (root owns), git, background training or other source. Root integrates source and final validation.
