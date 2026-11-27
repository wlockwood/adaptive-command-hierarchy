import json
from pathlib import Path
import tempfile
import unittest

from tools import ach_squad_grounding as grounding
from tools.ach_hierarchical_grounding import sha256


class SquadPanelReservationTests(unittest.TestCase):
    def test_existing_geometry_or_seed_cannot_be_qualified_under_new_bytes(self):
        with tempfile.TemporaryDirectory() as scratch:
            root = Path(scratch)
            ledger = root / "active.grounding-panels.json"
            ledger.write_text("[]", encoding="utf-8")
            manifest = root / "panel.json"
            previous = [{"maps": ["old-map"], "geometries": ["old-shape"], "seeds": [47]}]
            ledger.write_text(json.dumps(previous), encoding="utf-8")
            for geometry, seed in [("old-shape", 72), ("different-shape", 47)]:
                panel = {"exposure_ledger_sha256": sha256(ledger), "cases": [
                    {"map_sha256": "new-map", "map_geometry_sha256": geometry, "seeds": [seed]},
                ]}
                manifest.write_text(json.dumps(panel), encoding="utf-8")
                with self.assertRaisesRegex(ValueError, "previously exposed"):
                    grounding.reserve_panel(ledger, manifest, panel, root)
                self.assertEqual(json.loads(ledger.read_bytes()), previous)

    def test_fresh_inputs_are_recorded_and_a_changed_ledger_refuses_the_old_lock(self):
        with tempfile.TemporaryDirectory() as scratch:
            root = Path(scratch)
            ledger = root / "active.grounding-panels.json"
            ledger.write_text("[]", encoding="utf-8")
            manifest = root / "panel.json"
            panel = {"exposure_ledger_sha256": sha256(ledger), "cases": [
                {"map_sha256": "fresh-map", "map_geometry_sha256": "fresh-shape", "seeds": [72, 73]},
            ]}
            manifest.write_text(json.dumps(panel), encoding="utf-8")
            reservation = grounding.reserve_panel(ledger, manifest, panel, root)
            self.assertEqual(json.loads(ledger.read_bytes()), [reservation])
            self.assertEqual(reservation["panel_sha256"], sha256(manifest))
            self.assertEqual(reservation["seeds"], [72, 73])
            with self.assertRaisesRegex(ValueError, "changed after authoring"):
                grounding.reserve_panel(ledger, manifest, panel, root)

    def test_publication_requires_passing_evidence_for_the_exact_actor_and_panel(self):
        with tempfile.TemporaryDirectory() as scratch:
            root = Path(scratch)
            pointer, manifest, actor, parent, fit, report = [
                root / name for name in ("pointer.json", "panel.json", "actor.json",
                                         "parent.json", "fit.json", "report.json")
            ]
            for path in (manifest, fit, parent):
                path.write_text("{}", encoding="utf-8")
            actor.write_text('{"feature_schema":"ach-squad-policy-v1"}', encoding="utf-8")
            model_digest = sha256(actor)
            reservation = {"panel_sha256": sha256(manifest)}
            receipt = {
                "panel_sha256": sha256(manifest), "squad_sha256": model_digest,
                "platoon_sha256": sha256(parent),
                "grounding": {"schema": "ach-squad-native-grounding-v1", "passed": False},
            }

            def publish():
                report.write_text(json.dumps(receipt), encoding="utf-8")
                grounding.publish_first(pointer, manifest, reservation, actor, parent, fit, report,
                                        "binary-sha")

            with self.assertRaisesRegex(ValueError, "passing native evidence"):
                publish()
            receipt["grounding"]["passed"] = True
            receipt["squad_sha256"] = "unmatched"
            with self.assertRaisesRegex(ValueError, "passing native evidence"):
                publish()
            self.assertFalse(pointer.exists())
            receipt["squad_sha256"] = model_digest
            publish()
            pinned = json.loads(pointer.read_bytes())
            self.assertEqual(sha256(root / pinned["actor"]), model_digest)
            self.assertEqual(pinned["grounding_sha256"], sha256(report))
            with self.assertRaisesRegex(ValueError, "published during qualification"):
                publish()
