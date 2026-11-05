#!/usr/bin/env python3
"""ACH-1211: offline factory-release review view for an EXISTING full opening capture.

Reads one retained ``replay.json`` (plus its manifest, input catalog and the recorded qualification verdict), selects a
bounded interval, side, factory and units, and writes a NEW directory with ``review.json`` and a standalone
``review.html`` (embedded data, no network, no autoplay, no simulation).

Discipline: tactical claims use only the actor's own recorded frames (``actors[side]``), never the referee block.
Catalog body radii and the prepared factory release corridor are overlaid but always labelled SOURCE-DERIVED. The body
heading, the weapon heading, the recorded final destination (``combat_intent.destination``) and any recorded transit
waypoint (``travel_waypoints`` in the combat-positioning report) are separate fields; anything not recorded is shown as
``unavailable``, never invented. The original qualification verdict is quoted beside the view, unchanged. This is a
review aid, not proof of native release or of tactical benefit.
"""
from __future__ import annotations

import argparse
import hashlib
import json
from pathlib import Path
import sys

FORMAT = "factory-release-review"
MAX_TICKS = 1200
MAX_UNITS = 32
MAX_BYTES = 6 * 1024 * 1024
UNIT_FIELDS = ("id", "definition", "role", "active", "position", "heading", "weapon_heading")
CONTACT_FIELDS = ("id", "definition", "position", "visibility", "role")


class ReviewRefused(ValueError):
    pass


def sha256_file(path):
    digest = hashlib.sha256()
    with Path(path).open("rb") as stream:
        for block in iter(lambda: stream.read(1 << 20), b""):
            digest.update(block)
    return digest.hexdigest()


def _point(value):
    return isinstance(value, dict) and all(type(value.get(k)) in (int, float) for k in ("x", "z"))


def _dist(a, b):
    return ((a["x"] - b["x"]) ** 2 + (a["z"] - b["z"]) ** 2) ** 0.5


def load_capture(capture):
    """capture = the ``result`` directory of a full capture (contains replay.json and manifest.json)."""
    capture = Path(capture)
    replay_path = capture / "replay.json"
    if not replay_path.is_file():
        raise ReviewRefused(f"{replay_path} not found; a full capture with replay.json is required")
    replay = json.loads(replay_path.read_text(encoding="utf-8"))
    for key in ("frames", "decisions", "opening"):
        if key not in replay:
            raise ReviewRefused(f"replay.json has no {key}")
    return replay, replay_path


def radii_from_catalog(capture):
    path = Path(capture) / "inputs" / "catalog.json"
    try:
        catalog = json.loads(path.read_text(encoding="utf-8"))["unit_catalog"]
    except (OSError, ValueError, KeyError):
        return {}, None
    radii = {}
    for name, row in catalog.items():
        value = (row.get("simulation") or {}).get("radius") if isinstance(row, dict) else None
        if type(value) in (int, float) and value > 0:
            radii[name] = float(value)
    return radii, sha256_file(path)


def recorded_verdict(capture):
    """The frozen qualification verdict for this case, quoted unchanged (case directory = capture's grandparent name)."""
    capture = Path(capture).resolve()
    case = capture.parent.name
    summary = capture.parent.parent / "summary.json"
    if not summary.is_file():
        return {"available": False, "reason": "no summary.json beside the case directory"}
    verdict = (json.loads(summary.read_text(encoding="utf-8")).get("verdicts") or {}).get(case)
    if verdict is None:
        return {"available": False, "reason": f"no verdict recorded for {case}"}
    return {"available": True, "case": case, "summary_sha256": sha256_file(summary), "verdict": verdict}


def side_units(frame, side):
    for actor in frame.get("actors", []):
        if actor.get("side") == side:
            return actor
    return None


