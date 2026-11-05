# ACH-871: next bounded learning experiment for plan cycling

Status READY. Owner Claude. Read-only design/review task, source edits NOT requested in this task. Own ACH-871-report.md and optional small analysis under runs/ach-871.

Root integrated ACH-865/867, CLI/trainer mask setup works. Native probe runs/ach-865-native/paired-results.json rejects blanket no_screen: geom6479 favorable seeds7/19 now win1051/943 ticks, but dev31 now fails with5 losses anddev43 loses4. Turn520 masked also losesdev43 andadds casualties. Screen has useful protective behavior; removing it globally is not the solution. DefaultAll preserved exactnativeactions/state/fingerprint4controls, nonRaid4parity. NoLine orMask promotion.

Three separatelyfrozen efficiency campaigns continue. LatestAssignedturn-aware actor1530 wins10/10 but doubleslosses9->18; source8 formation232 currentnominal wins10/10 but adds devcasualtiesvs6479 (2eachvs1each). Mainunitsfire, shotsnotrootcause. Refs ACH-858/861/863/869/870 andsource gradient_training.rs/platoon_policy.rs/platoon_plan.rs/reward.rs.

Recommend ONE bounded next experiment targeting60tickScreen/Pincercycles while preserving beneficialScreen staging/retreat. Compare practical teacher/DAgger phase or PPO credit/features against finite progress-aware plan commitment; don't invent anotherflag withoutmeasurableacceptance. Consider existingactor8hidden capacity, rolefeatures, gamma=lambda1, terminalreward normalization, actualmaskandforced credit, devselectionoverfitting/guardproposalACH866. Identify concretebug ifsourceprovesone; no genericbigger-modelclaim. Counterfactual/offline logits aren't simulatedgains.

Deliver concise causal evidence, exactlywhatwouldchange, originalgoals/deadlines/oppositionand per-caseloss/timinggates, matchingAll-input baseline, and invalidationconditions. Keep oldcampaignsources/checkpointsimmutable andtransferuntouched. Root/usercanreviewproposalwiththeongoingtraining; no implementation or newlongtraining inthisjob.
