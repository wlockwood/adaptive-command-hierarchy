# Spatial reinforcement Join

The original fixed centroid Join disk is a poor match for distributed platoons.
Add an opt-in allocation mode; preserve the old mode and its failed evidence.

1. Reproduce the problem through real `TeamRuntime::step` with a wide supplied
   formation. No simulated movement or acknowledgments count as native evidence.
2. Route both admission qualification and later ledger observations through the
   same bounded nearest-eligible-member anchor. Keep legacy centroid arithmetic
   and exact Defend-asset fallback untouched in V1. V2 has no structure fallback.
3. Reject self/pending anchors, bad current poses and more than 512 eligible
   members; stable unit IDs resolve equal-distance ties. Keep every original
   motion guard and the 15-tick acknowledged stopped confirmation.
4. Verify no-ACK/no-member refusals and V1 control behavior, then affected Core
   tests. Freeze a matching runner and capture a new bounded V1/V2 comparison.
5. Audit V2's declared member-distance envelope separately. No retroactive
   reinterpretation, automatic promotion or old budget reuse.
