"""ACH-1211: factory-release review view. Pure: a synthetic capture with the real replay layout, and (when present)
the retained ACH-1208 guard-v4 capture read-only. No Cargo, native process, preview, World, simulation or network."""
import copy
import importlib.util
import json
from pathlib import Path
import re
import shutil
import subprocess
import tempfile
import unittest

HERE = Path(__file__).resolve().parent
REPO = HERE.parent
_spec = importlib.util.spec_from_file_location("factory_release_review", HERE / "factory-release-review.py")
review_tool = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(review_tool)
REAL = REPO / "runs" / "ach-1208" / "guard-qualification-v4" / "guard-hold-local-distant" / "result"

NODE_SHIM = r"""
const fs=require("fs");const html=fs.readFileSync(process.argv[2],"utf8");
const data=/<script type="application\/json" id="data">([\s\S]*?)<\/script>/.exec(html)[1];
const script=/<script>\r?\n([\s\S]*?)<\/script>/.exec(html)[1];
class N{constructor(t){this.tagName=t;this.children=[];this.attrs={};this._t="";this.rows=[];this.value="0";this.max="0";this.checked=true}
setAttribute(k,v){this.attrs[k]=String(v)}appendChild(c){this.children.push(c);return c}replaceChildren(){this.children=[];this.rows=[]}
insertRow(){const r=new N("tr");this.rows.push(r);return r}insertCell(){const c=new N("td");this.children.push(c);return c}
set textContent(v){this._t=String(v)}get textContent(){return this._t}}
const ids={};const document={getElementById(id){if(id==="data"){const n=new N("s");n._t=data;return n}return ids[id]||(ids[id]=new N(id))},
createElement(t){return new N(t)},createElementNS(a,t){return new N(t)},createTextNode(t){const n=new N("#t");n._t=t;return n}};
new Function("document",script)(document);const sl=ids["slider"];const out=[];
for(let i=0;i<=+sl.max;i++){sl.value=String(i);sl.oninput();out.push(ids["svg"].children.length)}
console.log(JSON.stringify({ticks:out.length,minSvg:Math.min(...out),label:ids["tick"].textContent}));
"""

FACTORY, PAWN, ROCK, FAR = "4294967306", "4294967318", "4294967319", "4294967999"


def unit(uid, definition, x, z=736.0, active=True, heading=0.0, weapon=0.0, role="combat"):
    return {"active": active, "definition": definition, "heading": heading, "health": 370.0, "id": uid, "max_health": 370.0,
            "position": {"x": x, "z": z}, "range": 100.0, "role": role, "shots_fired": [0], "side": 0, "weapon_heading": weapon}


def command(cid, kind, uid, owner="1030", epoch=2, mission=None, **extra):
    return {"command": {"kind": kind, "unit": uid, **extra}, "epoch": epoch, "id": cid, "mission": mission, "owner": owner,
            "valid_until": 6000}