def select_units(frames, side, factory, units, radius):
    """Explicit --unit ids, plus (with --factory) every own unit within `radius` of the factory at any retained tick."""
    wanted = {str(u) for u in units}
    if factory is not None:
        factory = str(factory)
        wanted.add(factory)
        origin = None
        for frame in frames:
            actor = side_units(frame, side) or {}
            for unit in actor.get("units", []):
                if str(unit.get("id")) == factory and _point(unit.get("position")):
                    origin = unit["position"]
                    break
            if origin:
                break
        if origin is None:
            raise ReviewRefused(f"factory {factory} is not an actor-known own unit of side {side} in the interval")
        if not units:
            for frame in frames:
                for unit in (side_units(frame, side) or {}).get("units", []):
                    if _point(unit.get("position")) and _dist(unit["position"], origin) <= radius:
                        wanted.add(str(unit["id"]))
    if not wanted:
        raise ReviewRefused("give --factory and/or --unit")
    if len(wanted) > MAX_UNITS:
        raise ReviewRefused(f"{len(wanted)} units selected; at most {MAX_UNITS} (narrow --radius or list --unit)")
    return sorted(wanted, key=lambda s: (len(s), s))


def _command_unit(command):
    return str(command.get("unit") or command.get("builder") or "") if isinstance(command, dict) else ""


def _waypoint_keys(command):
    return {k: v for k, v in command.items() if "waypoint" in k or "route" in k} if isinstance(command, dict) else {}


def build_review(capture, side, tick_from, tick_to, *, factory=None, units=(), radius=160.0, asset_leash=None):
    if not (isinstance(tick_from, int) and isinstance(tick_to, int) and 0 <= tick_from <= tick_to):
        raise ReviewRefused("interval must be integers with 0 <= from <= to")
    if tick_to - tick_from + 1 > MAX_TICKS:
        raise ReviewRefused(f"interval longer than {MAX_TICKS} ticks; the review is bounded")
    replay, replay_path = load_capture(capture)
    frames = [f for f in replay["frames"] if isinstance(f, dict) and tick_from <= f.get("tick", -1) <= tick_to]
    if not frames:
        raise ReviewRefused("no recorded frame in the interval")
    selected = select_units(frames, side, factory, units, radius)
    radii, catalog_sha = radii_from_catalog(capture)
    frame_rows, positions = [], []
    for frame in frames:
        actor = side_units(frame, side)
        if actor is None:
            continue
        rows = []
        for unit in actor.get("units", []):
            if str(unit.get("id")) in selected:
                row = {k: unit.get(k) for k in UNIT_FIELDS if k in unit}
                row["id"] = str(row["id"])
                rows.append(row)
                if _point(unit.get("position")):
                    positions.append(unit["position"])
        contacts = [{k: c.get(k) for k in CONTACT_FIELDS if k in c} for c in actor.get("contacts", [])
                    if _point(c.get("position")) and any(_dist(c["position"], p) <= 400 for p in positions[-8:] or [])]
        frame_rows.append({"tick": frame["tick"], "units": rows, "contacts_actor_known": contacts[:16]})
    top_ids, decisions = set(), []
    for decision in replay["decisions"]:
        if decision.get("side") != side or not tick_from <= decision.get("tick", -1) <= tick_to:
            continue
        final = [c for c in decision.get("issued", []) if _command_unit(c.get("command")) in selected]
        top_ids = {c.get("id") for c in decision.get("issued", [])}
        child_only, stations, blocked, waypoints, missions = [], {}, [], [], []
        for platoon in (decision.get("team") or {}).get("platoons", []):
            child = platoon.get("decision") or {}
            for command in child.get("issued", []):
                if _command_unit(command.get("command")) in selected and command.get("id") not in top_ids:
                    child_only.append(command)
            mission = child.get("mission")
            if isinstance(mission, dict):
                missions.append({"platoon": platoon.get("platoon"), "id": mission.get("id"), "revision": mission.get("revision"),
                                 "kind": mission.get("kind"), "target": mission.get("target"), "rally": mission.get("rally"),
                                 "region": mission.get("region"), "success": mission.get("success")})
            for event in child.get("events", []):
                if event.get("event") != "combat_positioning":
                    continue
                try:
                    detail = json.loads(event.get("detail"))
                except (TypeError, ValueError):
                    continue
                for station in detail.get("stations", []):
                    if isinstance(station, list) and len(station) == 2 and str(station[0]) in selected:
                        stations[str(station[0])] = station[1]
                blocked += [str(u) for u in detail.get("blocked_units", []) if str(u) in selected]
                waypoints.append({"platoon": platoon.get("platoon"), "travel_waypoints": detail.get("travel_waypoints")})
        owners = [o for o in decision.get("ownership", []) if str(o.get("unit")) in selected]
        has_content = final or child_only or blocked or stations or owners
        if has_content:
            decisions.append({"tick": decision["tick"], "issued_final": final, "issued_child_proposals_not_final": child_only,
                              "ownership": owners, "stations_recorded": stations, "blocked_units_recorded": sorted(set(blocked)),
                              "recorded_travel_waypoints": waypoints, "missions": missions,
                              "deferred_count": len(decision.get("deferred", []))})
    corridors = []
    for opening_side in replay["opening"].get("final_sides", []):
        if opening_side.get("side") == side:
            for corridor in (opening_side.get("factory_egress") or {}).get("corridors") or []:
                if factory is None or str(corridor.get("factory")) == str(factory):
                    corridors.append({k: corridor.get(k) for k in ("factory", "factory_position", "facing", "radius",
                                                                     "release_prefix", "release_radius", "waypoints", "apron")})
    owner_timeline = {}
    for entry in decisions:
        for owner in entry["ownership"]:
            line = owner_timeline.setdefault(str(owner["unit"]), [])
            state = (owner.get("owner"), owner.get("epoch"))
            if not line or line[-1][1:] != list(state):
                line.append([entry["tick"], *state])
    review = {
        "format": FORMAT, "schema_version": 1,
        "provenance": {"replay_json": str(Path(replay_path).name), "replay_sha256": sha256_file(replay_path),
                       "manifest_sha256": sha256_file(Path(capture) / "manifest.json") if (Path(capture) / "manifest.json").is_file() else None,
                       "catalog_sha256": catalog_sha, "capture_name": replay.get("name"), "seed": replay.get("seed"),
                       "sample_stride": replay.get("sample_stride"), "trace_retention": replay.get("trace_retention"),
                       "ticks_per_second": replay.get("ticks_per_second")},
        "selection": {"side": side, "from": tick_from, "to": tick_to, "factory": None if factory is None else str(factory),
                      "units": selected, "radius_used_for_auto_selection": radius if not units else None,
                      "frames_in_interval": len(frames)},
        "original_qualification_verdict": recorded_verdict(capture),
        "frames": frame_rows, "decisions": decisions, "ownership_timeline_tick_owner_epoch": owner_timeline,
        "source_derived": {
            "body_radii_from_catalog": {"label": "SOURCE-DERIVED: pinned catalog simulation.radius, not recorded in the capture",
                                        "radii": {d: radii[d] for d in sorted({u["definition"] for f in frame_rows for u in f["units"]
                                                                              if u.get("definition") in radii})}},
            "factory_release_corridor": {"label": "SOURCE-DERIVED: prepared static layout (factory_egress.corridors), not a "
                                                  "recorded runtime route", "corridors": corridors},
            "asset_leash": None if asset_leash is None else {"label": "STATED by the caller (e.g. guard-v4-diagnosis.md); "
                                                                      "not recorded and not verified here",
                                                              "radius": asset_leash}},
        "unavailable": ["per-tick factory power and release state", "per-tick project progress",
                        "a recorded collision reason", "shooter identity (not requested; referee block deliberately unused)"],
        "scope": "Actor-recorded frames, commands and ownership only for tactical claims. A review aid: not proof of native "
                 "release, of a source fix, or of tactical benefit."}
    if len(json.dumps(review)) > MAX_BYTES:
        raise ReviewRefused("selection too large; narrow the interval or units")
    return review


