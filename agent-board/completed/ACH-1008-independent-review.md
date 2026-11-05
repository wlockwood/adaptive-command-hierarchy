# ACH-1008 independent review

**No blocking source findings in the final isolated option implementation.** Reviewed actual source against995 and1005. Final files and log hashes match `runs/ach-1008/source-receipt.json`; patch SHA256 `6422d6a6d97d518b40ec8e5ea8ae9325f13477e27d7acfa04e03cb79d90afba2`.

- Formation raw `cb780a31f2408f8ff309835e5c92215080a53bf1ff2995aa3c4cccf2c7c6804b`.
- Combat raw `65db57ad99664c2d0a38178cf497f8cf2582ef3aa576a24f1a0bf76a6a239796`.
- Runtime raw `6b0cfaf06f48520b51ec87724fb5bda9e96b24942625e293fc56b252a1448b0c`.
- Boundary test raw `6d1d40a6ff3c749f72cb08ef9ae1d0eb3ff548b507b9f693b21bf15e7e98deda`.

StationRecovery defaults to Disabled and is omitted by serialization. The exact default JSON matches the captured995 bytes; omitted deserialization and explicit Supported serialization are tested. Runtime forwards mode before actual positioning. Default false leaves existing station state intact; changing modes clears cached stations, while repeated configuration preserves them.

Disabled blocks extra probes and retains995's original radius-based travel boundary validation. Supported enables the unchanged1005 current-contact/distinct useful peer/mission authority gate and its boundary-margin correction. The allocator's old successful placements and unchanged hard geometry predicates remain intact. Public enum exposure uses existing runtime reexport; no lib.rs implementation delta remains.

Tests include actual process345/960 under both modes, mission expiry/mismatch, runtime step forwarding into the configured positioner, mode-change invalidation and exact default serialization. Final logs show394 core tests and3 boundary tests passing, plus strict Clippy and formatting. This reviewer ran no builds or native captures.

The boundary radius mutation **passed**; the initial NotFound fixture error is not valid RED evidence. Both are preserved rather than credited as mutation coverage. Source inspection confirms the conditional boundary behavior; native995 Disabled parity and1005 Supported parity still require a newly qualified option build.

No integration, new-source native qualification or readiness claim is made. Main remains restored995 according to the bound receipt. Work stops at this review and preserved isolated patch.
