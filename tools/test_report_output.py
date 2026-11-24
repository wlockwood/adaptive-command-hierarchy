#!/usr/bin/env python3
"""ACH-1305: report-destination boundary and producer-shaped offline-review fixtures.

Temporary directories only. Campaigns are produced by the real resilient
Scheduler driven through the checked-in fake native boundary
(`resilient_training_test_helpers`), so manifest names, journal chains, status
files and attempt receipts come from the actual producer code, never from a
hand-written fixture schema. No Cargo, native process, training or real run is
touched.
"""
from __future__ import annotations

import contextlib
import hashlib
import importlib.util
import io
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest
from unittest import mock

TOOLS_DIR = Path(__file__).resolve().parent
if str(TOOLS_DIR) not in sys.path:
    sys.path.insert(0, str(TOOLS_DIR))

import analyze_resilient_training as analyzer
import audit_training_lineage as auditor
import overnight_fixed_training as fixed
import report_output
from report_output import ReportOutputError, check_destinations, publish_reports
from resilient_training import FORMAT
from resilient_training_scheduler import Scheduler
from resilient_training_test_helpers import FakeOwned, fixture, reset
import test_scout_information_metrics as scout_fixtures
from test_audit_training_lineage import _build_fixed_package, _dense_policy, _adam

_SPEC = importlib.util.spec_from_file_location("scout_information_metrics", TOOLS_DIR / "scout_information_metrics.py")
scout = importlib.util.module_from_spec(_SPEC)
_SPEC.loader.exec_module(scout)


class DenseFakeOwned(FakeOwned):
    """Checked-in fake boundary with complete checkpoint wire shapes, never Native."""
    def __init__(self, argv, cwd, folder, **kwargs):
        super().__init__(argv, cwd, folder, **kwargs)
        if self.code != 0 or "--pipeline-job" in argv:
            return
        run = Path(argv[argv.index("--out") + 1]) if "--gradient-config" in argv else Path(
            argv[argv.index("--gradient-resume") + 1])
        for name in ("initial-state.json", "checkpoint.json"):
            path = run / name
            doc = fixed.read(path)
            checkpoint = doc["checkpoint"] if name == "initial-state.json" else doc
            for key in ("actor", "best_actor"):
                fill = checkpoint[key]["parameters"][0]
                checkpoint[key] = _dense_policy(fill=fill)
            checkpoint["critic"] = _dense_policy(actions=["value"], fill=0.0)
            for key, model in (("actor_optimizer", "actor"), ("critic_optimizer", "critic")):
                checkpoint[key] = _adam(len(checkpoint[model]["parameters"]), step=checkpoint[key]["step"])
            fixed.persist(path, doc)


# ---------------------------------------------------------------- helpers
def snapshot(root: Path) -> dict[str, object]:
    """Every directory, file byte-hash and mtime below ``root`` (links not followed)."""
    state: dict[str, object] = {}
    for current, dirs, files in os.walk(root):
        for name in dirs + files:
            path = Path(current, name)
            rel = str(path.relative_to(root))
            if os.path.islink(path) or (path.is_dir() and not path.is_file()):
                state[rel] = ("dir",)
            else:
                state[rel] = (hashlib.sha256(path.read_bytes()).hexdigest(), path.stat().st_mtime_ns)
    return state


def run_cli(main, argv):
    out, err = io.StringIO(), io.StringIO()
    with contextlib.redirect_stdout(out), contextlib.redirect_stderr(err):
        rc = main(argv)
    return rc, out.getvalue(), err.getvalue()


def build_producer_campaign(root: Path, *, lanes: int = 2, slots: int | None = None, hang_first: bool = False,
                            iterations: int = 3, cutoff_after_ticks: int | None = None, dense_checkpoints: bool = False) -> Path:
    """Run the real Scheduler with the fake native boundary to a terminal state.

    ``cutoff_after_ticks`` jumps the wall clock past the training cutoff after that many scheduler turns,
    which retires still-unstarted reserves as `unused` exactly like the real overnight cutoff did.
    """
    reset()
    root.mkdir(parents=True)
    manifest = fixture(root, lanes=lanes, iterations=iterations)
    if dense_checkpoints:
        fixed.persist(root / "initial.json", _dense_policy(fill=0.0))
    if slots is not None:
        manifest["controls"]["slots"] = slots
        manifest["controls"]["reserves"] = lanes - slots
    manifest["format"] = FORMAT
    fixed.persist(root / "resilient-manifest.json", manifest)
    fixed.persist(root / "contract.json", dict(
        format=FORMAT + "-contract", manifest_sha256=fixed.sha(root / "resilient-manifest.json"),
        limits=manifest["limits"], final_deadline=manifest["controls"]["final_deadline"]))
    if hang_first:
        FakeOwned.modes = {"lane-00": "hang"}
    clock = [1.0]
    scheduler = Scheduler(root, manifest, clock=lambda: clock[0], wall=lambda: clock[0], factory=DenseFakeOwned if dense_checkpoints else FakeOwned)
    try:
        for turn in range(80):
            if scheduler.tick():
                break
            clock[0] += 302 if hang_first else 1
            if cutoff_after_ticks is not None and turn + 1 == cutoff_after_ticks:
                clock[0] = manifest["controls"]["train_deadline"] + 1
        else:
            raise AssertionError("fake campaign did not reach a terminal state")
        assert scheduler.state["terminal"]
    finally:
        scheduler.lock.close()
    return root


