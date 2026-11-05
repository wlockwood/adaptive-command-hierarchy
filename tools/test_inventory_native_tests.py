"""ACH-1186: the static native-test scanner classifies by source text only, and never runs anything."""
from pathlib import Path
import tempfile
import unittest

import inventory_native_tests as inv

SOURCE = '''
// register_native_call("A", "in a comment", 1, "x");
fn helper_world() { let w = World::new(1); w.step(); }
fn helper_pure() -> u32 { 1 + 1 }
#[test]
fn pure_case() { assert_eq!(helper_pure(), 2); let s = "World::new in a string"; }
#[test]
fn world_through_a_helper() { helper_world(); }
#[test]
fn spends_the_fixed_ledger() { ach_minibar::opening::register_native_call("A", "c", 5, "e").unwrap(); }
#[test]
#[ignore = "explicit"]
fn ignored_native() { ach_minibar::opening::register_native_call("A", "c", 5, "e").unwrap(); }
#[test]
fn manifest_in_a_temp_dir() { register_manifest_call(&temp.join("m.json"), "A", "c", 1, false).unwrap(); }
#[test]
fn manifest_in_the_checkout() {
    let m = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../runs/x/m.json");
    register_manifest_call(&m, "A", "c", 1, false).unwrap();
}
'''


class Scanner(unittest.TestCase):
    def classify(self):
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / "t.rs"
            path.write_text(SOURCE, encoding="utf-8")
            return {t["test"]: t for t in inv.classify_file(path)}

    def test_kinds_follow_the_body_and_same_file_helpers_not_comments_or_strings(self):
        found = self.classify()
        self.assertEqual({k: v["kind"] for k, v in found.items()}, {
            "pure_case": "pure", "world_through_a_helper": "unregistered_world",
            "spends_the_fixed_ledger": "registered_legacy_ledger", "ignored_native": "registered_legacy_ledger",
            "manifest_in_a_temp_dir": "pure", "manifest_in_the_checkout": "registered_legacy_ledger"})

    def test_ignored_tests_do_not_run_by_default_and_others_do(self):
        found = self.classify()
        self.assertFalse(found["ignored_native"]["runs_by_default"])
        self.assertTrue(found["spends_the_fixed_ledger"]["runs_by_default"])
        self.assertTrue(found["world_through_a_helper"]["runs_by_default"])
        self.assertFalse(found["pure_case"]["runs_by_default"])

    def test_the_repository_has_no_default_test_that_spends_a_fixed_ledger(self):
        root = Path(__file__).resolve().parents[1]
        report = inv.inventory(root)
        self.assertEqual(report["default_run_by_kind"]["registered_legacy_ledger"], 0,
                         [(r["file"], t["test"]) for r in report["files"] for t in r["tests"]
                          if t["kind"] == "registered_legacy_ledger" and t["runs_by_default"]])

    def test_the_scanner_executes_nothing(self):
        source = Path(inv.__file__).read_text(encoding="utf-8")
        for forbidden in ("subprocess", "os.system", "Popen"):
            self.assertNotIn(forbidden, source)


if __name__ == "__main__":
    unittest.main()