HTML = """<!doctype html>
<html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1">
<title>Factory release review</title>
<style>
:root{--bg:#fff;--fg:#1b1f24;--muted:#5b6570;--line:#c9d1d9;--body:#2f6f9f;--inactive:#b36b00;--weapon:#7b3fa0;--dest:#b5303a;--derived:#2c8a5a}
@media (prefers-color-scheme:dark){:root:not([data-theme="light"]){--bg:#14181d;--fg:#e6edf3;--muted:#9aa7b4;--line:#38424d;--body:#6cb2e0;--inactive:#e0a040;--weapon:#c79be0;--dest:#ff7a85;--derived:#58c78a}}
body{background:var(--bg);color:var(--fg);font:14px/1.45 system-ui,sans-serif;margin:0;padding:12px 16px}
h1{font-size:18px;margin:0 0 4px} .muted{color:var(--muted)} .row{display:flex;gap:16px;flex-wrap:wrap}
#view{flex:1 1 520px;min-width:300px} #side{flex:1 1 340px;min-width:280px}
svg{width:100%;height:auto;border:1px solid var(--line);background:var(--bg)}
table{border-collapse:collapse;width:100%;font-size:12px} td,th{border-bottom:1px solid var(--line);padding:2px 4px;text-align:left}
.tag{font-size:11px;border:1px solid var(--line);border-radius:3px;padding:0 4px;margin-left:4px;color:var(--muted)}
.ctl{display:flex;gap:8px;align-items:center;flex-wrap:wrap;margin:8px 0} input[type=range]{flex:1 1 240px}
pre{white-space:pre-wrap;word-break:break-word;font-size:11px;margin:2px 0}
button{padding:4px 10px}
</style></head><body>
<h1>Factory release review</h1>
<div id="banner" class="muted"></div>
<div id="verdict"></div>
<div class="ctl"><button id="prev" aria-label="previous tick">&#9664;</button><input id="slider" type="range" min="0" max="0" value="0" aria-label="tick">
<button id="next" aria-label="next tick">&#9654;</button><span id="tick"></span></div>
<div class="ctl" id="toggles"></div>
<div class="row"><div id="view"><svg id="svg" viewBox="0 0 800 520" role="img" aria-label="unit bodies, headings and recorded destinations"></svg>
<div class="muted" id="legend"></div></div><div id="side"></div></div>
<script type="application/json" id="data">__DATA__</script>
<script>
"use strict";
const D=JSON.parse(document.getElementById("data").textContent);
const NS="http://www.w3.org/2000/svg", frames=D.frames;
const el=(t,a,p)=>{const e=document.createElementNS(NS,t);for(const k in a)e.setAttribute(k,a[k]);if(p)p.appendChild(e);return e};
const txt=(t,s)=>{const e=document.createElement(t);e.textContent=s===undefined?"":String(s);return e};
const unavailable="unavailable";
document.getElementById("banner").textContent=D.provenance.capture_name+" | seed "+D.provenance.seed+" | replay sha256 "+D.provenance.replay_sha256.slice(0,16)+"... | side "+D.selection.side+", ticks "+D.selection.from+"-"+D.selection.to+" | "+D.scope;
const V=D.original_qualification_verdict, vbox=document.getElementById("verdict");
vbox.appendChild(txt("div",V.available?("Original qualification verdict (unchanged): "+V.verdict.status+" - "+V.verdict.reasons.join("; ")+" | failures="+JSON.stringify(V.verdict.failures)):("Original verdict: "+unavailable+" ("+V.reason+")")));
const sl=document.getElementById("slider"); sl.max=Math.max(0,frames.length-1);
const opts={radii:true,corridor:true,mission:true,contacts:true,dest:true,labels:true};
const tg=document.getElementById("toggles");
for(const k in opts){const l=document.createElement("label");const c=document.createElement("input");c.type="checkbox";c.checked=opts[k];c.onchange=()=>{opts[k]=c.checked;draw()};l.appendChild(c);l.appendChild(document.createTextNode(" "+k+" "));tg.appendChild(l)}
let pts=[];for(const f of frames)for(const u of f.units)if(u.position)pts.push(u.position);
for(const c of D.source_derived.factory_release_corridor.corridors){for(const p of (c.release_prefix||[]).concat(c.waypoints||[],[c.factory_position]))if(p)pts.push(p)}
let minx=Math.min(...pts.map(p=>p.x))-60,maxx=Math.max(...pts.map(p=>p.x))+60,minz=Math.min(...pts.map(p=>p.z))-60,maxz=Math.max(...pts.map(p=>p.z))+60;
const W=800,H=520,s=Math.min(W/(maxx-minx),H/(maxz-minz)),X=x=>(x-minx)*s,Z=z=>(z-minz)*s;
const R=D.source_derived.body_radii_from_catalog.radii;
const lastCmd=(id,tick)=>{let best=null;for(const d of D.decisions){if(d.tick>tick)break;for(const c of d.issued_final){const k=c.command;if((k.unit||k.builder)==id&&k.destination)best={tick:d.tick,cmd:c}}}return best};
const ownerAt=(id,tick)=>{const line=D.ownership_timeline_tick_owner_epoch[id]||[];let o=null;for(const e of line){if(e[0]<=tick)o=e}return o};
function draw(){const f=frames[+sl.value];if(!f)return;const svg=document.getElementById("svg");svg.replaceChildren();
document.getElementById("tick").textContent="tick "+f.tick+" ("+(+sl.value+1)+"/"+frames.length+")";
if(opts.corridor)for(const c of D.source_derived.factory_release_corridor.corridors){const a=c.apron;if(a&&a.min&&a.max)el("rect",{x:X(a.min.x),y:Z(a.min.z),width:(a.max.x-a.min.x)*s,height:(a.max.z-a.min.z)*s,fill:"none",stroke:"var(--derived)","stroke-dasharray":"4 3"},svg);
const pre=[c.factory_position].concat(c.release_prefix||[]);el("polyline",{points:pre.map(p=>X(p.x)+","+Z(p.z)).join(" "),fill:"none",stroke:"var(--derived)","stroke-width":2},svg);
if(c.release_radius)for(const p of (c.release_prefix||[]))el("circle",{cx:X(p.x),cy:Z(p.z),r:c.release_radius*s,fill:"none",stroke:"var(--derived)","stroke-dasharray":"2 2"},svg)}
if(opts.mission){const dd=[...D.decisions].reverse().find(d=>d.tick<=f.tick&&d.missions.length);if(dd)for(const m of dd.missions){if(m.region&&m.region.center&&m.region.radius<5000)el("circle",{cx:X(m.region.center.x),cy:Z(m.region.center.z),r:m.region.radius*s,fill:"none",stroke:"var(--muted)","stroke-dasharray":"6 4"},svg)}}
for(const u of f.units){if(!u.position)continue;const r=(opts.radii&&R[u.definition])?R[u.definition]*s:4;
const inactive=u.active===false;el("circle",{cx:X(u.position.x),cy:Z(u.position.z),r:r,fill:inactive?"none":"var(--body)","fill-opacity":.25,stroke:inactive?"var(--inactive)":"var(--body)","stroke-width":2,"stroke-dasharray":inactive?"4 3":""},svg);
const L2=Math.max(r*1.6,14);if(typeof u.heading==="number")el("line",{x1:X(u.position.x),y1:Z(u.position.z),x2:X(u.position.x)+Math.cos(u.heading)*L2,y2:Z(u.position.z)+Math.sin(u.heading)*L2,stroke:"var(--body)","stroke-width":2},svg);
if(typeof u.weapon_heading==="number")el("line",{x1:X(u.position.x),y1:Z(u.position.z),x2:X(u.position.x)+Math.cos(u.weapon_heading)*L2*1.3,y2:Z(u.position.z)+Math.sin(u.weapon_heading)*L2*1.3,stroke:"var(--weapon)","stroke-width":1.5,"stroke-dasharray":"3 2"},svg);
if(opts.dest){const lc=lastCmd(u.id,f.tick);if(lc){const d=lc.cmd.command.destination;el("path",{d:"M"+(X(d.x)-5)+","+(Z(d.z)-5)+"l10,10m0,-10l-10,10",stroke:"var(--dest)","stroke-width":2,fill:"none"},svg)}}
if(opts.labels){const t=el("text",{x:X(u.position.x)+r+3,y:Z(u.position.z)-3,"font-size":10,fill:"var(--fg)"},svg);t.textContent=u.id.slice(-4)+" "+(u.definition||"")}}
if(opts.contacts)for(const c of f.contacts_actor_known){el("rect",{x:X(c.position.x)-3,y:Z(c.position.z)-3,width:6,height:6,fill:"var(--dest)"},svg)}
side(f)}
function side(f){const box=document.getElementById("side");box.replaceChildren();
const t=document.createElement("table");const h=t.insertRow();for(const c of ["unit","def","active","x","z","body hdg","weapon hdg","owner/epoch"])h.appendChild(txt("th",c));
for(const u of f.units){const r=t.insertRow();const o=ownerAt(u.id,f.tick);const f2=v=>typeof v==="number"?v.toFixed(3):unavailable;
for(const v of [u.id.slice(-6),u.definition||unavailable,u.active===undefined?unavailable:u.active,u.position?u.position.x.toFixed(2):unavailable,u.position?u.position.z.toFixed(2):unavailable,f2(u.heading),f2(u.weapon_heading),o?(o[1]+"/"+o[2]+" (since "+o[0]+")"):unavailable])r.insertCell().textContent=v}
box.appendChild(txt("h3","Units at this tick (actor frames)"));box.appendChild(t);
const here=D.decisions.filter(d=>d.tick===f.tick);box.appendChild(txt("h3","Decisions recorded at this tick"));
if(!here.length)box.appendChild(txt("div","none recorded at this tick (quiet ticks keep a 30-tick heartbeat)"));
for(const d of here){for(const c of d.issued_final){const p=document.createElement("pre");p.textContent="FINAL "+JSON.stringify(c);box.appendChild(p)}
for(const c of d.issued_child_proposals_not_final){const p=document.createElement("pre");p.textContent="CHILD PROPOSAL, not in final issued: "+JSON.stringify(c);box.appendChild(p)}
const p=document.createElement("pre");p.textContent="blocked_units="+JSON.stringify(d.blocked_units_recorded)+" stations="+JSON.stringify(d.stations_recorded)+" travel_waypoints="+(d.recorded_travel_waypoints.length?JSON.stringify(d.recorded_travel_waypoints):unavailable);box.appendChild(p)}
box.appendChild(txt("h3","Whole-interval commands"));
const all=document.createElement("pre");all.textContent=D.decisions.flatMap(d=>d.issued_final.map(c=>d.tick+": "+c.owner+"/"+c.epoch+" "+JSON.stringify(c.command))).join("\\n")||"none";box.appendChild(all);
box.appendChild(txt("h3","Labels"));
for(const k of ["body_radii_from_catalog","factory_release_corridor"])box.appendChild(txt("div",D.source_derived[k].label));
if(D.source_derived.asset_leash)box.appendChild(txt("div",D.source_derived.asset_leash.label+" (radius "+D.source_derived.asset_leash.radius+")"));
box.appendChild(txt("div","Not available: "+D.unavailable.join("; ")))}
document.getElementById("legend").textContent="solid circle = active body, dashed = inactive; blue line = body heading, purple dashed = weapon heading; red X = recorded final destination (combat_intent); green = source-derived release corridor; red squares = actor-known contacts";
sl.oninput=draw;document.getElementById("prev").onclick=()=>{sl.value=Math.max(0,+sl.value-1);draw()};document.getElementById("next").onclick=()=>{sl.value=Math.min(+sl.max,+sl.value+1);draw()};
draw();
</script></body></html>
"""


