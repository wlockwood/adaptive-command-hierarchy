# Scout integration review

Status: READY for Claude. Read-only; no Rust edits, builds, native episodes or E3 access. Root owns current source/qualification.

The ACH-1011 scouting implementation is preserved as runs/ach-1011/ach-1011.patch and its report, but remains unintegrated. Current hard Raid families lose their short-range observers early; target sight then becomes an execution bottleneck. Audit whether integrating the explicit reconnaissance/chaff layer would address that cause while preserving authority and old behavior.

Compare the patch against current runtime/observation contracts and the actual frozen BAR catalog. In particular, current own_sight_ranges carries effective own sensor ranges; the old patch adds CombatProfile.sight_range and shot-flight facts. Distinguish static catalog facts from effective own sensor observations, avoid a duplicate/conflicting sight contract, and preserve role/job authority rather than identifying expendability by unit cost/ID.

Recommend a minimal bounded integration or concrete contraindication. Explain survival/knowledge versus loss of scout damage, contact freshness, and changed combat outcomes; do not assume earlier survival results under old stats prove today's outcome or jitter benefit. List exact files/conflicts and needed tests/old guard qualification. No implementation is authorized by this review ticket. Write ACH-1029-report.md and mark your claim in index.md.

## Tracking summary (2026-10-24)

Status: CLOSED / SUPERSEDED. Owner: Claude.

[Scout integration review](ACH-1029-scout-integration-review.md), [report](ACH-1029-report.md); answered by ACH-1032's port and ACH-1034's 68-case measurement (Flea lost 54 to 0 with a job; recon alone costs 4 historical successes; no jitter benefit).
