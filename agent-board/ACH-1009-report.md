# ACH-1009 report: opt-in station recovery native matrix

**Verdict: DONE, all gates PASSED.** All 30 new compact native calls exited 0, the owned outer exited 0, and finalize.py closed all 30 child receipts and the post-exit source/archive/input/executable bindings.

## Binding reconciliation (every change documented; no check weakened)

- The actual reviewed 1008 delta versus the 995 archive is **four** files, not the provisional two: `crates/ach-core/src/{combat_positioning,formation_slots,runtime}.rs` and `crates/ach-minibar/tests/platoon_boundaries.rs`. No file was added beyond the CSS build input.
- Declared counts were verified from the real files and are unchanged: archive 155 ACH + 74 native (229 total), compiled build inputs 147 ACH + 61 native, native identity `c66ab00f98ca2d39` preserved, 74 native members byte-identical to 995.
- Only root-supplied binding inputs in `runs/ach-1009/native-matrix/input-manifest.json` changed: `allowed_source_delta` (2 to 4 files) and `source_contract_status` (PROVISIONAL to a RECONCILED note). Old manifest SHA256 `83a0188eb24378012d979b249b7c262384f4114dbbe05edf2220ed8bf60a2c97`, bound manifest SHA256 `2cce7030c5352bd01f3c3578019a2fcef876820f0366989ced20002d0f448acd`. No script was edited; `validate_preparation.py` still encodes the old 2-file value, so it is superseded as a preparation-time check only (its hash is bound unchanged).
- `bind_ready.py --qualification-receipt runs/ach-1008/main-apply-receipt.json --confirm-qualified-release` passed all its asserts. Launch authorization `root-launch-authorization.json` cites the user's "Work all of those" instruction. Launched through `tools/supervise-training.py` (owned process `orchestrator-process`).

## Result

Readiness SHA256 `7376aabcff6539d84bb5153d5432fabfef3b48fef6eb35eaf127bf8b6fa14eae`; results.json `10deeaa5e9077f89f88594c7f3536b2f63f93bef72ec637d374bcb54cc8101f6`; final-receipt.json `d9d8d1b3e9653fa044a175bf4ade8a4b16cd5a92b7537d78aa60eea7b627a8eb`. Model/schema/f32 transport, normalized configuration/resources, ACH identity `5e0963755bd47693`, native `c66ab00f98ca2d39`, goals, actor completion, zero rejects/disagreements, clock windows and loss caps all passed in every cell.

| Arm | Cells | Exact parity (summary + both clocks + final state hash) | Six-Raid sum | Aggregate gate |
|---|---:|---|---:|---|
| Disabled initializer (formation232) | 10 | 10/10 exact old-995 | 7077 (=7077) | PASS |
| Disabled safe 9ac6... | 10 | 10/10 exact old-995 | 6819 (=6819) | PASS |
| Supported safe (opt-in) | 10 | 10/10 exact actual-1005 safe | 6777 (<=6819, =1005) | PASS |

Losses (all within min(same-policy 995, initializer, C1) caps): initializer 0,0,2,2,0,0,1,1,1,1 (8 total); safe 0,0,1,1,0,0,1,1,1,1 (6 total) in both Disabled and Supported. Individual first-success delays: Disabled arms 0 on every cell; Supported safe -42 ticks on crossfire-moderate-7 (1276 to 1234), 0 on the other nine.

## Meaning and limits

Default (Disabled, field omitted) reproduces qualified 995 exactly on 20/20 cells, so the 1008 source change is native-neutral by default. Supported safe reproduces the 1005 safe result exactly. **The Supported initializer was not run and remains unqualified;** the 1005 initializer timing failure (7077 to 7193) is preserved and not rewritten. Familiar original-ten optimization/regression cases only; no generalization or default-promotion claim. The 30 episodes took about 1 s wall; artifacts are in `runs/ach-1009/native-matrix` (metrics 852 KB). No full replay or training inside this ticket.