def render_html(review):
    data = json.dumps(review, sort_keys=True, allow_nan=False).replace("</", "<\\/").replace("<!--", "<\\!--")
    return HTML.replace("__DATA__", data)


def write_review(out, review):
    out = Path(out)
    if out.exists():
        raise ReviewRefused(f"{out} already exists; the review writes a NEW directory")
    out.mkdir(parents=True)
    # Bytes, not text mode: LF on every platform so the output hashes are reproducible.
    (out / "review.json").write_bytes((json.dumps(review, sort_keys=True, indent=2, allow_nan=False) + "\n").encode("utf-8"))
    (out / "review.html").write_bytes(render_html(review).encode("utf-8"))


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--capture", type=Path, required=True, help="the capture `result` directory (replay.json, manifest.json)")
    parser.add_argument("--side", type=int, choices=(0, 1), required=True)
    parser.add_argument("--from", dest="tick_from", type=int, required=True)
    parser.add_argument("--to", dest="tick_to", type=int, required=True)
    parser.add_argument("--factory", help="unit id of the factory (adds nearby own units unless --unit is given)")
    parser.add_argument("--unit", action="append", default=[], help="own unit id (repeatable)")
    parser.add_argument("--radius", type=float, default=160.0)
    parser.add_argument("--asset-leash", type=float, default=None, help="label-only leash radius stated by the caller")
    parser.add_argument("--out", type=Path, required=True)
    args = parser.parse_args(argv)
    try:
        review = build_review(args.capture, args.side, args.tick_from, args.tick_to, factory=args.factory,
                              units=args.unit, radius=args.radius, asset_leash=args.asset_leash)
        write_review(args.out, review)
    except (ReviewRefused, OSError, ValueError, KeyError) as error:
        print(f"refused: {error}", file=sys.stderr)
        return 2
    print(json.dumps({"written": str(args.out), "frames": len(review["frames"]), "units": review["selection"]["units"],
                      "decisions": len(review["decisions"])}, indent=2))
    return 0


if __name__ == "__main__":
    sys.exit(main())
