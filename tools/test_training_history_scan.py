"""ACH-1176: bounded, observable managed-history accounting. Pure temp-directory tests; no native process."""
import os
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

import training_history as h
import training_retention as r


def tree(base, dirs=6, files=5, depth=5):
    root = Path(base) / 'run'
    for d in range(dirs):
        folder = root.joinpath(*[f'level{i}' for i in range(depth)], f'job{d}')
        folder.mkdir(parents=True)
        for f in range(files):
            (folder / f'file{f}.json').write_text('x' * (f + 1))
    (root / 'controller.lock').write_text('x')
    return root


def reference_rows(root):
    """The pre-ACH-1176 semantics: every file re-validated through all of its ancestors."""
    rows = []
    for base, dirs, names in os.walk(root, followlinks=False):
        for name in dirs:
            h._safe(root, Path(base) / name)
            if name.lower() in ('target', '.git'):
                raise ValueError('Cargo target or version-control subtree is protected')
        for name in names:
            path = h._safe(root, Path(base) / name)
            if name == 'controller.lock':
                continue
            info = path.stat()
            rows.append({'path': path.relative_to(root).as_posix(), 'size': info.st_size, 'mtime_ns': info.st_mtime_ns})
    return sorted(rows, key=lambda row: row['path'])


class FileScan(unittest.TestCase):
    def test_rows_are_identical_to_the_per_file_ancestor_validation(self):
        with tempfile.TemporaryDirectory() as base:
            root = tree(base)
            self.assertEqual(h._files(root), reference_rows(root))
            self.assertEqual(len(h._files(root)), 30)

    def test_reparse_checks_scale_with_entries_not_with_entries_times_depth(self):
        with tempfile.TemporaryDirectory() as base:
            root = tree(base, dirs=12, files=10, depth=8)
            calls = []
            real = r._is_reparse

            def counting(path):
                calls.append(path)
                return real(path)
            with patch.object(r, '_is_reparse', counting):
                rows = h._files(root)
            entries = len(rows) + sum(1 for p in root.rglob('*') if p.is_dir())
            self.assertEqual(len(rows), 120)
            # Old behavior was roughly files * (depth + 3) lstat calls for ancestors alone.
            self.assertLess(len(calls), entries * 3, (len(calls), entries))

    def test_reparse_file_and_reparse_directory_are_still_refused(self):
        with tempfile.TemporaryDirectory() as base:
            root = tree(base)
            victim_file = next(root.rglob('file2.json'))
            with patch.object(r, '_is_reparse', side_effect=lambda p: p == victim_file):
                with self.assertRaisesRegex(ValueError, 'reparse'):
                    h._files(root)
            victim_dir = next(p for p in root.rglob('job3'))
            with patch.object(r, '_is_reparse', side_effect=lambda p: p == victim_dir):
                with self.assertRaisesRegex(ValueError, 'reparse'):
                    h._files(root)

    def test_reparse_root_ancestor_is_still_refused(self):
        with tempfile.TemporaryDirectory() as base:
            root = tree(base)
            with patch.object(r, '_is_reparse', side_effect=lambda p: p == root.parent):
                with self.assertRaisesRegex(ValueError, 'reparse'):
                    h._files(root)

    def test_cargo_target_and_version_control_subtrees_are_still_protected(self):
        for name in ('target', '.git', 'Target'):
            with tempfile.TemporaryDirectory() as base:
                root = tree(base)
                (root / 'level0' / name).mkdir()
                with self.assertRaisesRegex(ValueError, 'protected'):
                    h._files(root)

    def test_controller_lock_is_ignored_and_sizes_are_exact(self):
        with tempfile.TemporaryDirectory() as base:
            root = tree(base, dirs=1, files=3, depth=1)
            rows = h._files(root)
            self.assertEqual(sorted(row['size'] for row in rows), [1, 2, 3])
            self.assertFalse([row for row in rows if row['path'].endswith('controller.lock')])


@unittest.skipUnless(os.name == 'nt', 'Windows path-spelling rules')
class WindowsSpelling(unittest.TestCase):
    """Root review of ACH-1176: the faster scan must keep refusing ambiguous Windows spellings."""

    def test_trailing_dot_alias_is_refused_instead_of_double_counted(self):
        with tempfile.TemporaryDirectory() as base:
            root = tree(base, dirs=1, files=1, depth=1)
            folder = next(root.rglob('job0'))
            (folder / 'same').write_text('x')
            slash = chr(92)
            extended = slash * 2 + '?' + slash + str(folder) + slash + 'same.'
            try:
                with open(extended, 'w') as stream:
                    stream.write('x' * 21)
            except OSError:
                self.skipTest('filesystem cannot create a trailing-dot name')
            try:
                with self.assertRaisesRegex(ValueError, 'ambiguous Windows path component'):
                    h._files(root)
            finally:
                os.remove(extended)

    def test_each_refusal_class_is_kept_for_directory_and_file_names(self):
        for name, pattern in (('same.', 'ambiguous'), ('same ', 'ambiguous'), ('con', 'reserved'),
                              ('NUL.txt', 'reserved'), ('stream:ads', 'alternate data stream')):
            for kind in ('dir', 'file'):
                dirs, files = ([name], []) if kind == 'dir' else ([], [name])
                with tempfile.TemporaryDirectory() as base:
                    root = tree(base, dirs=1, files=1, depth=1)
                    with patch.object(h.os, 'walk', return_value=[(str(root), dirs, files)]):
                        with self.assertRaisesRegex(ValueError, pattern, msg=(name, kind)):
                            h._files(root)

    def test_ordinary_names_with_inner_dots_and_spaces_are_accepted(self):
        with tempfile.TemporaryDirectory() as base:
            root = tree(base, dirs=1, files=1, depth=1)
            (root / 'a.b c.json').write_text('xy')
            rows = {row['path']: row['size'] for row in h._files(root)}
            self.assertEqual(rows['a.b c.json'], 2)


class Progress(unittest.TestCase):
    def test_compaction_reports_phases_and_default_is_silent(self):
        with tempfile.TemporaryDirectory() as base:
            runs = Path(base) / 'runs'
            runs.mkdir()
            history = Path(base) / 'history'
            history.mkdir()
            events = []
            quiet = h.compact_managed_sessions(runs, history)
            loud = h.compact_managed_sessions(runs, history, progress=events.append)
            self.assertEqual(quiet, loud)
            phases = [event['phase'] for event in events]
            self.assertEqual(phases[0], 'start')
            self.assertEqual(phases[-1], 'done')
            self.assertIn('account_history', phases)

    def test_a_failing_progress_callback_never_changes_maintenance(self):
        with tempfile.TemporaryDirectory() as base:
            runs = Path(base) / 'runs'
            runs.mkdir()
            history = Path(base) / 'history'
            history.mkdir()

            def broken(event):
                raise OSError('closed pipe')
            self.assertEqual(h.compact_managed_sessions(runs, history, progress=broken),
                             h.compact_managed_sessions(runs, history))


if __name__ == '__main__':
    unittest.main()
