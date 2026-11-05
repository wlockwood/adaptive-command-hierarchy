# Cash-backed strategic authorization

The active project goal and delegated opening/Strategy work authorize this opt-in continuation. ACH-1236 makes income arrive earlier, but its treatments later retain 1350 metal while original lifetime permission leaves only 31/58 metal. The next milestone lets the existing strategic parent extend that same authorization from observed resources without resetting spend or granting a second budget.

## Approaches and root decision

A much larger fixed limit would hide the growth contract. Per-income delta credits need a complete acquisition/refund/overflow attribution protocol not yet shared with full BAR. Root chooses a stock-backed cumulative spending ceiling: source-capped payments already made plus current own stored resources, clipped to current own storage. Repeated identical observations cannot credit twice, adding an unpaid reservation does not count as income, and paying an existing job transfers between paid and stocks without changing backing. Reclaimed or returned cash can fund another purchase once; it is not labeled fresh producer income. Original permission remains a floor, and an explicit configured hard maximum bounds all growth.

## Configuration and invariant

Add optional `StrategicOpeningConfig.cash_backed_authorization` with `max_limit`, observation `interval_ticks` default 150, minimum component increments default 25M/250E, and bounded `max_records` default 128. None preserves legacy serialization and behavior. The maximum must cover the original opening investment_limit, componentwise. The initial grant still must cover the prepared prefix. This does not create predicted income or pay costs up front.

The ledger retains original ID, expiry, every reservation and its spend/cancellation history. Its new read-only funding snapshot contains current limit, used, source-capped known paid amount and amendment revision. Paid amounts are capped per reservation to its source-priced hold to prevent numerical overshoot from becoming authority. Funding requires an exclusive single-root-authorization ledger; shared-pool multiple grants withhold growth rather than double-use stock backing.

A proposal raises only components where `min(configured_max, known_paid + min(current_stocks,current_capacity))` exceeds current limit by the declared minimum. It never decreases/replaces a grant or crosses currencies. No increase follows from time alone, predicted wind, unused holds or an unspent cancellation release. Unknown/mismatched accounting, unresolved jobs, stale own economy capture, invalid values and expiry withhold growth while preserving existing conservative accounting.

An amendment records original authorization ID, sequential revision, expected previous/current limit, source-capped paid amount, raw stocks, capacity and observation tick. Core validates the configured ceiling and current controller state; ledger independently verifies original ID/expiry/previous revision/previous limit/paid backing. One paired preflight+infallible commit updates both ledger and strategic controller, without changing reservations. Exact same-frame duplicates are no-ops; changed, stale, wrong-ID and out-of-order requests refuse. Raw StrategicInput limit changes without an amendment still fail. New permission remains blocked until a fresh coherent strategic decision recomputes caps.

## Host boundary

Use current legal ActorSnapshot own stocks, not referee economy. The existing native capture already reconciles owned project spend into the ledger; add an optional same-tick capture of own team storage for funding only. Both ownership/tick and complete known accounting must match; initial unbound parent waits until its first ordinary decision. Native capacity capture changes no legacy cash forecast or ActorSnapshot schema. A generic report must not imply full BAR callback qualification; Claude 1237 independently reviews that future mapping.

Polling/cap growth is bounded and logs are bounded independently of control. The effective authorization limit participates in the opt-in strategic alarm so an accepted amendment immediately reaches arbitration; ordinary unchanged polls cannot regrant or postpone cadence. Military/Operations/bootstrap, pending-prefix protection, source pricing, cash-flow, priority, geometry and ownership rules remain unchanged. Funding is a parent permission, not a new command or resource acquisition.

## Validation and qualification

Write RED/GREEN Core tests for held-versus-paid, duplicates, paid/stock transfer, cancellation and recycle, capacity clipping/overflow, componentwise ceiling, expired/stale/forged quotes, multi-authorization refusal and paired atomicity. Test that unregistered limit changes still refuse. Actual Host tests cover own-side/same-tick capture, missing/unresolved receipts, no-op polls, immediate new arbitration, unchanged default and current effective forecast authorization.

Run full Core, focused Host/config/training and workspace checks, independent whole-slice review and fresh controlled build freeze. Prospectively register at most four NEW 9000-tick calls: normal/resource-stress early-economy controls versus cash-backed treatments, maximum two captures. Per-attempt output allowance may be larger because more units can be produced; keep owned wall/byte/free-space limits explicit. No retry, optimizer, promotion or historical budget reuse. Verify paid/stock/cap amendments, actual additional spending/releases, current storage and prefix/army/resource/idle/casualty/goal tradeoffs. More budget is useful only if it buys real suitable production; targets/goal populations remain unpaired.
