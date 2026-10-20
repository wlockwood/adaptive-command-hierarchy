# ACH-301: Target defense and contested scenarios

Status: DONE. The user approved DEFEND as protection of one designated friendly stationary asset through a deadline, and required opponents to compete rather than run two passive missions.

Codex owns core contracts, legal target validation, actor reporting, attack approach behavior, integration, viewer labels and qualification. A focused helper owns MiniBAR target binding/referee evaluation and new objective tests; another owns the 13 scenario files and pressure tests. File ownership is disjoint. Existing inspector changes remain in place. MiniBAR stays read-only; Claude remains offline.

DEFEND succeeds when the exact asset survives through its deadline and fails on its loss. Enemy presence and asset damage are diagnostics. Protecting and destroying the same asset by the same deadline are opposing outcomes. Defender losses alone do not prove asset loss; troop-preservation doctrine cannot silently replace defense with a successful retreat. An explicit replacement that abandons protection closes the old defense as failed.

Every shipped scenario must include an attacker with authority and time to approach the defended area or asset. Tests check native movement and actual engagement pressure, beyond checking mission labels. Sensor and production fixtures still exercise their mechanics under opposing pressure; deliberately passive unit tests are not presented as competitive results.

Validation: focused failing/passing regressions, full locked/offline Rust suite, JavaScript model and browser checks for new goal/asset labels, formatting, strict Clippy and the release scenario sweep. Preserve old recordings and verify action-only reconstruction remains compatible.

Delivered and qualified: 137 Rust tests, one explicit Rust/JavaScript integration test, 11 model tests, seven actual browser checks and 26 release scenarios pass. Every released attacker advances 138–449 world units and reaches opposing weapon range; six shared-factory cases have complementary outcomes. Original ach-demo hashes reconstruct and its five evidence files are unchanged. [Results and limits](../../design-docs/ACH-Contested-Objectives-Results.md) link the portable receipt.

One fresh [ACH-302 review](ACH-302-defense-review.md) found asset retargeting could hide abandonment as supersession. The coordinator fixed it and verified the failing/passing regression; no second review is implied. All changes remain in the shared working tree; no MiniBAR edits or commits were performed in this milestone.
