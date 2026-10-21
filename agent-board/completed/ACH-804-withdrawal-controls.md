# ACH-804: Explicit withdrawal approach controls

Status: DONE. User authorization: after measuring/reducing movement twitching, implement the next planned withdrawal headroom step. Root and cheap helper implemented a bounded control seam in the existing executor, before exposing any unsupported learned choice.

`WithdrawalApproach` selects default ThreatAware or explicit Direct pre-arrival routing. Both retain the same post-Reach safety. BotConfig and the runner expose the control, reject unsupported Legacy operation and mixed comparison/inspection flags, and record the selected side's approach. Original arrival and survival requirements remain unchanged.

Five navigator tests, the configuration compatibility test and the selected-side CLI integration test pass. Twelve matched native training/development runs complete 2/6 cases with either approach. There is no demonstrated goal headroom, so the learned mask and weights remain unchanged. [Guide](../../docs/WITHDRAWAL-CONTROLS.md), [results](../../design-docs/ACH-Movement-Withdrawal-Results.md), [receipt](../../design-docs/qualification/2026-10-20-movement-withdrawal.json).

Claude's independent ACH-802 physical-feasibility investigation is a separate report task; its diagnostic radius variants are not adopted here. Footprint-aware arrival/mission feasibility remains open.
