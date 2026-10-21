# ACH-989: ES warm-start source review

Independent reviewer: `/root/backprop_math`; recorded by root from the review handoff. Reviewed actual isolated source, three-file patch and recorded tests/provenance. No blocker found. Root separately read the complete functional diff and focused tests.

Optional `initial_policy` preserves omitted/None serialization; config-relative loading validates DensePolicy schema, exact ordered platoon inputs/actions and hidden size before creating outputs. Supplied weights initialize both ES theta and generation-zero incumbent. Canonical path and raw bytes enter fingerprint and manifest; unchanged resume verifies those identities and continues stored ES state. The gradient parent-config bridge explicitly uses None, preserving its existing separate initial-model path. ES/reward/masks/execution algorithms are unchanged.

The reviewed tests cover initial theta/incumbent bytes, input validation/refusal, exact resumed state and content-bound provenance; four mutations were caught. Recorded pre-change default parity compares all ES/RNG/policy/outcome fields, excluding actual changed build identity, dependent fingerprint and timing. Focused91-test trainer suite, strict Clippy and formatting pass. Isolated workspace failures were three missing BAR curriculum fixture paths, not a merged-workspace qualification; root must run the latter in the complete checkout.

Patch SHA256: `0df00f85d9d5ccb61b3e6ec58474f949fb2b0b0fe6c9b2a9a5266d16b68b800a`. Source hashes and exact logs are under `runs/ach-985`; [implementation report](ACH-985-implementation-report.md). Root's real release default-control comparison and warm-start native validation remain separate before any learning claim or promotion.