def make_junction(link: Path, target: Path) -> bool:
    if os.name != "nt":
        return False
    result = subprocess.run(["cmd", "/c", "mklink", "/J", str(link), str(target)], capture_output=True)
    return result.returncode == 0 and link.exists()


def make_symlink(link: Path, target: Path) -> bool:
    try:
        os.symlink(target, link)
        return True
    except (OSError, NotImplementedError, AttributeError):
        return False


def make_hardlink(link: Path, target: Path) -> bool:
    try:
        os.link(target, link)
        return True
    except (OSError, NotImplementedError, AttributeError):
        return False


class TempCase(unittest.TestCase):
    def setUp(self):
        reset()
        holder = tempfile.TemporaryDirectory()
        self.addCleanup(holder.cleanup)
        self.root = Path(holder.name).resolve()

    def tearDown(self):
        reset()


# ---------------------------------------------------------------- the boundary itself
class DestinationBoundary(TempCase):
    def setUp(self):
        super().setUp()
        self.package = self.root / "package"
        (self.package / "final").mkdir(parents=True)
        self.evidence = self.package / "final" / "winner.json"
        self.evidence.write_text('{"evidence": true}', encoding="utf-8")
        self.reports = self.root / "reports"
        self.guard = dict(protected_roots=[self.package])

    def refused(self, outputs, **extra):
        before = snapshot(self.root)
        with self.assertRaises(ReportOutputError) as caught:
            publish_reports(outputs, **{**self.guard, **extra})
        self.assertEqual(before, snapshot(self.root), "a refusal must change nothing, not even directories")
        return " | ".join(caught.exception.reasons)

    def test_plain_new_report_is_published_atomically_with_no_leftovers(self):
        target = self.reports / "nested" / "r.json"
        done = publish_reports([("json", target, '{"a": 1}\n')], **self.guard)
        self.assertEqual(done, [target])
        self.assertEqual(target.read_text(encoding="utf-8"), '{"a": 1}\n')
        self.assertEqual([p.name for p in target.parent.iterdir()], ["r.json"])

    def test_output_inside_source_package_or_equal_to_source_file_is_refused(self):
        for name in ("winner.json", "new-report.json", "deep/er/report.md"):
            with self.subTest(name=name):
                self.assertIn("inside the source package", self.refused([("json", self.package / "final" / name, "x")]))
        text = self.refused([("md", self.evidence, "x")], protected_files=[self.evidence], protected_roots=[])
        self.assertIn("aliases, source file", text.replace("is, or ", "").replace("aliases", "aliases"))

    def test_dotdot_and_case_variants_cannot_reach_source_package(self):
        sneaky = self.reports / ".." / "package" / "final" / "winner.json"
        self.assertIn("inside the source package", self.refused([("json", sneaky, "x")]))
        if os.name == "nt":
            shouting = Path(str(self.evidence).upper())
            self.assertIn("inside the source package", self.refused([("json", shouting, "x")]))

    def test_json_and_markdown_collision_is_refused_before_anything_is_written(self):
        same = self.reports / "both.out"
        self.assertIn("same destination", self.refused([("json", same, "{}"), ("md", same, "# x")]))
        self.assertIn("same destination", self.refused([("json", self.reports / "a.txt", "{}"),
                                                         ("md", self.reports / "." / "a.txt", "# x")]))
        if os.name == "nt":
            self.assertIn("same destination", self.refused([("json", self.reports / "A.json", "{}"),
                                                             ("md", self.reports / "a.JSON", "# x")]))

    def test_every_destination_is_validated_before_the_first_write(self):
        good = self.reports / "good" / "report.json"
        bad = self.package / "report.md"
        self.refused([("json", good, "{}"), ("md", bad, "# x")])
        self.assertFalse(self.reports.exists(), "the valid destination's directory must not have been created")
        good.parent.mkdir(parents=True)
        good.write_text("keep", encoding="utf-8")
        self.refused([("json", self.reports / "fresh.json", "{}"), ("md", good, "# x")])
        self.assertFalse((self.reports / "fresh.json").exists())

    def test_existing_unrelated_report_is_preserved_unless_replacement_is_explicit(self):
        self.reports.mkdir()
        report = self.reports / "r.json"
        report.write_text("old unrelated report", encoding="utf-8")
        self.assertIn("already exists", self.refused([("json", report, "new")]))
        self.assertEqual(report.read_text(encoding="utf-8"), "old unrelated report")
        publish_reports([("json", report, "new")], replace_existing=True, **self.guard)
        self.assertEqual(report.read_text(encoding="utf-8"), "new")
        self.assertEqual([p.name for p in self.reports.iterdir()], ["r.json"])

    def test_explicit_replacement_never_overrides_source_protection_or_large_files(self):
        self.assertIn("inside the source package",
                      self.refused([("json", self.evidence, "x")], replace_existing=True))
        self.reports.mkdir()
        big = self.reports / "capture.bin"
        big.write_bytes(b"0" * 129)
        self.assertIn("larger than a report", self.refused([("json", big, "x")], replace_existing=True, max_bytes=128))

    def test_size_bound_names_the_destination_and_is_checked_before_writing(self):
        text = self.refused([("json", self.reports / "r.json", "x" * 65), ("md", self.reports / "r.md", "ok")],
                            max_bytes=64)
        self.assertIn("json", text)
        self.assertIn("exceeds", text)

    def test_directories_odd_names_and_file_ancestors_are_refused(self):
        self.reports.mkdir()
        self.assertIn("not a regular file", self.refused([("json", self.reports, "x")], replace_existing=True))
        self.assertIn("must name a file", self.refused([("json", str(self.reports) + os.sep, "x")]))
        self.assertIn("plain file name", self.refused([("json", self.reports / "r.json:stream", "x")]))
        blocker = self.reports / "blocker"
        blocker.write_text("a file", encoding="utf-8")
        self.assertIn("not a directory", self.refused([("json", blocker / "sub" / "r.json", "x")]))

    def test_checking_destinations_is_strictly_nonmutating(self):
        before = snapshot(self.root)
        plan = check_destinations([("json", self.reports / "a" / "b.json", None)], **self.guard)
        self.assertEqual(len(plan), 1)
        self.assertEqual(before, snapshot(self.root))
        self.assertFalse(self.reports.exists())

    def test_symlink_destination_and_symlinked_parent_are_refused(self):
        link = self.root / "link.json"
        if not make_symlink(link, self.evidence):
            self.skipTest("symlinks cannot be created here")
        self.assertIn("link", self.refused([("json", link, "x")], replace_existing=True))
        self.assertEqual(self.evidence.read_text(encoding="utf-8"), '{"evidence": true}')
        folder = self.root / "linked-dir"
        if make_symlink(folder, self.package):
            self.assertIn("inside the source package", self.refused([("json", folder / "final" / "r.json", "x")]))
        # A link to a harmless place outside the package is not by itself an error for the parent.
        harmless = self.root / "harmless"
        harmless.mkdir()
        via = self.root / "via"
        if make_symlink(via, harmless):
            with self.assertRaises(ReportOutputError):
                publish_reports([("json", via / "r.json", "ok")], **self.guard)
            self.assertFalse((harmless / "r.json").exists())

    def test_hardlink_alias_of_source_evidence_is_refused_even_when_replacement_is_explicit(self):
        alias = self.root / "alias.json"
        if not make_hardlink(alias, self.evidence):
            self.skipTest("hard links cannot be created here")
        self.assertIn("hard-link alias", self.refused([("json", alias, "x")], replace_existing=True))
        self.assertEqual(self.evidence.read_text(encoding="utf-8"), '{"evidence": true}')
        # Same alias detected through an explicitly protected file with no protected root.
        self.assertIn("hard-link alias", self.refused([("json", alias, "x")], replace_existing=True,
                                                      protected_roots=[], protected_files=[self.evidence]))

    def test_junction_into_the_package_is_refused_where_creatable(self):
        junction = self.root / "junction"
        if not make_junction(junction, self.package):
            self.skipTest("directory junctions cannot be created here")
        self.addCleanup(lambda: os.path.isdir(junction) and os.rmdir(junction))
        self.assertIn("inside the source package", self.refused([("json", junction / "final" / "r.json", "x")]))
        self.assertIn("inside the source package",
                      self.refused([("json", junction / "final" / "winner.json", "x")], replace_existing=True))
        self.assertEqual(self.evidence.read_text(encoding="utf-8"), '{"evidence": true}')

    def test_publication_failure_rolls_back_new_and_replaced_outputs(self):
        self.reports.mkdir()
        old = self.reports / "old.json"
        old.write_text("old", encoding="utf-8")
        new = self.reports / "new.json"
        real_replace, real_link = os.replace, os.link

        failed = []
        def replace_fails_for_old(src, dst):
            if Path(dst) == old and not failed:
                failed.append(True)
                raise OSError("simulated disk failure")
            return real_link(src, dst)

        # New output published first, then replacing the old report fails: the new file is removed.
        with mock.patch("report_output.os.link", replace_fails_for_old), self.assertRaises(ReportOutputError) as caught:
            publish_reports([("json", new, "N"), ("md", old, "O")], replace_existing=True, **self.guard)
        self.assertIn("create-only publication unavailable", str(caught.exception))
        self.assertEqual(old.read_text(encoding="utf-8"), "old")
        self.assertFalse(new.exists())
        self.assertEqual(sorted(p.name for p in self.reports.iterdir()), ["old.json"], "temporary files must be removed")

        # Old report replaced first, then the new destination appears concurrently: the old report is restored.
        def link_collides(src, dst):
            if Path(dst) == new:
                raise FileExistsError(dst)
            return real_link(src, dst)

        with mock.patch("report_output.os.link", link_collides), self.assertRaises(ReportOutputError) as caught:
            publish_reports([("md", old, "O"), ("json", new, "N")], replace_existing=True, **self.guard)
        self.assertIn("appeared during publication", str(caught.exception))
        self.assertEqual(old.read_text(encoding="utf-8"), "old")
        self.assertFalse(new.exists())
        self.assertEqual(sorted(p.name for p in self.reports.iterdir()), ["old.json"])

    def test_unsupported_hardlinks_refuse_without_clobber_fallback(self):
        self.reports.mkdir()
        out = self.reports / "r.json"
        real_replace = os.replace
        def concurrent_replace(src, dst):
            Path(dst).write_text("concurrent evidence", encoding="utf-8")
            return real_replace(src, dst)
        with mock.patch("report_output.os.link", side_effect=OSError("unsupported")), \
             mock.patch("report_output.os.replace", concurrent_replace):
            with self.assertRaises(ReportOutputError):
                publish_reports([("json", out, "report")], **self.guard)
        self.assertFalse(out.exists(), "unsupported create-only publication must refuse")

    def test_rollback_preserves_concurrent_writer_bytes(self):
        self.reports.mkdir()
        first, second = self.reports / "first.json", self.reports / "second.json"
        real_link = os.link
        def late_collision(src, dst):
            if Path(dst) == second:
                first.write_text("concurrent writer", encoding="utf-8")
                raise FileExistsError(dst)
            return real_link(src, dst)
        with mock.patch("report_output.os.link", late_collision), self.assertRaises(ReportOutputError):
            publish_reports([("first", first, "report"), ("second", second, "report")], **self.guard)
        self.assertEqual(first.read_text(encoding="utf-8"), "concurrent writer")

    def test_corrupt_backup_is_refused_before_original_deletion(self):
        self.reports.mkdir()
        target = self.reports / "r.json"
        target.write_text("original", encoding="utf-8")
        real_stage = report_output._stage
        def corrupt_backup(path, data):
            temp = real_stage(path, data)
            if data == b"original":
                temp.write_text("corrupt", encoding="utf-8")
            return temp
        with mock.patch("report_output._stage", corrupt_backup), self.assertRaises(ReportOutputError):
            publish_reports([("json", target, "report")], replace_existing=True, **self.guard)
        self.assertEqual(target.read_text(encoding="utf-8"), "original")

    def test_staged_bytes_are_verified_before_publication(self):
        self.reports.mkdir()
        target = self.reports / "r.json"
        real_stage = report_output._stage
        def corrupt_stage(path, data):
            temp = real_stage(path, data)
            temp.write_text("foreign bytes", encoding="utf-8")
            return temp
        with mock.patch("report_output._stage", corrupt_stage), self.assertRaises(ReportOutputError):
            publish_reports([("json", target, "report")], **self.guard)
        self.assertFalse(target.exists())

    def test_replacement_collision_preserves_creator_and_durable_original(self):
        self.reports.mkdir()
        target = self.reports / "r.json"
        target.write_text("original", encoding="utf-8")
        real_link = os.link
        def concurrent_creator(src, dst):
            if Path(dst) == target:
                target.write_text("concurrent", encoding="utf-8")
            return real_link(src, dst)
        with mock.patch("report_output.os.link", concurrent_creator), self.assertRaises(ReportOutputError) as caught:
            publish_reports([("json", target, "report")], replace_existing=True, **self.guard)
        self.assertEqual(target.read_text(encoding="utf-8"), "concurrent")
        saved = [p for p in self.reports.iterdir() if p != target]
        self.assertEqual(len(saved), 1)
        self.assertEqual(saved[0].read_text(encoding="utf-8"), "original")
        self.assertIn(str(saved[0]), str(caught.exception))

    def test_source_reparse_entry_cannot_hide_hardlink_alias(self):
        external = self.root / "external.json"
        external.write_text("source", encoding="utf-8")
        self.evidence.unlink()
        if not make_symlink(self.evidence, external):
            self.skipTest("symlinks unavailable")
        alias = self.root / "external-alias.json"
        if not make_hardlink(alias, external):
            self.skipTest("hardlinks unavailable")
        with self.assertRaises(ReportOutputError):
            check_destinations([("json", alias, "report")], replace_existing=True, **self.guard)

    def test_unavailable_parent_exclusion_fails_closed(self):
        target = self.reports / "r.json"
        plan = check_destinations([("json", target, "report")], **self.guard)
        with mock.patch("report_output.os.name", "posix"):
            with self.assertRaises(ReportOutputError):
                with report_output._parent_handles(plan, []):
                    self.fail("publication exclusion must be established first")
        self.assertFalse(self.reports.exists())

    def test_unreadable_protected_subtree_is_not_a_no_alias_proof(self):
        nested = self.package / "private"
        nested.mkdir()
        evidence = nested / "capture.json"
        evidence.write_text("evidence", encoding="utf-8")
        alias = self.root / "alias.json"
        if not make_hardlink(alias, evidence):
            self.skipTest("hardlinks unavailable")
        real_scan = os.scandir
        def unreadable(folder):
            if Path(folder) == nested:
                raise PermissionError("unreadable subtree")
            return real_scan(folder)
        with mock.patch("report_output.os.scandir", unreadable):
            with self.assertRaises(ReportOutputError):
                check_destinations([("json", alias, "report")], replace_existing=True, **self.guard)
        self.assertEqual(evidence.read_text(encoding="utf-8"), "evidence")

    def test_concurrent_existing_report_edit_during_staging_is_preserved(self):
        self.reports.mkdir()
        out = self.reports / "existing.json"
        out.write_text("old", encoding="utf-8")
        real_stage = report_output._stage
        def edit_during_stage(path, data):
            result = real_stage(path, data)
            out.write_text("concurrent", encoding="utf-8")
            return result
        with mock.patch("report_output._stage", edit_during_stage):
            with self.assertRaises(ReportOutputError):
                publish_reports([("json", out, "report")], replace_existing=True, **self.guard)
        self.assertEqual(out.read_text(encoding="utf-8"), "concurrent")

    def test_parent_junction_swap_cannot_publish_into_protected_source(self):
        if os.name != "nt":
            self.skipTest("Windows parent handle exclusion")
        self.reports.mkdir()
        parent = self.reports / "destination"
        parent.mkdir()
        moved = self.reports / "moved"
        real_link = os.link
        swapped = []
        def swap_parent(src, dst):
            try:
                parent.rename(moved)
            except OSError:
                pass  # Correct: pinned parent denies rename.
            else:
                if make_junction(parent, self.package):
                    swapped.append(True)
            return real_link(src, dst)
        try:
            with mock.patch("report_output.os.link", swap_parent):
                try:
                    publish_reports([("json", parent / "injected.json", "report")], **self.guard)
                except ReportOutputError:
                    pass
            self.assertFalse((self.package / "injected.json").exists())
            self.assertFalse(moved.exists(), "the directory rename itself must be excluded")
        finally:
            if swapped:
                os.rmdir(parent)

    def test_late_staging_failure_removes_temporaries_and_created_directories(self):
        target = self.reports / "x" / "y" / "r.json"
        with mock.patch("report_output.os.fsync", side_effect=OSError("no space")):
            with self.assertRaises(ReportOutputError):
                publish_reports([("json", target, "{}")], **self.guard)
        self.assertFalse(target.exists())
        self.assertFalse((self.reports / "x" / "y").exists())

    def test_discovered_sources_protect_lane_roots_and_pinned_files_outside_the_package(self):
        beside = self.root / "beside"
        beside.mkdir()
        trainer = beside / "trainer.exe"
        trainer.write_bytes(b"binary")
        lane = beside / "lane-x"
        lane.mkdir()
        fixed.persist(lane / "manifest.json", {"trainer": str(trainer), "panels": {"final": [{"path": str(beside / "case.json")}]}})
        fixed.persist(self.package / "resilient-manifest.json", {"lanes": [{"root": str(lane)}]})
        roots, files = report_output.discover_package_sources(self.package)
        self.assertIn(self.package, roots)
        self.assertIn(lane, roots)
        self.assertIn(trainer, files)
        self.assertIn("inside the source package", self.refused([("json", lane / "r.json", "x")], protected_roots=roots))
        self.assertIn("aliases, source file", self.refused([("json", trainer, "x")], protected_roots=[],
                                                          protected_files=files, replace_existing=True).replace("is, or ", ""))


