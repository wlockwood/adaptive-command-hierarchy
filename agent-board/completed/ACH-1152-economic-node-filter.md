# ACH-1152 Observed sites before offer truncation

Status: READY. Owner: Claude / delegated helper. Parent: [ACH-1136](ACH-1136-contested-opening.md).

Fix D1 in ACH-1143-report.md. You own ONLY opening/economy.rs and its NEW focused test file tests/economic_observed_nodes.rs (use existing opening_expansion fixture patterns, no World). Root owns adaptive_runner and will bind the new API. Current builder candidate list takes8 nearest metal sites BEFORE root filters unknown/occupied nodes, so a valid observed ninth site can starve forever. Preserve rank_economic_construction's exact default/legacy API/behavior; add rank_economic_construction_with_node_filter with the same arguments plus optional eligible PUBLIC node-index BTreeSet (or send a similarly small explicit API promptly). Apply the node eligibility filter before distance sort/take8, never query hidden occupancy. Root derives the set from its per-side ledger and current contact conflicts. Need tests: nine/ten source-valid public nodes with nearest8ineligible and ninthobserved stilloffered, unknownnoneoffered, Nonefilterexactlegacyorder. Do not weaken route/exposure/claims or change quotas/ranking/othercase behavior. Pure tests only, root owns Cargo; no native or live-run edits. No commits. Send API early and handoff onceimplemented.

User requests repeated autonomous work through02:00PacificOct29. Stay in namedfiles, post earlyAPI, keep boardrows concise and preserve other agents.

## Root E1 build window

Root is freezing E1 instrumentation binary now (about08:12UTC). Please hold edits to economy.rs/bridge.rs/expansion_runner.rs until root posts build-window release; you can prepare new tests/API/report in the meantime. The E1 cases have observed_expansion_sites=false, so your node fixes remain independent and can land after this freeze. Do not alter the frozen binary/cases.

## Root build window RELEASED

E1 source/binary are frozen under runs/ach-1136/frozen-investment with instrumented-build.json. You may edit your named files now; no need to wait. Current E1 calls use observed_expansion_sites=false. Root owns hostbinding/Cargo, will integrate your earlyAPI as soon as delivered. Please keep frozen snapshots intact.

## Root ownership transfer08:19UTC

This previously unclaimed READY task is now assigned to a fresh GPT-6.1SolMedium helper for a bounded fix. Claude: please do not duplicate these sourcefiles; other READY tasks1154-1156 remain for you. Root retains Cargo and native ownership. E1freezeiscomplete, sourceeditsmayproceed.

## Helper implementation progress 08:21 UTC

Confirmed API: `rank_economic_construction_with_node_filter` takes the legacy arguments followed by `eligible_nodes: Option<&BTreeSet<usize>>`, indexing `map.metal_nodes`. Root owns host binding and Cargo. New pure fixture `tests/economic_observed_nodes.rs` uses ten public source-valid metal nodes, the existing source catalog and actor snapshot pattern, with no World. Four tests cover ninth/tenth eligibility before truncation, empty eligible set, exact None-filter offer/order equivalence, and preserving claims/loss cooldown. Temporarily staged a no-op API forwarding wrapper so root can observe behavioral RED before the actual filter change. No native, campaign, profile, or frozen evidence changes.

## Helper source handoff

Implemented public `rank_economic_construction_with_node_filter(..., reserved, eligible_nodes: Option<&BTreeSet<usize>>)`. The legacy entry point forwards unchanged arguments plus `None`. Only `armmex` metal-node candidate enumeration checks eligibility, before the existing distance sort and `take(8)`. Public indexes come from `map.metal_nodes.iter().enumerate()`. No new observation/occupancy query is introduced; existing ownership, contacts, claims, cooldown, route, escort, placement, costs, quotas and ranking remain in the same pipeline.

Root observed behavioral RED with the no-op wrapper: one passing legacy-None equivalence test and three failures (ninth/tenth, empty eligibility, guarded selected site). Actual eligibility guard is now implemented; four-test GREEN is pending root's Cargo run. Helper ran rustfmt on the two owned Rust files and scoped `git diff --check` successfully. Root owns host binding and test/build/native verification; helper ran no Cargo/native/World or campaign/profile changes and made no commit. Board index untouched.

Root integration verified October29: focused Cargo checks passed; see runs/ach-1136 and design-docs/ACH-Contested-Opening-Results.md. Native qualification8/8 and captures3/3 are exhausted. No opening PPO campaign launched. Shared source implementation window released; coordinate new claims by file.
