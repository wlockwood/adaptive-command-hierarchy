"""Unit tests for tools/check_agent_board.py using temporary boards only."""
from __future__ import annotations

from datetime import date
import hashlib
import io
import json
import os
from pathlib import Path
import sys
import tempfile
import unittest
from contextlib import redirect_stdout
from unittest.mock import patch

TOOLS_DIR = Path(__file__).resolve().parent
if str(TOOLS_DIR) not in sys.path:
    sys.path.insert(0, str(TOOLS_DIR))

import check_agent_board as linter


def _snapshot_tree(root: Path) -> dict[str, str]:
    files: dict[str, str] = {}
    for path in sorted(root.rglob("*")):
        if path.is_file():
            files[path.relative_to(root).as_posix()] = hashlib.sha256(path.read_bytes()).hexdigest()
    return files


class BoardLintTests(unittest.TestCase):
    def setUp(self):
        environment = patch.dict(os.environ)
        environment.start()
        self.addCleanup(environment.stop)
        os.environ.pop("ACH_DATA_ROOT", None)
        os.environ.pop("ACH_CODE_ROOT", None)
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.root = Path(self.tmp.name)
        (self.root / ".ach-storage.json").write_text(
            json.dumps({"schema": 1, "code_root": str(self.root), "data_root": str(self.root)}),
            encoding="utf-8",
        )
        self.board = self.root / "agent-board"
        self.completed = self.board / "completed"
        self.tools = self.root / "tools"
        self.board.mkdir(parents=True)
        self.completed.mkdir(parents=True)
        self.tools.mkdir(parents=True)
        (self.tools / "helper.py").write_text("# helper\n", encoding="utf-8")
        (self.board / "AGENTS.md").write_text("# Rules\n", encoding="utf-8")
        (self.completed / "README.md").write_text("# Completed\n", encoding="utf-8")

    def _write_clean_board(self):
        # Completed history with duplicate archived ID (ACH-100) and archived file resolution.
        (self.completed / "2026-10.md").write_text(
            "# Completed: 2026-10\n\n"
            "### ACH-100\n\n"
            "- `ACH-100-archived-report.md` — 120 bytes; SHA-256 `abcdef`.\n",
            encoding="utf-8",
        )
        (self.completed / "completed-index.md").write_text(
            "# Completed index\n\n"
            "| ID | Status | Owner | Task |\n"
            "| --- | --- | --- | --- |\n"
            "| ACH-100 | DONE | Claude | [First entry](2026-10.md#ach-100) |\n"
            "| ACH-100 | DONE | Codex | [Duplicate historical entry](2026-10.md#ach-100) |\n",
            encoding="utf-8",
        )
        (self.completed / "archive-catalog.json").write_text(
            json.dumps(
                {
                    "schema": "ach-board-monthly-catalog-v1",
                    "archives": {
                        "2026-10": {
                            "month": "2026-10",
                            "archive": "agent-board-2026-10.7z",
                            "files": [
                                {
                                    "name": "ACH-100-archived-report.md",
                                    "path": "agent-board/completed/ACH-100-archived-report.md",
                                    "task_id": "ACH-100",
                                }
                            ],
                        }
                    },
                }
            ),
            encoding="utf-8",
        )

        # Index with BOM + CRLF + code block containing decoy links/rows.
        index_content = (
            "\ufeff# Agent board\r\n\r\n"
            "```markdown\r\n"
            "| ACH-999 | DONE | Ghost | [Fake](does-not-exist.md) |\r\n"
            "```\r\n\r\n"
            "## Tasks\r\n\r\n"
            "| ID | Status | Owner | Task |\r\n"
            "| --- | --- | --- | --- |\n"
            "| ACH-201 | READY | Unclaimed | [Ready task](ACH-201-ready.md) |\r\n"
            "| ACH-202 | IN PROGRESS | Gemini worker_202 | [Active task](ACH-202-active.md) |\r\n"
            "| ACH-203 | BLOCKED | Codex root | [Blocked task](ACH-203-blocked.md) |\r\n"
            "| ACH-204 | REVIEW | Claude rev_204 | [Review task](ACH-204-review.md) |\r\n"
        )
        (self.board / "index.md").write_bytes(index_content.encode("utf-8"))

        # ACH-201: READY with BOM/CRLF, code block decoy, negated dependency prose, and archive links.
        ready_bytes = (
            "\ufeff# ACH-201: Ready task\r\n\r\n"
            "Status: READY. Owner: Unclaimed. Priority: P1.\r\n\r\n"
            "Next action: build the checker using [helper](../tools/helper.py).\r\n\r\n"
            "Blocking dependency: none. No dependency on ACH-202; do not wait for ACH-203.\r\n\r\n"
            "See [archived summary](completed/2026-10.md#ach-100) and "
            "[archived report](completed/ACH-100-archived-report.md).\r\n\r\n"
            "```markdown\r\n"
            "Status: DONE\r\n"
            "Blocking dependency: ACH-999\r\n"
            "[broken](missing-inside-code.md)\r\n"
            "```\r\n"
        ).encode("utf-8")
        (self.board / "ACH-201-ready.md").write_bytes(ready_bytes)

        # ACH-202: IN PROGRESS with historical section containing superseded Status: DONE / old Owner.
        (self.board / "ACH-202-active.md").write_text(
            "# ACH-202: Active task\n\n"
            "Status: IN PROGRESS. Owner: Gemini worker_202.\n\n"
            "November 12 update: implementing parser.\n\n"
            "Next action: finish tests.\n\n"
            "Blocking dependency: none.\n\n"
            "## Details\n\n"
            "See [details](#details) and [duplicate section](#details-1).\n\n"
            "## Details\n\n"
            "Second section.\n\n"
            "## Earlier evidence and handoff history\n\n"
            "Status: READY. Owner: Unclaimed.\n",
            encoding="utf-8",
        )

        # ACH-203: BLOCKED with mixed CR and named blocker.
        (self.board / "ACH-203-blocked.md").write_bytes(
            b"# ACH-203: Blocked task\r"
            b"Status: BLOCKED. Owner: Codex root.\r"
            b"Next action: wait for ACH-202 fixture.\r"
            b"Blocking dependency: [ACH-202](ACH-202-active.md).\r"
        )

        # ACH-204: REVIEW task.
        (self.board / "ACH-204-review.md").write_text(
            "# ACH-204: Review task\n\n"
            "Status: REVIEW. Owner: Claude rev_204.\n\n"
            "Next action: root review of delivered patch.\n\n"
            "Blocking dependency: none.\n",
            encoding="utf-8",
        )

    def test_clean_board_passes_with_bom_crlf_anchors_and_archived_history(self):
        self._write_clean_board()
        before = _snapshot_tree(self.root)
        report = linter.lint_board(self.root, as_of=date(2026, 11, 13))
        after = _snapshot_tree(self.root)

        self.assertEqual(before, after)
        self.assertEqual(report["summary"]["errors"], 0, report["diagnostics"])
        self.assertEqual(report["summary"]["warnings"], 0, report["diagnostics"])
        self.assertEqual(report["summary"]["suggestions"], 0, report["diagnostics"])
        self.assertEqual(report["summary"]["open_tasks"], 4)
        self.assertGreaterEqual(report["summary"]["resolved_archived_links"], 1)

    def test_external_catalog_in_configured_data_root_resolves_archived_links(self):
        self._write_clean_board()
        ext_data = self.root / "external-data"
        archive_dir = ext_data / "history/agent-board"
        archive_dir.mkdir(parents=True)
        (self.completed / "archive-catalog.json").unlink()
        (self.completed / "2026-10.md").write_text("# Completed: 2026-10\n\n### ACH-100\n", encoding="utf-8")
        (archive_dir / "archive-catalog.json").write_text(
            json.dumps(
                {
                    "schema": "ach-board-monthly-catalog-v1",
                    "archives": {
                        "2026-10": {
                            "month": "2026-10",
                            "archive": "agent-board-2026-10.7z",
                            "files": [
                                {
                                    "name": "ACH-100-archived-report.md",
                                    "path": "agent-board/completed/ACH-100-archived-report.md",
                                    "task_id": "ACH-100",
                                }
                            ],
                        }
                    },
                }
            ),
            encoding="utf-8",
        )
        (self.root / ".ach-storage.json").write_text(
            json.dumps({"schema": 1, "code_root": str(self.root), "data_root": str(ext_data)}),
            encoding="utf-8",
        )

        report = linter.lint_board(self.root, as_of=date(2026, 11, 13))
        self.assertEqual(report["summary"]["errors"], 0, report["diagnostics"])
        self.assertGreaterEqual(report["summary"]["resolved_archived_links"], 1)

    def test_duplicate_live_ids_invalid_status_and_mismatches_fail(self):
        self._write_clean_board()
        (self.board / "index.md").write_text(
            "# Agent board\n\n"
            "| ID | Status | Owner | Task |\n"
            "| --- | --- | --- | --- |\n"
            "| ACH-201 | READY | Codex someone | [Ready task](ACH-201-ready.md) |\n"
            "| ACH-201 | DONE | Unclaimed | [Active task](ACH-202-active.md) |\n",
            encoding="utf-8",
        )
        report = linter.lint_board(self.root, as_of=date(2026, 11, 13))
        codes = {d["code"] for d in report["diagnostics"] if d["severity"] == "error"}
        self.assertIn("duplicate_live_id", codes)
        self.assertIn("invalid_live_status", codes)
        self.assertIn("ready_row_has_owner", codes)
        self.assertIn("status_mismatch", codes)
        self.assertIn("owner_mismatch", codes)

    def test_ready_page_with_hidden_prerequisite_and_blocked_without_dependency_fail(self):
        self._write_clean_board()
        (self.board / "ACH-201-ready.md").write_text(
            "# ACH-201: Ready task\n\n"
            "Status: READY. Owner: Unclaimed.\n\n"
            "Next action: start after dependency.\n\n"
            "Blocking dependency: ACH-202 must land first.\n",
            encoding="utf-8",
        )
        (self.board / "ACH-203-blocked.md").write_text(
            "# ACH-203: Blocked task\n\n"
            "Status: BLOCKED. Owner: Codex root.\n\n"
            "Next action: wait.\n\n"
            "Blocking dependency: none.\n",
            encoding="utf-8",
        )
        report = linter.lint_board(self.root, as_of=date(2026, 11, 13))
        codes = {d["code"] for d in report["diagnostics"] if d["severity"] == "error"}
        self.assertIn("ready_with_unmet_prerequisite", codes)
        self.assertIn("blocked_missing_dependency", codes)

    def test_ready_page_with_depends_on_open_task_fails(self):
        self._write_clean_board()
        (self.board / "ACH-201-ready.md").write_text(
            "# ACH-201: Ready task\n\n"
            "Status: READY. Owner: Unclaimed.\n\n"
            "Next action: implement once dependency closes.\n\n"
            "Blocking dependency: none.\n\n"
            "Depends on ACH-203.\n",
            encoding="utf-8",
        )
        report = linter.lint_board(self.root, as_of=date(2026, 11, 13))
        codes = {d["code"] for d in report["diagnostics"] if d["severity"] == "error"}
        self.assertIn("ready_with_unmet_prerequisite", codes)

    def test_missing_next_action_and_broken_links_fail_without_scanning_runs(self):
        self._write_clean_board()
        ext_data = self.root / "external-data"
        (ext_data / "runs/exp-ok").mkdir(parents=True)
        (ext_data / "runs/exp-ok/REPORT.md").write_text("# ok\n", encoding="utf-8")
        (self.root / ".ach-storage.json").write_text(
            json.dumps({"schema": 1, "code_root": str(self.root), "data_root": str(ext_data)}),
            encoding="utf-8",
        )
        (self.board / "ACH-204-review.md").write_text(
            "# ACH-204: Review task\n\n"
            "Status: REVIEW. Owner: Claude rev_204.\n\n"
            "See [missing tool](../tools/does_not_exist.py), "
            "[missing anchor](ACH-202-active.md#nonexistent), "
            "[missing archive](completed/ACH-999-missing.md), "
            "[escaped](../../outside.md), "
            "[present run](../runs/exp-ok/REPORT.md), and "
            "[untracked run](../runs/exp-1/REPORT.md).\n",
            encoding="utf-8",
        )
        report = linter.lint_board(self.root, as_of=date(2026, 11, 13))
        errors = {d["code"] for d in report["diagnostics"] if d["severity"] == "error"}
        warnings = {d["code"] for d in report["diagnostics"] if d["severity"] == "warning"}
        self.assertIn("missing_next_action", errors)
        self.assertIn("missing_live_support_link", errors)
        self.assertIn("broken_anchor", errors)
        self.assertIn("missing_archived_target", errors)
        self.assertIn("link_escapes_repo", errors)
        self.assertIn("missing_run_artifact", warnings)
        missing_run_targets = [
            d["target"] for d in report["diagnostics"] if d["code"] == "missing_run_artifact"
        ]
        self.assertEqual(missing_run_targets, ["../runs/exp-1/REPORT.md"])

    def test_orphaned_delivered_files_and_stale_claims_are_suggestions_only(self):
        self._write_clean_board()
        (self.board / "ACH-100-delivered-leftover.md").write_text(
            "# ACH-100: Old delivered task\n\nStatus: DONE. Owner: Codex.\n",
            encoding="utf-8",
        )
        (self.board / "ACH-202-active.md").write_text(
            "# ACH-202: Active task\n\n"
            "Status: IN PROGRESS. Owner: Gemini worker_202.\n\n"
            "2026-10-20 update: review packet ready, awaiting root review.\n\n"
            "Next action: confirm review.\n\n"
            "Blocking dependency: none.\n",
            encoding="utf-8",
        )
        report = linter.lint_board(self.root, stale_days=7, as_of=date(2026, 11, 13))
        self.assertEqual(report["summary"]["errors"], 0, report["diagnostics"])
        suggestions = {d["code"]: d for d in report["diagnostics"] if d["severity"] == "suggestion"}
        self.assertIn("orphaned_delivered_file", suggestions)
        self.assertIn("stale_claim_candidate", suggestions)
        self.assertIn("claim_possibly_ready_for_review", suggestions)
        self.assertIn("not evidence of an active or dead process", suggestions["stale_claim_candidate"]["message"])

        # CLI returns 0 when only suggestions/warnings exist, and emits valid JSON.
        buf = io.StringIO()
        with redirect_stdout(buf):
            rc = linter.main(["--root", str(self.root), "--as-of", "2026-11-13", "--json"])
        self.assertEqual(rc, 0)
        parsed = json.loads(buf.getvalue())
        self.assertEqual(parsed["schema"], linter.SCHEMA)
        self.assertEqual(parsed["summary"]["suggestions"], len(suggestions))

    def test_cli_returns_nonzero_on_errors_and_invalid_args(self):
        self._write_clean_board()
        (self.board / "ACH-201-ready.md").unlink()
        buf = io.StringIO()
        with redirect_stdout(buf):
            rc = linter.main(["--root", str(self.root), "--as-of", "2026-11-13"])
        self.assertEqual(rc, 1)
        self.assertIn("missing_task_page", buf.getvalue())

        bad_rc = linter.main(["--root", str(self.root), "--as-of", "not-a-date"])
        self.assertEqual(bad_rc, 2)


if __name__ == "__main__":
    unittest.main()