def build_capture(root, ticks=range(2540, 2556), waypoints=None):
    """Synthetic capture with the real replay.json layout. The referee block deliberately disagrees with the actors."""
    root = Path(root)
    result = root / "case" / "result"
    (result / "inputs").mkdir(parents=True)
    (result / "inputs" / "catalog.json").write_text(json.dumps({"unit_catalog": {
        "armpw": {"simulation": {"radius": 11.0}}, "armrock": {"simulation": {"radius": 12.0}},
        "armlab": {"simulation": {"radius": 42.0}}}}), encoding="utf-8")
    (result / "manifest.json").write_text("{}", encoding="utf-8")
    frames, decisions = [], []
    mission = {"id": "1", "revision": 1}
    for tick in ticks:
        units = [unit(FACTORY, "armlab", 1120.0, role="factory"), unit(PAWN, "armpw", 1195.8756103515625, heading=0.25, weapon=1.5),
                 unit(ROCK, "armrock", 1172.8756103515625, active=False, heading=None, weapon=None), unit(FAR, "armpw", 5000.0)]
        frames.append({"tick": tick, "actors": [{"side": 0, "units": units, "contacts": [
            {"id": "77", "definition": "armpw", "position": {"x": 1300.0, "z": 736.0}, "visibility": "radar"}], "resources": {}},
            {"side": 1, "units": [], "contacts": []}],
            "referee": {"units": [unit(PAWN, "armpw", 1.0, z=1.0), unit("88", "armpw", 2.0)]}})
        if tick in (2545, 2550):
            final = command("35", "cancel_orders", PAWN, mission=mission)
            child_only = command("99", "combat_intent", PAWN, destination={"x": 900.0, "z": 736.0}, pursuit=False, target=None)
            detail = {"blocked_units": [int(PAWN)], "stations": [[int(PAWN), {"x": 700.0, "z": 736.0}]],
                      "travel_waypoints": waypoints if waypoints is not None else []}
            decisions.append({"tick": tick, "side": 0, "issued": [final], "deferred": [], "ownership": [
                {"unit": PAWN, "owner": "1030" if tick == 2550 else "3", "epoch": 2 if tick == 2550 else 1}],
                "team": {"platoons": [{"platoon": "1", "decision": {
                    "issued": [final, child_only], "mission": {"id": "1", "revision": 1, "kind": "defend", "target": "5",
                                                              "rally": {"x": 0.0, "z": 0.0}, "region": {"center": {"x": 768.0, "z": 768.0}, "radius": 256.0},
                                                              "success": {"protect_until": {"tick": 6000}}},
                    "events": [{"event": "combat_positioning", "detail": json.dumps(detail), "tier": "unit", "unit": None}]}}]}})
    replay = {"name": "synthetic </script> capture", "seed": "7", "sample_stride": 1, "trace_retention": "quiet", "ticks_per_second": 30,
              "frames": frames, "decisions": decisions, "capture_mode": "live_native_pass", "verified_ticks": 0,
              "opening": {"final_sides": [{"side": 0, "factory_egress": {"corridors": [{
                  "factory": int(FACTORY), "factory_position": {"x": 1120.0, "z": 736.0}, "facing": "east", "radius": 29.5,
                  "release_prefix": [{"x": 1150.0, "z": 736.0}], "release_radius": 13.5, "waypoints": [], "apron": {}}]}}]}}
    (result / "replay.json").write_text(json.dumps(replay), encoding="utf-8")
    (root / "summary.json").write_text(json.dumps({"verdicts": {"case": {"status": "unsuitable", "failures": [],
                                                                          "reasons": ["conditions_not_created:x"]}}}), encoding="utf-8")
    return result


