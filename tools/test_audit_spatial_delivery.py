import copy
import json
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest

from audit_spatial_delivery import audit


def position(x, z=0):
    return {"x": x, "z": z}


def fixture():
    leases = [{"unit": unit, "owner": unit + 100, "epoch": 1} for unit in (1, 2, 3, 4)]

    def observation(tick, member, x):
        return {"tick": tick, "member": leases[member - 1], "member_position": position(x),
                "source_position": position(0)}

    proof = {"recipient": 5, "rendezvous": position(2),
             "qualification": observation(0, 2, 2),
             "confirmation": [observation(2, 2, 2), observation(17, 3, 1)]}
    records = [{"header": {"schema": 1, "config": {"allocation": "reserve_by_delivery_spatial_v2"}}}]
    decisions = []
    for tick in range(19):
        x2, x3 = ((2, -2) if tick < 10 else (2, 1))
        profile = {"role": "combat", "damage": 1,
                   "combat": {"radius": 1, "nominal_dps": 1, "ground_movement": True}}
        units = [{"id": unit, "position": position(x), "health": 1,
                  "definition": "bot", "active": True, "role": "combat"}
                 for unit, x in ((1, 0), (2, x2), (3, x3), (4, 0))]
        snapshot = {"tick": tick, "side": 0, "units": units, "profiles": {"bot": profile}}
        anchor = copy.deepcopy(proof)
        if tick < 17:
            anchor["confirmation"] = None
        episode = {**leases[0], "spatial_anchor": anchor, "transferred_at": 0,
                   "reset_ready_at": 1 if tick >= 1 else None, "reset_ready": tick >= 1,
                   "stopped": tick >= 2, "outcome": "joined" if tick >= 17 else "open",
                   "joined_at": 17 if tick >= 17 else None}
        decision = {"tick": tick, "side": 0,
                    "reserve_delivery": {"tick": tick, "gated_units": [1, 4] if tick <= 17 else [4],
                                         "episodes": [episode]},
                    "assignments": [{"unit": r["unit"], "platoon": 5} for r in leases]}
        records.append({"input": {"sequence": tick + 1, "snapshot": snapshot,
                                  "final_observation": tick == 18}})
        records.append({"output": {"sequence": tick + 1, "step": {"decision": decision}}})
        decisions.append({"tick": tick, "side": 0, "team": decision, "ownership": copy.deepcopy(leases)})
    return records + ["complete"], decisions


def run(records, decisions):
    with TemporaryDirectory() as path:
        trace = Path(path) / "trace.jsonl"
        native = Path(path) / "decisions.jsonl"
        for destination, rows in ((trace, records), (native, decisions)):
            destination.write_text("".join(json.dumps(row) + "\n" for row in rows), encoding="utf-8")
        return audit(trace, native, 0, 18)


class SpatialAnchorAuditTests(unittest.TestCase):
    def test_current_members_and_exact_tie(self):
        self.assertEqual(run(*fixture()), {"actor_frames": 19, "qualified_anchors": 1,
                                         "joined_episodes": 1, "confirmation_anchors": 2})

    def test_wrong_live_lease_refused(self):
        records, decisions = fixture()
        decisions[2]["ownership"][1]["epoch"] = 2
        with self.assertRaisesRegex(ValueError, "nearest member under its exact lease"):
            run(records, decisions)

    def test_non_nearest_member_refused(self):
        records, decisions = fixture()
        units = records[1 + 2 * 17]["input"]["snapshot"]["units"]
        units[1]["position"] = position(0.5)
        with self.assertRaisesRegex(ValueError, "nearest member"):
            run(records, decisions)

    def test_selected_member_without_ground_authority_refused(self):
        records, decisions = fixture()
        snapshot = records[1 + 2 * 2]["input"]["snapshot"]
        snapshot["profiles"]["air"] = copy.deepcopy(snapshot["profiles"]["bot"])
        snapshot["profiles"]["air"]["combat"]["ground_movement"] = False
        snapshot["units"][1]["definition"] = "air"
        with self.assertRaisesRegex(ValueError, "nearest member"):
            run(records, decisions)

    def test_outside_in_between_the_two_claims_refused(self):
        records, decisions = fixture()
        units = records[1 + 2 * 14]["input"]["snapshot"]["units"]
        units[1]["position"] = position(150)
        units[2]["position"] = position(155)
        with self.assertRaisesRegex(ValueError, "outside the Join circle at 14"):
            run(records, decisions)

    def test_mismatched_decision_refused(self):
        records, decisions = fixture()
        decisions[17]["team"] = {}
        with self.assertRaisesRegex(ValueError, "Core/native decision mismatch"):
            run(records, decisions)

    def test_changed_claim_refused(self):
        records, decisions = fixture()
        decisions[18]["team"]["reserve_delivery"]["episodes"][0]["spatial_anchor"]["rendezvous"] = position(4)
        with self.assertRaisesRegex(ValueError, "rewritten anchor evidence"):
            run(records, decisions)

    def test_truncated_trace_refused(self):
        records, decisions = fixture()
        with self.assertRaisesRegex(ValueError, "trace is incomplete"):
            run(records[:-1], decisions)


if __name__ == "__main__":
    unittest.main()
