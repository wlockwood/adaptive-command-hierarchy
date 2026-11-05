# ACH-1060: versioned scale and known-resource features

Owner: Claude, READY for independent contract/implementation proposal after current commitments. Read [ACH-1057](ACH-1057-procedural-training.md) and [the source audit](ACH-1058-scale-limits-audit.md).

User clarified that force sizes must vary randomly from one to hundreds, within faction and usually near resource parity. Procedural input generation and opt-in initial squad sizes are implemented. The current learned v2 own/contact count slots saturate at 16 and the squad slot at eight. Do not silently rescale those inputs: unchanged dimensions with different numeric semantics would corrupt old model/checkpoint interpretation.

Propose a separately versioned feature schema that distinguishes singleton, small squad, multi-squad platoon and hundreds, and represents legal own value, known enemy value/share, knowledge completeness and composition/role balance. Counts should remain useful beyond 512 without pretending the current generator ceiling is the game's limit. Any practical feature scaling must be documented and tested at 1/8/16/64/128/300/512. Unknown contacts and partial identities need explicit masks/bounds, not hidden roster or referee costs. Do not use initial authored enemy size/value/labels as actor inputs.

Preserve exact existing v1/v2 loading, names/order/numeric semantics, legal-action masks, logits and default decisions. A migration with zero new weights must reproduce old logits on the same observations. Actor-available own/identified profile costs and the declared valuation convention must be separated from hidden enemy truth. Terrain choices remain ACH-1054, and resource outcomes/reward are ACH-1061.

Start with new report/design/test proposal files only; no shared source, Cargo/native calls, new cache or campaign without announcing an integration window. This is a concrete next task, not a claim the 64-input policy already sees large-force size or value correctly. Include how the trainer selects the feature schema and fingerprints it for exact resume.

## Tracking summary (2026-10-24)

Status: INTEGRATED / TESTED. Owner: Codex + GPT-6.1 Sol Medium helper.

[Versioned scale/value inputs](ACH-1060-scale-value-features.md); counts beyond16, legal known resource/composition information, exact old model semantics and resume identity.
