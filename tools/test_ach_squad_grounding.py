import json
from pathlib import Path
import tempfile
import unittest

from tools import ach_squad_grounding as grounding
from tools.ach_hierarchical_grounding import sha256


class SquadPanelReservationTests(unittest.TestCase):
    def test_opening_actor_uses_full_role_fit_gate_at_publication(self):
        for schema in ("ach-squad-policy-v3", "ach-squad-policy-v4", "ach-squad-policy-v5"):
            with self.subTest(schema=schema):
                with tempfile.TemporaryDirectory() as scratch:
                    root = Path(scratch)
                    pointer, manifest, actor, parent, fit, report = [
                        root / name for name in ("pointer.json", "panel.json", "actor.json",
                                                 "parent.json", "fit.json", "report.json")
                    ]
                    parent.write_text("{}", encoding="utf-8")
                    actor.write_text(json.dumps({"feature_schema": schema}), encoding="utf-8")
                    manifest.write_text(json.dumps({
                        "squad_selection_interval": 15, "cases": [{}] * 4,
                    }), encoding="utf-8")
                    training = {"schema": "ach-squad-ppo-v1", "interval": 15,
                                "frozen_platoon_sha256": sha256(parent)}
                    fit.write_text(json.dumps(training), encoding="utf-8")
                    reservation = {"panel_sha256": sha256(manifest)}
                    report.write_text(json.dumps({
                        **reservation, "squad_sha256": sha256(actor), "platoon_sha256": sha256(parent),
                        "grounding": {"schema": "ach-squad-native-grounding-v1",
                                      "passed": True, "cases": [{}] * 8},
                    }), encoding="utf-8")
                    with self.assertRaisesRegex(ValueError, "scoped Squad actor requires a composed fit"):
                        grounding.publish_first(pointer, manifest, reservation, actor, parent, fit,
                                                report, "binary-sha")
                    self.assertFalse(pointer.exists())

    def test_composed_role_fit_requires_both_complete_disjoint_paired_splits(self):
        identity = dict(success=True, actor_completed=True, losses=1, reward=1.0)
        learned = dict(identity, reward=1.1)

        def panel(label, start, count, bank):
            cases = [dict(scenario=f"{label}-{i // 2}", seed=i, identity=identity, learned=learned)
                     for i in range(start, start + count)]
            return {parent: dict(parent=parent, bank_sha256=bank, passed=True, cases=list(cases))
                    for parent in ("frozen", "scripted")}

        training = dict(
            schema="ach-squad-composed-fit-v1", assessed_actor_sha256="actor",
            projection_bank_sha256="assessment-bank", development_bank_sha256="development-view",
            development=panel("dev", 1, 48, "development-view"),
            assessment=panel("assessment", 101, 24, "assessment-bank"),
        )
        grounding.verify_role_qualification_fit(training, "actor")
        with self.assertRaisesRegex(ValueError, "actor and bank provenance"):
            grounding.verify_role_qualification_fit(training, "different-actor")

        changed = dict(training["development"]["scripted"],
                       cases=training["development"]["scripted"]["cases"][:-1])
        with self.assertRaisesRegex(ValueError, "48 matched cases"):
            grounding.verify_role_qualification_fit(dict(training,
                development=dict(training["development"], scripted=changed)), "actor")

        overlap = panel("assessment", 41, 24, "assessment-bank")
        with self.assertRaisesRegex(ValueError, "different scenarios and seeds"):
            grounding.verify_role_qualification_fit(dict(training, assessment=overlap), "actor")

        broken = list(training["assessment"]["scripted"]["cases"])
        broken[0] = dict(broken[0], learned=dict(learned, losses=2))
        with self.assertRaisesRegex(ValueError, "both parent assessments"):
            grounding.verify_role_qualification_fit(dict(training, assessment=dict(training["assessment"],
                scripted=dict(training["assessment"]["scripted"], cases=broken))), "actor")

        v5 = "ach-squad-policy-v5"
        with self.assertRaisesRegex(ValueError, "disjoint seed-transfer"):
            grounding.verify_role_qualification_fit(training, "actor", v5)
        scoped = dict(training, transfer_bank_sha256="transfer-bank",
                      transfer=panel("transfer", 201, 16, "transfer-bank"))
        with self.assertRaisesRegex(ValueError, "pinned native bank paths"):
            grounding.verify_role_qualification_fit(scoped, "actor", v5)
        for split, parent, reward in (("development", "frozen", 1.01), ("transfer", "frozen", 1.05)):
            arm = dict(scoped[split][parent], cases=[
                dict(row, learned=dict(learned, reward=reward)) for row in scoped[split][parent]["cases"]
            ])
            with self.subTest(split=split), self.assertRaisesRegex(ValueError, "meaningful gain and interaction"):
                grounding.verify_role_qualification_fit(dict(scoped, **{
                    split: dict(scoped[split], **{parent: arm}),
                }), "actor", v5)

    def test_role_actor_requires_matched_passing_assessment_from_both_parents(self):
        baseline = dict(success=True, actor_completed=True, losses=2, reward=1.0)
        candidate = dict(baseline, reward=1.1)
        assessment = dict(passed=True, cases=[
            dict(scenario="raid", seed=7, identity=baseline, learned=candidate),
        ])
        training = dict(assessment=assessment)
        with self.assertRaisesRegex(ValueError, "both parent assessments"):
            grounding.verify_role_assessment(training)
        training["scripted_assessment"] = dict(assessment)
        grounding.verify_role_assessment(training)
        training["scripted_assessment"]["cases"] = [
            dict(assessment["cases"][0], learned=dict(candidate, losses=3)),
        ]
        with self.assertRaisesRegex(ValueError, "both parent assessments"):
            grounding.verify_role_assessment(training)

    def test_post_contact_banks_verify_actual_geometry_and_close_contact(self):
        with tempfile.TemporaryDirectory() as scratch:
            root = Path(scratch)

            def save(name, value):
                path = root / name
                path.write_text(json.dumps(value), encoding="utf-8")
                return path

            catalog = save("catalog.json", {"unit_catalog": {"combat": {
                "is_mobile": True, "is_builder": False, "simulation": {"weapons": [{}]},
            }}})
            bank_paths, reports, splits = {}, {}, []
            for label, geometries in (("development", (0,)), ("assessment", (1,)), ("transfer", (2, 3))):
                cases, rows = [], []
                for i in geometries:
                    terrain = save(f"world-{i}.json", {"heights": [i]})
                    separation = 150 if i == 2 else 500
                    spawns = [dict(side=side, definition="combat", position=dict(x=side * separation, z=j * 20))
                              for side in (0, 1) for j in range(4)]
                    scenario = save(f"case-{i}.json", dict(name=f"case-{i}", map_path=terrain.name,
                                     catalog_path=catalog.name, spawns=spawns))
                    seeds = [10 + 2 * i, 11 + 2 * i]
                    cases.append(dict(split="assessment", path=scenario.name, seeds=seeds, sha256=sha256(scenario),
                                      map_sha256=sha256(terrain), catalog_sha256=sha256(catalog)))
                    rows.extend(dict(scenario=f"case-{i}-full-duration", seed=seed) for seed in seeds)
                bank = save(f"{label}.json", dict(cases=cases))
                bank_paths[label] = str(bank)
                reports[label] = dict(frozen=dict(cases=rows))
                splits.append((label, sha256(bank), len(rows)))
            fit = dict(reports, bank_paths=bank_paths)
            grounding.verify_post_contact_banks(fit, splits)

            terrain = save("world-2.json", {"heights": [0]})
            transfer = Path(bank_paths["transfer"])
            data = json.loads(transfer.read_bytes())
            data["cases"][0]["map_sha256"] = sha256(terrain)
            bank = save(transfer.name, data)
            splits[-1] = ("transfer", sha256(bank), 4)
            with self.assertRaisesRegex(ValueError, "disjoint geometry"):
                grounding.verify_post_contact_banks(fit, splits)
    def test_role_fit_binds_distinct_assessments_and_the_selected_development_update(self):
        base = dict(success=True, actor_completed=True, losses=2, reward=1.0)
        gain = dict(base, reward=1.1)
        cases = [dict(scenario="raid", seed=9, identity=base, learned=gain)]
        training = dict(
            assessed_actor_sha256="actor", projection_bank_sha256="bank",
            assessment=dict(passed=True, parent="frozen", bank_sha256="bank", cases=cases),
            scripted_assessment=dict(passed=True, parent="scripted", bank_sha256="bank", cases=cases),
            development_scripted_start=1, selected_update=3,
            initial_development_cases=[["raid", 7, base], ["raid-scripted-platoon", 7, base]],
            updates=[dict(update=3, development_cases=[
                ["raid", 7, gain], ["raid-scripted-platoon", 7, gain],
            ])],
        )
        grounding.verify_role_fit(training, "actor")
        with self.assertRaisesRegex(ValueError, "actor and parent provenance"):
            grounding.verify_role_fit(training, "different-actor")
        with self.assertRaisesRegex(ValueError, "actor and parent provenance"):
            grounding.verify_role_fit(dict(training, scripted_assessment=training["assessment"]), "actor")
        with self.assertRaisesRegex(ValueError, "selected development"):
            grounding.verify_role_fit(dict(training, updates=[]), "actor")
        training["initial_development_cases"][1][1] = 8
        training["updates"][0]["development_cases"][1][1] = 8
        with self.assertRaisesRegex(ValueError, "selected development"):
            grounding.verify_role_fit(training, "actor")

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
