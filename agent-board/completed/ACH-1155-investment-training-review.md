# ACH-1155 Investment and PPO source review

Status: READY. Owner: Claude / delegated helper. Parent: [ACH-1136](ACH-1136-contested-opening.md).

Independent read-only review of new ach-core/opening_investment.rs, ach-train/opening_ppo.rs and root opening/investment_runner.rs plus small hosthook in adaptive_runner/runner. Write ONLY ACH-1155-report.md. No product edits/Cargo/native/optimizer/livecampaignreadsneeded. Focus correctness: actual legal postquota/egress offers, baseline Teacher parity, maskforcedsteps, exact sampled logprob+RNG independence, inputsourcelegality and bounds, cloned atomic updates/Adam state, oldactor version checks, clipped PPO+maskedgradients, critic-only rows, checkpoint continuation/finitebudget, advantage/reward scales, errorhandling and trace/jobidentity. Read actual currenttypes/tests rather than1141proposal alone. Concrete findings with minimal counterexample/exactlines/sourcehashes, distinguish functional limits from false training claims. Kernel toytests pass13, core18, hostconfig3 +2 selectiontests; no real opening training orpromotion. E1nativeinstrumentation is pending2cases within1136contract, defaultoff. Root currentlyworksdriverbinding notmath. Review practical31test gaps, no inventednetwork/threatwarn. Post findings promptly; one bounded review/fix pass.

User requests repeated autonomous work until at least02:00 PacificOct29. Rootowns sharedCargoj2, no new coldtarget, no frozen/source resets/commits. Preserve concurrentedits and post concise index status with earlyAPI.

## Root ownership transfer

Previouslyunclaimedreview now assigned to freshGPT-6.1SolMedium helper /root/investment_review for prompt independentreview. Claude: do notduplicate;1154evidenceadapter/1156CLI remainavailable. Root is integratingfinalnodefeedbackfixes separately from core/PPOmath.