class Selection(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.capture = build_capture(self.tmp.name)

    def review(self, **kwargs):
        kwargs.setdefault("factory", FACTORY)
        return review_tool.build_review(self.capture, 0, kwargs.pop("start", 2540), kwargs.pop("end", 2555), **kwargs)

    def test_a_factory_selects_nearby_own_units_only_and_a_unit_list_overrides(self):
        review = self.review()
        self.assertEqual(review["selection"]["units"], sorted([FACTORY, PAWN, ROCK], key=lambda s: (len(s), s)))
        self.assertNotIn(FAR, review["selection"]["units"])
        explicit = self.review(factory=None, units=[PAWN])
        self.assertEqual(explicit["selection"]["units"], [PAWN])

    def test_the_review_is_bounded_and_refuses_bad_selections(self):
        cases = [dict(start=0, end=5000), dict(start=2555, end=2540), dict(factory="123"), dict(start=1, end=2),
                 dict(factory=None, units=[])]
        for kwargs in cases:
            with self.assertRaises(review_tool.ReviewRefused, msg=str(kwargs)):
                self.review(**kwargs)
        with self.assertRaises(review_tool.ReviewRefused):
            review_tool.build_review(Path(self.tmp.name) / "nowhere", 0, 1, 2, factory=FACTORY)

    def test_recorded_positions_and_the_separate_headings_are_exact_and_missing_ones_stay_missing(self):
        frame = next(f for f in self.review()["frames"] if f["tick"] == 2550)
        pawn = next(u for u in frame["units"] if u["id"] == PAWN)
        rock = next(u for u in frame["units"] if u["id"] == ROCK)
        self.assertEqual(pawn["position"], {"x": 1195.8756103515625, "z": 736.0})
        self.assertEqual((pawn["heading"], pawn["weapon_heading"], pawn["active"]), (0.25, 1.5, True))
        self.assertEqual((rock["active"], rock["heading"], rock["weapon_heading"]), (False, None, None))
        self.assertAlmostEqual(pawn["position"]["x"] - rock["position"]["x"], 23.0)

    def test_the_referee_block_is_never_used_for_tactical_data(self):
        base = self.review()
        replay = json.loads((self.capture / "replay.json").read_text())
        for frame in replay["frames"]:
            frame["referee"] = {"units": [unit(PAWN, "armpw", -999.0, z=-999.0)]}
        (self.capture / "replay.json").write_text(json.dumps(replay), encoding="utf-8")
        changed = self.review()
        for key in ("frames", "decisions", "selection", "source_derived"):
            self.assertEqual(base[key], changed[key], key)
        self.assertNotIn("referee", json.dumps(base["frames"]))

    def test_final_commands_child_only_proposals_and_ownership_are_kept_apart(self):
        decisions = {d["tick"]: d for d in self.review()["decisions"]}
        d = decisions[2550]
        self.assertEqual([(c["id"], c["owner"], c["epoch"], c["command"]["kind"]) for c in d["issued_final"]], [("35", "1030", 2, "cancel_orders")])
        self.assertEqual([c["id"] for c in d["issued_child_proposals_not_final"]], ["99"])
        self.assertEqual(d["blocked_units_recorded"], [PAWN])
        self.assertEqual(d["stations_recorded"], {PAWN: {"x": 700.0, "z": 736.0}})
        self.assertEqual(self.review()["ownership_timeline_tick_owner_epoch"][PAWN], [[2545, "3", 1], [2550, "1030", 2]])
        self.assertEqual(d["missions"][0]["region"], {"center": {"x": 768.0, "z": 768.0}, "radius": 256.0})

    def test_the_ownership_timeline_records_changes_only_not_every_decision(self):
        replay = json.loads((self.capture / "replay.json").read_text())
        for decision in replay["decisions"]:
            decision["ownership"] = [{"unit": PAWN, "owner": "1030", "epoch": 2}]  # unchanged at every recorded decision
        (self.capture / "replay.json").write_text(json.dumps(replay), encoding="utf-8")
        self.assertEqual(self.review()["ownership_timeline_tick_owner_epoch"][PAWN], [[2545, "1030", 2]])

    def test_more_than_the_unit_cap_is_refused_even_when_listed_explicitly(self):
        many = [str(1000 + i) for i in range(review_tool.MAX_UNITS + 1)]
        with self.assertRaises(review_tool.ReviewRefused):
            self.review(factory=None, units=many)
        self.assertEqual(len(self.review(factory=None, units=many[:review_tool.MAX_UNITS])["selection"]["units"]), review_tool.MAX_UNITS)

    def test_a_transit_waypoint_is_shown_only_when_recorded(self):
        self.assertEqual(self.review()["decisions"][0]["recorded_travel_waypoints"], [{"platoon": "1", "travel_waypoints": []}])
        with tempfile.TemporaryDirectory() as tmp:
            capture = build_capture(tmp, waypoints=[{"x": 5.0, "z": 6.0}])
            recorded = review_tool.build_review(capture, 0, 2540, 2555, factory=FACTORY)
            self.assertEqual(recorded["decisions"][0]["recorded_travel_waypoints"][0]["travel_waypoints"], [{"x": 5.0, "z": 6.0}])

    def test_source_derived_overlays_are_labelled_and_the_leash_only_appears_when_stated(self):
        review = self.review()
        derived = review["source_derived"]
        self.assertTrue(derived["body_radii_from_catalog"]["label"].startswith("SOURCE-DERIVED"))
        self.assertEqual(derived["body_radii_from_catalog"]["radii"], {"armlab": 42.0, "armpw": 11.0, "armrock": 12.0})
        self.assertTrue(derived["factory_release_corridor"]["label"].startswith("SOURCE-DERIVED"))
        self.assertEqual(derived["factory_release_corridor"]["corridors"][0]["release_prefix"], [{"x": 1150.0, "z": 736.0}])
        self.assertIsNone(derived["asset_leash"])
        self.assertIn("STATED", self.review(asset_leash=256.0)["source_derived"]["asset_leash"]["label"])
        self.assertTrue(any("collision reason" in item for item in review["unavailable"]))

    def test_the_original_verdict_is_quoted_unchanged_or_marked_unavailable(self):
        verdict = self.review()["original_qualification_verdict"]
        self.assertEqual((verdict["available"], verdict["verdict"]["status"], verdict["verdict"]["failures"]), (True, "unsuitable", []))
        (Path(self.tmp.name) / "summary.json").unlink()
        self.assertFalse(self.review()["original_qualification_verdict"]["available"])

    def test_provenance_binds_the_capture_by_hash(self):
        review = self.review()
        self.assertEqual(review["provenance"]["replay_sha256"], review_tool.sha256_file(self.capture / "replay.json"))
        self.assertEqual(review["provenance"]["catalog_sha256"], review_tool.sha256_file(self.capture / "inputs" / "catalog.json"))


class Output(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.capture = build_capture(self.tmp.name)
        self.out = Path(self.tmp.name) / "out"
        self.assertEqual(review_tool.main(["--capture", str(self.capture), "--side", "0", "--from", "2540", "--to", "2555",
                                           "--factory", FACTORY, "--out", str(self.out)]), 0)
        self.html = (self.out / "review.html").read_text(encoding="utf-8")
        self.review = json.loads((self.out / "review.json").read_text(encoding="utf-8"))

    def test_the_html_is_standalone_with_no_network_autoplay_or_simulation(self):
        self.assertNotRegex(self.html, r"https?://(?!www\.w3\.org/2000/svg)")
        for banned in ("<link", " src=", "fetch(", "XMLHttpRequest", "setInterval", "setTimeout", "requestAnimationFrame",
                       "WebSocket", "innerHTML", "eval(", "import("):
            self.assertNotIn(banned, self.html, banned)
        self.assertLess(len(self.html), 400_000)

    def test_the_embedded_data_round_trips_and_a_script_close_tag_in_data_cannot_break_out(self):
        embedded = re.search(r'<script type="application/json" id="data">(.*?)</script>', self.html, re.S).group(1)
        self.assertEqual(json.loads(embedded), self.review)
        self.assertIn("</script>", self.review["provenance"]["capture_name"])
        self.assertNotIn("</script> capture", embedded)
        self.assertEqual(self.html.count("</script>"), 2)  # the data block and the one code block

    def test_output_is_lf_only_deterministic_and_new_only(self):
        self.assertNotIn(b"\r", (self.out / "review.html").read_bytes())
        self.assertNotIn(b"\r", (self.out / "review.json").read_bytes())
        other = Path(self.tmp.name) / "again"
        review_tool.write_review(other, review_tool.build_review(self.capture, 0, 2540, 2555, factory=FACTORY))
        self.assertEqual((self.out / "review.html").read_bytes(), (other / "review.html").read_bytes())
        self.assertEqual(review_tool.main(["--capture", str(self.capture), "--side", "0", "--from", "2540", "--to", "2555",
                                           "--factory", FACTORY, "--out", str(self.out)]), 2)  # exists: refused
        self.assertEqual(sorted(p.name for p in self.out.iterdir()), ["review.html", "review.json"])

    def test_the_page_states_what_is_source_derived_stated_or_unavailable(self):
        for needle in ("source_derived", "unavailable", "FINAL", "CHILD PROPOSAL, not in final issued", "weapon_heading",
                       "Original qualification verdict (unchanged)"):
            self.assertIn(needle, self.html)

    @unittest.skipUnless(shutil.which("node"), "node is not installed")
    def test_the_page_script_runs_for_every_tick_under_a_dom_shim(self):
        shim = Path(self.tmp.name) / "shim.js"
        shim.write_text(NODE_SHIM, encoding="utf-8")
        run = subprocess.run(["node", str(shim), str(self.out / "review.html")], capture_output=True, text=True, timeout=60)
        self.assertEqual(run.returncode, 0, run.stderr)
        summary = json.loads(run.stdout)
        self.assertEqual(summary["ticks"], 16)
        self.assertGreater(summary["minSvg"], 3)
        self.assertEqual(summary["label"], "tick 2555 (16/16)")


@unittest.skipUnless((REAL / "replay.json").is_file(), "retained guard-v4 capture is absent")
class RetainedCapture(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.review = review_tool.build_review(REAL, 0, 2540, 2570, factory=FACTORY, asset_leash=256.0)

    def test_tick_2550_matches_the_recorded_diagnosis(self):
        frame = next(f for f in self.review["frames"] if f["tick"] == 2550)
        pawn = next(u for u in frame["units"] if u["id"] == PAWN)
        rock = next(u for u in frame["units"] if u["id"] == ROCK)
        self.assertEqual((pawn["position"], pawn["active"]), ({"x": 1195.8756103515625, "z": 736.0}, True))
        self.assertEqual((rock["position"], rock["active"], rock["definition"]), ({"x": 1172.8756103515625, "z": 736.0}, False, "armrock"))
        self.assertEqual(pawn["position"]["x"] - rock["position"]["x"], 23.0)  # armpw radius 11 + armrock radius 12: tangent
        radii = self.review["source_derived"]["body_radii_from_catalog"]["radii"]
        self.assertEqual(radii["armpw"] + radii["armrock"], 23.0)
        decision = next(d for d in self.review["decisions"] if d["tick"] == 2550)
        final = [c for c in decision["issued_final"] if c["id"] == "35"][0]
        self.assertEqual((final["owner"], final["epoch"], final["command"]["kind"], final["mission"]),
                         ("1030", 2, "cancel_orders", {"id": "1", "revision": 1}))
        self.assertEqual(self.review["ownership_timeline_tick_owner_epoch"][PAWN][-1][1:], ["1030", 2])
        self.assertEqual(self.review["original_qualification_verdict"]["verdict"]["status"], "unsuitable")

    def test_the_real_review_is_small_and_has_no_recorded_transit_waypoint(self):
        self.assertLess(len(json.dumps(self.review)), 400_000)
        for decision in self.review["decisions"]:
            for entry in decision["recorded_travel_waypoints"]:
                self.assertEqual(entry["travel_waypoints"], [])


if __name__ == "__main__":
    unittest.main()
