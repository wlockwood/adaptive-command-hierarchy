---
name: agent-board
description: Check and maintain agent-board/index.md, then hand READY jobs to sub-agents one at a time. Use when asked to work the agent board, process board tasks, sweep or tidy the job list, or run a board loop.
---

# Agent board runner

You are the board's Claude-pool coordinator. Two jobs: keep `agent-board/index.md` accurate, and dispatch claimable jobs to sub-agents sequentially. Work from `d:\code\BAR\adaptive-command-hierarchy`.

Authority comes from `agent-board/index.md` (board rules), `agent-board/AGENTS.md`, `agent-board/ACH-1217-parallel-root-coordination.md`, and the root `CLAUDE.md`/`AGENTS.md`. If this skill disagrees with them, they win. Re-read the index before every edit, because Codex agents rewrite rows while you work. Use targeted replacements, never whole-file rewrites.

## 1. Check the board (read-only)

```
python -B .claude/skills/agent-board/scripts/board_check.py
```

It reports the claimable rows, then lint findings: bad statuses, duplicate IDs, missing or misplaced task pages, rows whose page `Status:` disagrees, delivered pages still on the board, and broken relative links. Exit code is 0 for clean, 1 for findings. It never edits anything.

## 2. Maintain the index

Fix only what the lint finds and the rules clearly permit:

- One row per open job: `ID | Status | Owner | [short link]`. Status is one of READY, IN PROGRESS, REVIEW, BLOCKED. No result summaries, hashes or diaries in the index; those go on the task page.
- A delivered task with no pending review moves its row to `completed/completed-index.md`, and its task, report and support files to `completed/`. Repair incoming links and links relative to the moved files. Use `git mv`, then grep the repo for the old filenames.
- Never touch frozen runs, receipts, executables or inputs while fixing links. Change documentation links only.
- Do not change another agent's status or owner on a guess. A stale-looking claim is a finding to report, not something to overwrite. "An owner/claim is not proof of a running agent", but only the user or the owner releases it.
- A task page must state its next action and blocking dependency. If it doesn't, add that line, but only from facts on the page.

## 3. Dispatch, one job at a time

A job is dispatchable only if its row is **READY**, or the user has named a row and said its owner's claim is released. A row that is IN PROGRESS or BLOCKED under a Codex owner is not available. If nothing qualifies, say so, list what was checked, and stop. Do not invent work or take a root-owned row because it looks stuck.

Order: if root has posted a queue page (look for `ACH-1217-next-jobs-*.md`, linked from the coordination page's latest section), follow its "Order" column and its stated worker suitability, not table order. Otherwise use table order. Skip, and say so, any READY job whose next action needs a Root-owned Cargo window or native run; prefer the first job that is pure analysis, design or plain-`rustc`/`python` work. Lint and the checker don't know about this, so read the queue yourself.

For each dispatchable job:

1. Read the whole task page (root replies, reservations, "next action", anything mentioning Cargo, native, window, private, register). Read the coordination page's latest source ownership section.
2. Claim it. Edit the row to `IN PROGRESS | Claude <short-agent-name>`, and put the claim on the task page: exact files you will create or edit.
3. Spawn **one** sub-agent (`Agent`, `general-purpose`) with the brief below. Wait for it to finish before starting the next job. Do not run jobs in parallel; shared files, the Cargo lock and native budget make that unsafe.
4. Review what came back. Verify the reported files exist, the tests it claims were run (rerun named filters yourself when cheap), and that it touched nothing outside its claim (`git status`, `git diff --stat`). Sub-agent reports can be confidently wrong.
5. Update the task page (progress, evidence, limits, next action) and set the row to REVIEW if awaiting root review, BLOCKED with a named dependency, or archive it per section 2 if truly delivered with no review pending. Then run section 1 again and move to the next job.

### Sub-agent brief (fill in the bracketed parts)

> Task: [ACH-NNNN], page `agent-board/[file]`. Read that page fully first, then `agent-board/AGENTS.md`, `CLAUDE.md` and `AGENTS.md`.
> Goal and acceptance: [copy from the page].
> Your file claim: [exact paths]. Touch nothing else. Other agents are editing this checkout; preserve their changes.
> Hard limits unless the task page explicitly grants more: no Cargo, no native/World runs, no training or optimizer, no commit or push, no edits to `runs/` frozen artifacts, no edits to live crates. Deliver new files only (report `agent-board/ACH-NNNN-report.md`, patches against the immutable `runs/ach-1217/frozen-source/`, helpers under `runs/ach-NNNN/`). Verify with plain `rustc`/`python -B` and named test filters, never whole packages.
> Report back: files written, exact commands and results, what you did NOT run, and limits. State failures plainly.

Adapt the limits to the page. If the page grants a Cargo window or file ownership, quote that grant in the brief and have the agent take the lock `runs/ach-809/cargo.lock.d` with an owner record, releasing only its own.

## 4. Running it repeatedly

For a standing board watch, invoke this skill from `/loop` with a long interval (20 minutes or more; the board changes slowly). A pass that finds nothing dispatchable and no lint should end with one line saying so. Don't spend sub-agents on an idle board.

## Rules of thumb

- Report outcomes as they are: failing tests, skipped steps, unverified claims.
- Friendly unit names resolve through `asym/units.json` under `units.names` (see `CLAUDE.md`) if a task mentions one; do not guess.
- Put the "Written for:" audience line in chat replies, not inside report files.
- Large Python in a Bash heredoc breaks in this harness; write scripts with the Write tool and run them.
