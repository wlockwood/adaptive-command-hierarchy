# ACH-812: synchronized runtime integration review

Owner: cheap Codex helper. Read-only review while Claude prepares the bounded pacer under ACH-811.

Review root's pending diff in `crates/ach-core/src/runtime.rs`, `brains/platoon_plan.rs`, `crates/ach-runner/src/artifacts.rs` and execution identity/native tests. The new pacer module may not exist yet; review the activation/data-flow contract rather than inventing its implementation. Frozen primary training stays read-only.

Check that Historical/Coordinated semantics and command ordering stay unchanged, Synchronized uses shared engagement/asset defense, only live nonlegacy Direct/Pincer raids can pace, retreat/expiry/revision override pacing, and explicit configuration identity separates all three modes. Identify missing useful integration coverage. No implementation edits. Report actionable severity-ranked findings in `agent-board/completed/ACH-812-report.md`, with file/line references and evidence. Keep scope bounded; root owns corrections and full verification.
