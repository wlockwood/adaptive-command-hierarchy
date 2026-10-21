# ACH-901: explain retained tempo-learning failures

Status: READY. Preferred owner: Claude. Read-only review; do not edit source, running campaign inputs, policies or MiniBAR.

Current evidence: [three completed endpoints](ACH-923-training-endpoints.md), [per-cell selection diagnosis](ACH-917-training-progress.md), and [all129 v3 archived actors](ACH-924-full-endpoint-screen.md). Full archive screening finds no faster-safe policy, so sparse raw selection alone does not explain the failure. ACH-926 prepares the single matched v3 GAE arm; do not duplicate it. ACH-925 is also available if you prefer a bounded coding task. Both local turn-check prototypes were rejected and never changed the training executor.

First return ACH-886 progress/source ownership if still held. Review ACH-888/890, ACH-891/893/896, current ACH-898 diagnostics and eventual ACH-902 qualification. Explain which observed failures are learned plan timing, executor geometry, reward attribution, action masking, or development selection. Separate measurements from hypotheses. The user wants faster wins at unchanged casualty cost and coordinated shooting, not merely a different plan mask.

Propose the smallest next causal experiment justified by those observations. Check whether per-episode reference advantages and batch normalization actually retain the useful timing differences; do not presume the critic or backpropagation is broken. Preserve original objectives, casualty gates, legal actor inputs, default controls and exact frozen-run identities. No new native runs, assessment inspection or broad training sweep are required for this review.

Write `ACH-901-report.md` with concrete source/data pointers, a falsifiable prediction, bounded implementation scope and matched validation. Claim the row in index before starting.