# ---------------------------------------------------------------- producer-shaped review fixtures
class ProducerShapedReports(TempCase):
    def campaign(self, name="c", **kwargs) -> Path:
        return build_producer_campaign(self.root / name, **kwargs)

    # canonical resilient layout -------------------------------------------------
    def test_canonical_resilient_layout_is_read_by_both_tools_without_mutation(self):
        campaign = self.campaign(lanes=2)
        self.assertTrue((campaign / "resilient-manifest.json").is_file())
        self.assertTrue((campaign / "journal.jsonl").is_file())
        self.assertTrue((campaign / "status.json").is_file(), "the real scheduler publishes status on termination")
        before = snapshot(campaign)
        report = analyzer.analyze_campaign(campaign)
        audit = auditor.audit_package(campaign)
        self.assertEqual(before, snapshot(campaign), "reads must not change bytes, directories or mtimes")
        self.assertTrue(report["trustworthy"], report["issues"])
        self.assertEqual(report["overall_status"], "terminal_verified")
        self.assertEqual(report["lane_groups"]["completed"], [0, 1])
        self.assertTrue(report["inputs"]["manifest_sha256"])
        self.assertEqual(audit["package_type"], "resilient")
        self.assertTrue(audit["analyzable"])
        self.assertIn("resilient-manifest.json", audit["input_hashes"])
        self.assertIn("contract.json", audit["input_hashes"])

    def test_canonical_producer_with_complete_checkpoint_bytes_passes_auditor(self):
        campaign = self.campaign("dense", lanes=1, dense_checkpoints=True)
        before = snapshot(campaign)
        audit = auditor.audit_package(campaign)
        self.assertTrue(audit["audit_passed"], audit["failures"])
        self.assertTrue(audit["launch_authority"]["checkpoint_bytes_complete"])
        self.assertFalse(audit["launch_authority"]["relaunch_permitted"])
        self.assertEqual(before, snapshot(campaign))

    def test_fixed_layout_is_not_mistaken_for_a_resilient_campaign(self):
        paths = _build_fixed_package(self.root / "fixed")
        before = snapshot(paths["pkg"])
        report = analyzer.analyze_campaign(paths["pkg"])
        audit = auditor.audit_package(paths["pkg"])
        self.assertEqual(before, snapshot(paths["pkg"]))
        self.assertFalse(report["trustworthy"])
        self.assertEqual(report["overall_status"], "refused_corrupt_or_incomplete_authority")
        self.assertIn("manifest_missing", report["issues"])
        self.assertEqual(audit["package_type"], "fixed")
        self.assertTrue(audit["audit_passed"], audit["failures"])

    def test_unused_reserve_lane_is_separated_from_completed_lanes(self):
        campaign = self.campaign(lanes=3, slots=2, iterations=50, cutoff_after_ticks=2)
        report = analyzer.analyze_campaign(campaign)
        self.assertTrue(report["trustworthy"], report["issues"])
        self.assertEqual(report["lane_groups"]["completed"], [0, 1])
        self.assertEqual(report["lane_groups"]["unused_reserves"], [2])
        self.assertEqual(report["lanes"][2]["finals"]["status"], "not_run")
        self.assertFalse(report["pooling_allowed"])
        audit = auditor.audit_package(campaign)
        self.assertEqual(audit["lanes"][2]["stage"], "unused")
        self.assertIsNone(audit["lanes"][2]["run"])

    def test_retired_lane_and_activated_reserve_keep_their_own_groups(self):
        campaign = self.campaign(lanes=2, hang_first=True)
        report = analyzer.analyze_campaign(campaign)
        self.assertEqual(report["lane_groups"]["retired_or_failed"], [0])
        self.assertEqual(report["lane_groups"]["completed"], [1])
        self.assertGreater(report["reconciliation"]["charged_training_episodes"],
                           report["reconciliation"]["committed_episodes"] - 1,
                           "charged but uncommitted work stays charged")

    # malformed authority ---------------------------------------------------------
    def test_malformed_manifest_and_torn_journal_are_refused_by_both_tools(self):
        for damage in ("manifest", "journal"):
            with self.subTest(damage=damage):
                campaign = self.campaign(damage, lanes=1)
                if damage == "manifest":
                    (campaign / "resilient-manifest.json").write_bytes(b'{"format": "ach-resil')
                else:
                    path = campaign / "journal.jsonl"
                    path.write_bytes(path.read_bytes() + b'{"sequence": 99, "torn": tru')
                before = snapshot(campaign)
                report = analyzer.analyze_campaign(campaign)
                audit = auditor.audit_package(campaign)
                self.assertEqual(before, snapshot(campaign), "a torn journal is reported, never repaired")
                self.assertFalse(report["trustworthy"])
                self.assertEqual(report["overall_status"], "refused_corrupt_or_incomplete_authority")
                self.assertFalse(audit["audit_passed"])
                self.assertFalse(audit["resumable"])

    def test_generic_manifest_name_never_substitutes_for_the_resilient_manifest(self):
        campaign = self.campaign(lanes=1)
        (campaign / "resilient-manifest.json").rename(campaign / "manifest.json")
        report = analyzer.analyze_campaign(campaign)
        self.assertFalse(report["trustworthy"])
        self.assertIn("manifest_missing", report["issues"])

    # status / journal disagreement ------------------------------------------------
    def test_status_disagreeing_with_the_journal_cannot_verify(self):
        for key, value, issue in (("charged_attempts", 999, "status_vs_journal_charged_attempts_mismatch"),
                                  ("charged_episodes", 1, "status_vs_journal_charged_episodes_mismatch"),
                                  ("terminal", False, "status_vs_journal_terminal_mismatch")):
            with self.subTest(key=key):
                campaign = self.campaign(f"s-{key}", lanes=1)
                status = json.loads((campaign / "status.json").read_bytes())
                status[key] = value
                fixed.persist(campaign / "status.json", status)
                report = analyzer.analyze_campaign(campaign)
                self.assertFalse(report["trustworthy"])
                self.assertIn(issue, report["issues"])
                self.assertEqual(report["overall_status"], "refused_corrupt_or_incomplete_authority")

    # missing raw evidence ---------------------------------------------------------
    def test_journal_rows_without_raw_final_evidence_are_refused_not_accepted_or_imputed(self):
        for scope in ("one", "all"):
            with self.subTest(scope=scope):
                campaign = self.campaign(f"raw-{scope}", lanes=1)
                results = sorted((campaign / "lanes" / "lane-00" / "final").glob("*-result"))
                for victim in results[:1] if scope == "one" else results:
                    for child in victim.iterdir():
                        child.unlink()
                    victim.rmdir()
                report = analyzer.analyze_campaign(campaign)
                finals = report["lanes"][0]["finals"]
                self.assertEqual(finals["status"], "refused")
                self.assertFalse(finals["trustworthy"])
                self.assertEqual(finals["complete_pairs"], 0)
                self.assertTrue(any(r.startswith("unverified_raw_evidence:") for r in finals["reasons"]))
                self.assertEqual(sum(r.startswith("unverified_raw_evidence:") for r in finals["reasons"]),
                                 1 if scope == "one" else 2)
                self.assertFalse(report["trustworthy"])

    def test_complete_raw_evidence_records_a_hash_for_every_final_result(self):
        campaign = self.campaign(lanes=1)
        finals = analyzer.analyze_campaign(campaign)["lanes"][0]["finals"]
        self.assertEqual(finals["status"], "complete")
        self.assertEqual(len(finals["result_sha256s"]), 2)

    def test_missing_checkpoint_bytes_fail_the_audit_and_stay_unresumable(self):
        campaign = self.campaign(lanes=1)
        (campaign / "lanes" / "lane-00" / "learning-000" / "checkpoint.json").unlink()
        audit = auditor.audit_package(campaign)
        self.assertFalse(audit["audit_passed"])
        self.assertFalse(audit["resumable"])
        self.assertFalse(audit["launch_authority"]["checkpoint_bytes_complete"])

    # complete bytes versus permission --------------------------------------------
    def test_complete_checkpoint_bytes_never_grant_relaunch_permission(self):
        paths = _build_fixed_package(self.root / "fixed")
        audit = auditor.audit_package(paths["pkg"])
        self.assertTrue(audit["resumable"])
        self.assertTrue(audit["launch_authority"]["checkpoint_bytes_complete"])
        self.assertFalse(audit["launch_authority"]["relaunch_permitted"])
        self.assertIn("never", audit["launch_authority"]["note"])
        rc, out, _ = run_cli(auditor.main, [str(paths["pkg"]), "--format", "markdown"])
        self.assertEqual(rc, 0)
        self.assertIn("Relaunch permitted:** `False`", out)

    def test_terminal_campaign_report_is_not_a_launch_authority(self):
        campaign = self.campaign(lanes=1)
        report = analyzer.analyze_campaign(campaign)
        self.assertTrue(report["terminal"])
        self.assertFalse(report["launch_authority"]["relaunch_permitted"])
        self.assertIsNone(report["launch_authority"]["checkpoint_bytes_complete"], "not assessed by the analyzer")
        self.assertFalse(report["promotion"])
        audit = auditor.audit_package(campaign)
        self.assertFalse(audit["launch_authority"]["relaunch_permitted"])
        self.assertIn("Relaunch", analyzer.format_markdown(report))

    def test_fake_native_actors_are_not_dense_policies_so_the_audit_refuses_them(self):
        """The fake boundary writes one-parameter toy actors; the auditor must say so, not pass them."""
        campaign = self.campaign(lanes=1)
        audit = auditor.audit_package(campaign)
        self.assertFalse(audit["audit_passed"])
        self.assertTrue(audit["failures"])
        self.assertTrue(all(any(token in item for token in (
            "invalid_action_names", "invalid_hidden", "invalid_input_names", "missing_feature_schema",
            "parameters_not_list", "unsupported_schema_version")) for item in audit["failures"]), audit["failures"])
        self.assertFalse(audit["launch_authority"]["checkpoint_bytes_complete"])


# ---------------------------------------------------------------- command-line output refusal
class CommandLineOutputRefusal(TempCase):
    def sources_of(self, campaign: Path) -> list[Path]:
        return [campaign / "journal.jsonl", campaign / "resilient-manifest.json", campaign / "status.json",
                campaign / "contract.json", campaign / "lanes" / "lane-00" / "final" / "winner.json",
                campaign / "lanes" / "lane-00" / "learning-000" / "checkpoint.json",
                campaign / "lanes" / "lane-00" / "manifest.json"]

    def test_analyzer_refuses_every_source_evidence_destination_without_writing(self):
        campaign = build_producer_campaign(self.root / "c")
        for flag in ("--json-out", "--markdown-out"):
            for source in self.sources_of(campaign):
                with self.subTest(flag=flag, source=source.name):
                    before = snapshot(self.root)
                    rc, out, err = run_cli(analyzer.main, [str(campaign), flag, str(source), "--replace-existing"])
                    self.assertEqual(rc, 2)
                    self.assertEqual(out, "", "nothing may be printed as if the report was delivered")
                    self.assertIn("refused", err)
                    self.assertEqual(before, snapshot(self.root))

    def test_auditor_refuses_every_source_evidence_destination_without_writing(self):
        campaign = build_producer_campaign(self.root / "c")
        fixed_pkg = _build_fixed_package(self.root / "f")
        targets = [(campaign, s) for s in self.sources_of(campaign)] + [
            (fixed_pkg["pkg"], p) for p in (fixed_pkg["ckpt"], fixed_pkg["winner"], fixed_pkg["pkg"] / "manifest.json",
                                           fixed_pkg["trainer"], fixed_pkg["pkg"] / "ledger.jsonl")]
        for package, source in targets:
            for flag in ("--json-out", "--markdown-out"):
                with self.subTest(package=package.name, flag=flag, source=source.name):
                    before = snapshot(self.root)
                    rc, out, err = run_cli(auditor.main, [str(package), flag, str(source), "--replace-existing"])
                    self.assertEqual((rc, out), (2, ""))
                    self.assertIn("refused", err)
                    self.assertEqual(before, snapshot(self.root))

    def test_new_output_inside_the_package_is_refused_too(self):
        campaign = build_producer_campaign(self.root / "c")
        for main in (analyzer.main, auditor.main):
            before = snapshot(self.root)
            rc, _, err = run_cli(main, [str(campaign), "--json-out", str(campaign / "review" / "report.json")])
            self.assertEqual(rc, 2)
            self.assertIn("inside the source package", err)
            self.assertEqual(before, snapshot(self.root))

    def test_json_markdown_collision_and_one_bad_destination_write_nothing(self):
        campaign = build_producer_campaign(self.root / "c")
        reports = self.root / "reports"
        for main in (analyzer.main, auditor.main):
            same = reports / "both.out"
            rc, _, err = run_cli(main, [str(campaign), "--json-out", str(same), "--markdown-out", str(same)])
            self.assertEqual(rc, 2)
            self.assertIn("same destination", err)
            rc, _, _ = run_cli(main, [str(campaign), "--json-out", str(reports / "ok.json"),
                                      "--markdown-out", str(campaign / "status.json"), "--replace-existing"])
            self.assertEqual(rc, 2)
            self.assertFalse(reports.exists(), "the valid JSON destination must not be created or its directory made")

    def test_existing_unrelated_report_survives_unless_replacement_is_explicit(self):
        campaign = build_producer_campaign(self.root / "c")
        for main, name in ((analyzer.main, "analysis.json"), (auditor.main, "audit.json")):
            report = self.root / "reports" / name
            report.parent.mkdir(exist_ok=True)
            report.write_text("someone else's report", encoding="utf-8")
            rc, _, err = run_cli(main, [str(campaign), "--json-out", str(report)])
            self.assertEqual(rc, 2)
            self.assertIn("already exists", err)
            self.assertEqual(report.read_text(encoding="utf-8"), "someone else's report")
            rc, _, _ = run_cli(main, [str(campaign), "--json-out", str(report), "--replace-existing"])
            self.assertIn(rc, (0, 1))
            self.assertIn('"schema"', report.read_text(encoding="utf-8"))

    def test_good_outputs_are_complete_and_leave_no_temporaries(self):
        campaign = build_producer_campaign(self.root / "c")
        before = snapshot(campaign)
        out = self.root / "reports"
        rc, stdout, _ = run_cli(analyzer.main, [str(campaign), "--format", "both", "--json-out", str(out / "a.json"),
                                                "--markdown-out", str(out / "a.md")])
        self.assertEqual(rc, 0)
        self.assertEqual(json.loads((out / "a.json").read_text(encoding="utf-8"))["overall_status"], "terminal_verified")
        self.assertIn("Resilient Campaign Analysis", (out / "a.md").read_text(encoding="utf-8"))
        self.assertIn('"schema"', stdout)
        self.assertEqual(sorted(p.name for p in out.iterdir()), ["a.json", "a.md"])
        self.assertEqual(before, snapshot(campaign))

    def test_alias_destinations_are_refused_from_the_command_line(self):
        campaign = build_producer_campaign(self.root / "c")
        winner = campaign / "lanes" / "lane-00" / "final" / "winner.json"
        original = winner.read_bytes()
        hard, soft = self.root / "hard.json", self.root / "soft.json"
        made = {"hard": make_hardlink(hard, winner), "soft": make_symlink(soft, winner)}
        if not any(made.values()):
            self.skipTest("neither hard links nor symlinks can be created here")
        for main in (analyzer.main, auditor.main):
            for key, alias in (("hard", hard), ("soft", soft)):
                if not made[key]:
                    continue
                with self.subTest(main=main.__module__, alias=key):
                    rc, out, err = run_cli(main, [str(campaign), "--json-out", str(alias), "--replace-existing"])
                    self.assertEqual((rc, out), (2, ""))
                    self.assertEqual(winner.read_bytes(), original)

    def test_scout_out_cannot_replace_or_alias_its_input_and_preserves_other_reports(self):
        units = [scout_fixtures.unit("s1", "synth_scout", 0, 0)]
        frames = [scout_fixtures.frame(0, units, [scout_fixtures.contact("e", 100, 0)]),
                  scout_fixtures.frame(30, units, [scout_fixtures.contact("e", 100, 0)])]
        spec = {"capture": {"frames": frames}, "side": 0, "catalog": scout_fixtures.catalog(), "scouts": ["s1"]}
        source = self.root / "capture-spec.json"
        source.write_text(json.dumps(spec), encoding="utf-8")
        original = source.read_bytes()

        rc, _, err = run_cli(scout.main, ["--input", str(source), "--out", str(source)])
        self.assertEqual(rc, 2)
        self.assertIn("source file", err)
        rc, _, _ = run_cli(scout.main, ["--input", str(source), "--out", str(source), "--replace-existing"])
        self.assertEqual(rc, 2)
        self.assertEqual(source.read_bytes(), original)
        alias = self.root / "alias.json"
        if make_hardlink(alias, source):
            rc, _, err = run_cli(scout.main, ["--input", str(source), "--out", str(alias), "--replace-existing"])
            self.assertEqual(rc, 2)
            self.assertEqual(source.read_bytes(), original)
        link = self.root / "link.json"
        if make_symlink(link, source):
            rc, _, _ = run_cli(scout.main, ["--input", str(source), "--out", str(link), "--replace-existing"])
            self.assertEqual(rc, 2)
            self.assertEqual(source.read_bytes(), original)

        unrelated = self.root / "other-report.json"
        unrelated.write_text("keep me", encoding="utf-8")
        rc, _, _ = run_cli(scout.main, ["--input", str(source), "--out", str(unrelated)])
        self.assertEqual(rc, 2)
        self.assertEqual(unrelated.read_text(encoding="utf-8"), "keep me")
        fresh = self.root / "new" / "report.json"
        self.assertEqual(run_cli(scout.main, ["--input", str(source), "--out", str(fresh)])[0], 0)
        self.assertEqual(json.loads(fresh.read_text(encoding="utf-8"))["schema"], scout.SCHEMA)
        self.assertEqual(run_cli(scout.main, ["--input", str(source), "--out", str(fresh), "--replace-existing"])[0], 0)
        self.assertEqual(source.read_bytes(), original)


if __name__ == "__main__":
    unittest.main()
