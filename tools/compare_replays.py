#!/usr/bin/env python3
"""Standalone synchronized two-replay comparison generator (ACH-1287).

Generates a self-contained offline HTML comparison view by embedding the shared
pure viewer exports (`crates/ach-runner/viewer/viewport.js` and `model.js`)
without modifying any shared viewer or runtime files.

Invariants:
- Synchronizes Left/Right panes strictly by native elapsed time (seconds) and
  each replay's `ticks_per_second`, NEVER by frame array index.
- Preserves independent actor (`side0`/`side1`) vs authoritative `referee` views,
  unit identities, missions, policy/bundle labels, map bounds, and independent
  zoom/pan cameras per pane.
- Explicitly distinguishes early termination (`ENDED AT ...` / censored remainder)
  and missing/strided world frames (`sampled at frame tick X; decisions at Y`).
- Flags unmatched scenario/seed/map comparisons prominently and never selects a
  winner or claims statistical significance.
"""

from __future__ import annotations

import argparse
import json
import math
import re
from pathlib import Path
from typing import Any

REPO_ROOT = Path(__file__).resolve().parent.parent
VIEWER_DIR = REPO_ROOT / "crates" / "ach-runner" / "viewer"


def safe_json(value: Any) -> str:
    """Escape characters that can terminate or mutate HTML <script> tags."""
    raw = json.dumps(value, separators=(",", ":"), ensure_ascii=False)
    return (
        raw.replace("<", "\\u003c")
        .replace("\u2028", "\\u2028")
        .replace("\u2029", "\\u2029")
    )


def extract_metadata(data: dict[str, Any], label_override: str | None = None) -> dict[str, Any]:
    """Extract normalized comparison metadata from a viewer replay payload."""
    tps = data.get("ticks_per_second") or 30
    final_tick = int(data.get("final_tick") or 0)
    duration_seconds = final_tick / tps if tps > 0 else 0.0
    policy_label = (
        label_override
        or data.get("policy_label")
        or data.get("policy")
        or data.get("model")
        or "unspecified-policy"
    )
    map_size = data.get("map_size") or {"x": 0, "z": 0}
    return {
        "scenario": data.get("scenario") or None,
        "map_name": (data.get("battlefield") or {}).get("map_name"),
        "seed": str(data["seed"]) if data.get("seed") is not None else None,
        "policy_label": str(policy_label),
        "bundle_label": data.get("bundle_label") or data.get("bundle"),
        "ticks_per_second": tps,
        "final_tick": final_tick,
        "duration_seconds": duration_seconds,
        "frame_count": len(data.get("frames") or []),
        "map_size": {"x": map_size.get("x", 0), "z": map_size.get("z", 0)},
    }


def inspect_pair_compatibility(
    left: dict[str, Any],
    right: dict[str, Any],
    left_label: str | None = None,
    right_label: str | None = None,
) -> dict[str, Any]:
    """Compare two replay payloads for scenario/seed/map parity without picking a winner."""
    meta_a = extract_metadata(left, left_label)
    meta_b = extract_metadata(right, right_label)
    mismatches: list[str] = []
    unavailable: list[str] = []

    if not meta_a["scenario"] or not meta_b["scenario"]:
        unavailable.append("Scenario identity unavailable")
    elif meta_a["scenario"] != meta_b["scenario"]:
        mismatches.append(f"Scenario differs ({meta_a['scenario']} vs {meta_b['scenario']})")
    if meta_a["seed"] is None or meta_b["seed"] is None:
        unavailable.append("Seed identity unavailable")
    elif meta_a["seed"] != meta_b["seed"]:
        mismatches.append(f"Seed differs ({meta_a['seed']} vs {meta_b['seed']})")
    if meta_a["map_name"] and meta_b["map_name"] and meta_a["map_name"] != meta_b["map_name"]:
        mismatches.append(f"Map name differs ({meta_a['map_name']} vs {meta_b['map_name']})")
    if meta_a["map_size"] != meta_b["map_size"]:
        mismatches.append(
            f"Map bounds differ ({meta_a['map_size']['x']}x{meta_a['map_size']['z']} vs "
            f"{meta_b['map_size']['x']}x{meta_b['map_size']['z']})"
        )
    if meta_a["ticks_per_second"] != meta_b["ticks_per_second"]:
        mismatches.append(
            f"Tick rate differs ({meta_a['ticks_per_second']} vs {meta_b['ticks_per_second']} Hz)"
        )

    matched = False if mismatches else None if unavailable else True
    status = {True: "MATCHED SCENARIO / SEED PAIR", False: "UNMATCHED COMPARISON", None: "PAIRING UNVERIFIED"}
    return {
        "matched": matched,
        "status_label": status[matched],
        "mismatches": mismatches + unavailable,
        "duration_differs": abs(meta_a["duration_seconds"] - meta_b["duration_seconds"]) > 1e-6,
        "left": meta_a,
        "right": meta_b,
        "statistical_claim": "none (observational side-by-side inspection only; never picks a model)",
    }


def sample_tick_at_time(data: dict[str, Any], elapsed_seconds: float) -> dict[str, Any]:
    """Synchronize one replay strictly by native elapsed seconds (not frame index)."""
    tps = data.get("ticks_per_second") or 30
    final_tick = int(data.get("final_tick") or 0)
    elapsed_seconds = max(0.0, elapsed_seconds)
    raw_tick = math.floor(elapsed_seconds * tps + 1e-9)
    terminated_early = elapsed_seconds > final_tick / tps
    effective_tick = min(raw_tick, final_tick)
    frames = sorted(data.get("frames") or [], key=lambda f: f.get("tick", 0))
    sampled_frame = None
    for f in frames:
        if f.get("tick", 0) <= effective_tick:
            sampled_frame = f
        else:
            break
    if sampled_frame is None and frames:
        sampled_frame = frames[0]
    frame_tick = int(sampled_frame.get("tick", 0)) if sampled_frame else 0
    return {
        "requested_seconds": round(elapsed_seconds, 4),
        "native_tick": effective_tick,
        "raw_target_tick": raw_tick,
        "final_tick": final_tick,
        "terminated_early": terminated_early,
        "sampled_frame_tick": frame_tick,
        "stale_ticks": max(0, effective_tick - frame_tick),
    }


def build_comparison_bundle(
    left: dict[str, Any] | None,
    right: dict[str, Any] | None,
    left_label: str | None = None,
    right_label: str | None = None,
) -> dict[str, Any]:
    """Create the embedded comparison JSON payload."""
    compat = (
        inspect_pair_compatibility(left, right, left_label, right_label)
        if left is not None and right is not None
        else {
            "matched": None,
            "status_label": "LOAD TWO LOCAL REPLAY JSON FILES",
            "mismatches": [],
            "duration_differs": False,
            "left": extract_metadata(left, left_label) if left is not None else None,
            "right": extract_metadata(right, right_label) if right is not None else None,
            "statistical_claim": "none (observational side-by-side inspection only; never picks a model)",
        }
    )
    return {
        "schema_version": 1,
        "compatibility": compat,
        "left": left,
        "right": right,
        "labels": {"left": left_label, "right": right_label},
    }


COMPARE_JS = r"""
(function () {
  "use strict";
  const M = globalThis.ACHModel;
  const V = globalThis.ACHViewport;
  const $ = id => document.getElementById(id);
  const colors = ["#59a5ff", "#f0a15d"];

  const initial = JSON.parse($("ach-compare-data").textContent);

  function paneMeta(data, label) {
    const tps = Number(data.ticks_per_second) || 30;
    const finalTick = Number(data.final_tick) || 0;
    return {
      name: data.name || null,
      scenario: data.scenario || null,
      mapName: data.battlefield?.map_name || null,
      seed: data.seed == null ? null : String(data.seed),
      policy: label || data.policy_label || data.policy || data.model || null,
      bundle: data.bundle_label || data.bundle || null,
      tps,
      finalTick,
      durationSec: tps > 0 ? finalTick / tps : 0,
      mapSize: data.map_size || { x: 1, z: 1 },
    };
  }

  function computeCompatibility(a, b) {
    if (!a || !b) {
      return { matched: null, status_label: "LOAD TWO LOCAL REPLAY JSON FILES", mismatches: [] };
    }
    const mismatches = [], unavailable = [];
    if (!a.scenario || !b.scenario) unavailable.push("Scenario identity unavailable");
    else if (a.scenario !== b.scenario) mismatches.push(`Scenario differs (${a.scenario} vs ${b.scenario})`);
    if (a.seed == null || b.seed == null) unavailable.push("Seed identity unavailable");
    else if (a.seed !== b.seed) mismatches.push(`Seed differs (${a.seed} vs ${b.seed})`);
    if (a.mapName && b.mapName && a.mapName !== b.mapName) mismatches.push(`Map name differs (${a.mapName} vs ${b.mapName})`);
    if (a.mapSize.x !== b.mapSize.x || a.mapSize.z !== b.mapSize.z) {
      mismatches.push(`Map bounds differ (${a.mapSize.x}x${a.mapSize.z} vs ${b.mapSize.x}x${b.mapSize.z})`);
    }
    if (a.tps !== b.tps) mismatches.push(`Tick rate differs (${a.tps} vs ${b.tps} Hz)`);
    const matched = mismatches.length ? false : unavailable.length ? null : true;
    const statusLabel = matched === true ? "MATCHED SCENARIO / SEED PAIR" : matched === false ? "UNMATCHED COMPARISON" : "PAIRING UNVERIFIED";
    return { matched, status_label: statusLabel, mismatches: [...mismatches, ...unavailable] };
  }

  function createPaneState(slot, data, mode = "side0", label = null) {
    const prepared = data ? M.prepare(data) : null;
    const camera = data ? V.fit(data.map_size) : { zoom: 1, x: 0.5, z: 0.5 };
    return {
      slot,
      data,
      prepared,
      meta: data ? paneMeta(data, label) : null,
      mode,
      selection: null,
      camera,
      lastSnapshot: null,
    };
  }

  const panes = {
    left: createPaneState("left", initial.left, "side0", initial.labels?.left),
    right: createPaneState("right", initial.right, "side0", initial.labels?.right),
  };

  let masterSeconds = 0;

  function maxDurationSeconds() {
    const a = panes.left.meta?.durationSec || 0;
    const b = panes.right.meta?.durationSec || 0;
    return Math.max(a, b, 0);
  }

  function formatSec(sec) {
    const s = Math.max(0, Number(sec) || 0);
    const m = Math.floor(s / 60);
    const rem = (s % 60).toFixed(2).padStart(5, "0");
    return `${String(m).padStart(2, "0")}:${rem}`;
  }

  function renderBanner() {
    const compat = computeCompatibility(panes.left.meta, panes.right.meta);
    const badge = $("compat-badge");
    badge.textContent = compat.status_label;
    badge.className = compat.matched === true ? "badge ok" : compat.mismatches.length ? "badge warn" : "badge neutral";
    const list = $("compat-mismatches");
    list.textContent = compat.mismatches.length
      ? compat.mismatches.join(" · ")
      : compat.matched ? "Scenario, seed and map bounds agree." : "Choose one recording per pane.";
  }

  function drawPane(pane) {
    const prefix = pane.slot;
    const canvas = $(`canvas-${prefix}`);
    const ctx = canvas.getContext("2d");
    const W = canvas.width, H = canvas.height;
    ctx.clearRect(0, 0, W, H);
    ctx.fillStyle = "#11161f";
    ctx.fillRect(0, 0, W, H);
    if (!pane.prepared || !pane.data) return;

    const tps = pane.meta.tps;
    const finalTick = pane.meta.finalTick;
    const rawTargetTick = Math.floor(masterSeconds * tps + 1e-9);
    const terminatedEarly = masterSeconds > pane.meta.durationSec;
    const effectiveTick = Math.min(rawTargetTick, finalTick);

    const referee = pane.mode.startsWith("referee");
    const state = M.snapshot(pane.prepared, effectiveTick, referee ? "referee" : pane.mode, pane.mode.endsWith("1") ? 1 : 0);
    pane.lastSnapshot = { state, rawTargetTick, effectiveTick, terminatedEarly };
    if (pane.selection && !M.select(state, pane.selection)) pane.selection = null;

    const proj = V.project(pane.data.map_size, { width: W, height: H }, pane.camera);
    // Draw map bounds.
    const x0 = proj.x({ x: 0 }), z0 = proj.z({ z: 0 });
    const x1 = proj.x({ x: pane.data.map_size.x }), z1 = proj.z({ z: pane.data.map_size.z });
    ctx.strokeStyle = terminatedEarly ? "#9c5530" : "#3a4b63";
    ctx.lineWidth = 2;
    ctx.strokeRect(x0, z0, x1 - x0, z1 - z0);

    // Draw contacts in actor modes.
    for (const c of state.contacts || []) {
      const cx = proj.x(c.position), cz = proj.z(c.position);
      ctx.beginPath();
      ctx.arc(cx, cz, 5, 0, Math.PI * 2);
      ctx.strokeStyle = c.identity ? "#ff9b71" : "#a8b3c4";
      ctx.lineWidth = 1.5;
      ctx.stroke();
    }

    // Draw units preserving IDs and selection highlight.
    for (const u of state.units || []) {
      const ux = proj.x(u.position), uz = proj.z(u.position);
      const selected = pane.selection && pane.selection.kind === "unit" && String(pane.selection.id) === String(u.id);
      ctx.beginPath();
      ctx.arc(ux, uz, selected ? 7 : 5, 0, Math.PI * 2);
      ctx.fillStyle = colors[u.side] || "#b8c4d4";
      ctx.fill();
      if (selected) {
        ctx.strokeStyle = "#ffffff";
        ctx.lineWidth = 2;
        ctx.stroke();
      }
      ctx.fillStyle = "#d8e1ec";
      ctx.font = "11px monospace";
      ctx.fillText(String(u.id), ux + 7, uz - 4);
    }

    // Terminal censor overlay bar (honest duration boundary).
    if (terminatedEarly) {
      ctx.fillStyle = "rgba(18, 22, 30, 0.72)";
      ctx.fillRect(0, H - 30, W, 30);
      ctx.fillStyle = "#f2b880";
      ctx.font = "bold 12px sans-serif";
      ctx.fillText(
        `TERMINAL / CENSORED AFTER ${formatSec(pane.meta.durationSec)} (FINAL TICK ${finalTick})`,
        12,
        H - 10
      );
    }

    // Update DOM status & telemetry.
    $(`policy-${prefix}`).textContent = `Policy: ${pane.meta.policy ?? "unrecorded"} · Bundle: ${pane.meta.bundle ?? "unrecorded"}`;
    $(`meta-${prefix}`).textContent =
      `${pane.meta.name ? `${pane.meta.name} · ` : ""}Scenario: ${pane.meta.scenario ?? "unrecorded"} · Seed: ${pane.meta.seed ?? "unrecorded"} · Map: ${pane.meta.mapName ? `${pane.meta.mapName} ` : ""}${pane.meta.mapSize.x}×${pane.meta.mapSize.z} · ${tps} Hz · Zoom: ${pane.camera.zoom.toFixed(2)}×`;
    const stale = effectiveTick - state.frame.tick;
    $(`timing-${prefix}`).textContent = terminatedEarly
      ? `ENDED AT ${formatSec(pane.meta.durationSec)} (tick ${finalTick}; requested tick ${rawTargetTick}) · Showing final state at frame ${state.frame.tick}`
      : `Native tick ${effectiveTick} (${formatSec(masterSeconds)}) · World frame ${state.frame.tick}${stale > 0 ? ` (stride/gap Δ ${stale} ticks)` : ""}`;
    $(`view-label-${prefix}`).textContent = state.referee
      ? `REFEREE · AUTHORITATIVE WORLD · SIDE ${state.side} DECISIONS`
      : `SIDE ${state.side} · ACTOR KNOWLEDGE`;
    const missions = state.team ? state.objectives : state.mission ? [state.mission] : [];
    $(`mission-${prefix}`).textContent = missions.map(mission =>
      `${mission.platoon == null ? "" : `Platoon ${mission.platoon} · `}${mission.kind || "mission"} #${mission.id}:${mission.revision} · ${M.objectiveText(mission)}`
    ).join(" | ") || "No active mission at this tick";

    const unitSummary = (state.units || []).map(u => `#${u.id}:${u.definition}(hp=${Math.round(u.health)})`).join(", ");
    $(`units-${prefix}`).textContent = unitSummary || "No visible own units";

    const selBox = $(`selection-${prefix}`);
    if (pane.selection) {
      const sel = M.select(state, pane.selection);
      selBox.textContent = sel
        ? `Selected ${sel.kind} #${sel.item.id} (${sel.item.definition || sel.item.identity || "unknown"}) · Owner: ${sel.ownership?.owner ?? "unassigned"}`
        : "Selected entity absent at this tick";
    } else {
      selBox.textContent = "Click any unit on this pane to inspect its independent ID/ownership.";
    }
  }

  function renderAll() {
    renderBanner();
    const maxSec = maxDurationSeconds();
    masterSeconds = Math.min(masterSeconds, maxSec);
    $("time-slider").max = String(maxSec);
    $("time-slider").value = String(masterSeconds);
    $("master-clock").textContent = `${formatSec(masterSeconds)} / ${formatSec(maxSec)}`;
    drawPane(panes.left);
    drawPane(panes.right);
  }

  function loadPayload(slot, data) {
    if (!data || typeof data !== "object") throw new Error("Expected a replay JSON object.");
    const next = createPaneState(slot, data, panes[slot].mode);
    panes[slot] = next;
    renderAll();
  }

  function bindPaneControls(prefix) {
    const canvas = $(`canvas-${prefix}`);
    V.bind(canvas, {
      getView: () => ({ map: panes[prefix].data?.map_size || { x: 1, z: 1 }, camera: panes[prefix].camera }),
      update: next => { panes[prefix].camera = next; drawPane(panes[prefix]); },
    });
    canvas.addEventListener("click", e => {
      const pane = panes[prefix];
      if (!pane.data || !pane.lastSnapshot) return;
      const rect = canvas.getBoundingClientRect();
      const proj = V.project(pane.data.map_size, { width: canvas.width, height: canvas.height }, pane.camera);
      const scaleX = canvas.width / (rect.width || canvas.width);
      const scaleY = canvas.height / (rect.height || canvas.height);
      const px = (e.clientX - rect.left) * scaleX;
      const py = (e.clientY - rect.top) * scaleY;
      let hit = null, bestDist = 18;
      for (const u of pane.lastSnapshot.state.units || []) {
        const d = Math.hypot(proj.x(u.position) - px, proj.z(u.position) - py);
        if (d < bestDist) { bestDist = d; hit = { kind: "unit", id: String(u.id) }; }
      }
      pane.selection = hit;
      drawPane(pane);
    });
    $(`mode-${prefix}`).addEventListener("change", e => {
      const pane = panes[prefix];
      pane.mode = e.target.value;
      drawPane(pane);
    });
    $(`reset-cam-${prefix}`).addEventListener("click", () => {
      const pane = panes[prefix];
      if (pane.data) pane.camera = V.fit(pane.data.map_size);
      drawPane(pane);
    });
    let loadGeneration = 0;
    $(`file-${prefix}`).addEventListener("change", async e => {
      const input = e.target, file = input.files?.[0];
      if (!file) return;
      const generation = ++loadGeneration;
      const error = $(`file-error-${prefix}`);
      error.textContent = "";
      try {
        const parsed = JSON.parse(await file.text());
        if (generation === loadGeneration) loadPayload(prefix, parsed);
      } catch (failure) {
        if (generation === loadGeneration) error.textContent = `Unable to load ${file.name || "replay"}: ${failure.message}`;
      } finally {
        if (generation === loadGeneration) input.value = "";
      }
    });
  }

  $("time-slider").addEventListener("input", e => {
    masterSeconds = Math.max(0, Number(e.target.value) || 0);
    renderAll();
  });
  $("sec-back").addEventListener("click", () => {
    masterSeconds = Math.max(0, Number((masterSeconds - 1.0).toFixed(2)));
    renderAll();
  });
  $("sec-fwd").addEventListener("click", () => {
    masterSeconds = Math.min(maxDurationSeconds(), Number((masterSeconds + 1.0).toFixed(2)));
    renderAll();
  });

  bindPaneControls("left");
  bindPaneControls("right");
  renderAll();

  globalThis.ACHCompare = {
    seekSeconds(sec) { masterSeconds = Math.max(0, Math.min(maxDurationSeconds(), Number(sec) || 0)); renderAll(); },
    setMode(slot, mode) { $(`mode-${slot}`).value = mode; panes[slot].mode = mode; renderAll(); },
    loadPayload,
    zoomStep(slot, pointer, delta) {
      const pane = panes[slot];
      if (!pane.data) return;
      const c = $(`canvas-${slot}`);
      pane.camera = V.zoomAt(pane.data.map_size, { width: c.width, height: c.height }, pane.camera, pointer, delta);
      drawPane(pane);
    },
    panStep(slot, dx, dy) {
      const pane = panes[slot];
      if (!pane.data) return;
      const c = $(`canvas-${slot}`);
      pane.camera = V.panBy(pane.data.map_size, { width: c.width, height: c.height }, pane.camera, dx, dy);
      drawPane(pane);
    },
    state() {
      return {
        masterSeconds,
        compatibility: computeCompatibility(panes.left.meta, panes.right.meta),
        left: {
          meta: panes.left.meta,
          camera: panes.left.camera,
          snapshot: panes.left.lastSnapshot,
          timingText: $("timing-left").textContent,
          missionText: $("mission-left").textContent,
        },
        right: {
          meta: panes.right.meta,
          camera: panes.right.camera,
          snapshot: panes.right.lastSnapshot,
          timingText: $("timing-right").textContent,
          missionText: $("mission-right").textContent,
        },
      };
    },
  };
})();
"""


HTML_TEMPLATE = """<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="utf-8" />
<meta name="viewport" content="width=device-width, initial-scale=1" />
<title>ACH Synchronized Replay Comparison</title>
<style>
  :root { color-scheme: dark; font-family: system-ui, sans-serif; background: #0c1017; color: #dbe4f0; }
  body { margin: 0; padding: 14px; background: #0c1017; }
  header { display: flex; flex-wrap: wrap; gap: 10px; align-items: center; justify-content: space-between; margin-bottom: 10px; padding: 10px 14px; background: #141b26; border: 1px solid #263244; border-radius: 8px; }
  .badge { padding: 4px 10px; border-radius: 999px; font-size: 12px; font-weight: 700; letter-spacing: 0.04em; }
  .badge.ok { background: #173a2b; color: #7ae5b1; border: 1px solid #2e7857; }
  .badge.warn { background: #4a2614; color: #ffba82; border: 1px solid #9d5127; }
  .badge.neutral { background: #222c3c; color: #b7c6db; border: 1px solid #3c4d66; }
  .transport { display: flex; flex-wrap: wrap; gap: 10px; align-items: center; padding: 10px 14px; background: #141b26; border: 1px solid #263244; border-radius: 8px; margin-bottom: 12px; }
  .transport input[type="range"] { flex: 1; min-width: 220px; }
  .grid { display: grid; grid-template-columns: repeat(auto-fit, minmax(min(100%, 460px), 1fr)); gap: 12px; }
  .pane { background: #141b26; border: 1px solid #263244; border-radius: 8px; padding: 12px; display: flex; flex-direction: column; gap: 8px; }
  .pane-top { display: flex; flex-wrap: wrap; justify-content: space-between; align-items: center; gap: 8px; }
  canvas { width: 100%; height: auto; background: #11161f; border: 1px solid #2d3b50; border-radius: 6px; cursor: crosshair; }
  .meta, .timing, .mission, .units, .selection { font-size: 12px; line-height: 1.4; padding: 6px 8px; background: #0f151e; border-radius: 5px; border: 1px solid #1f2a3a; }
  .policy { font-size: 13px; font-weight: 600; color: #9bc8ff; }
  .disclaimer { font-size: 12px; color: #9cb0c9; }
  .file-error { color: #ffba82; font-size: 12px; }
  .file-error:empty { display: none; }
  button, select { background: #1e2838; color: #e2ebf5; border: 1px solid #394a64; border-radius: 5px; padding: 4px 9px; cursor: pointer; }
</style>
</head>
<body>
<header>
  <div>
    <strong>ACH Synchronized Two-Replay Comparison</strong>
    <span id="compat-badge" class="badge neutral">LOADING</span>
    <div id="compat-mismatches" class="disclaimer"></div>
  </div>
  <div class="disclaimer">
    Synchronized by native elapsed seconds &amp; tick rate (not frame index). Observational only; never picks a model or manufactures statistics.
  </div>
</header>
<div class="transport">
  <button id="sec-back" type="button">-1.0s</button>
  <button id="sec-fwd" type="button">+1.0s</button>
  <input id="time-slider" type="range" min="0" max="1" step="any" value="0" aria-label="Elapsed replay time" />
  <span id="master-clock" style="font-family: monospace; font-weight: 700;">00:00.0 / 00:00.0</span>
</div>
<div class="grid">
  <section class="pane" id="pane-left">
    <div class="pane-top">
      <strong>Left Replay</strong>
      <div>
        <select id="mode-left" aria-label="Left replay perspective">
          <option value="side0">Side 0 Actor</option>
          <option value="side1">Side 1 Actor</option>
          <option value="referee">Referee World · Side 0 Orders</option>
          <option value="referee1">Referee World · Side 1 Orders</option>
        </select>
        <button id="reset-cam-left" type="button">Reset Zoom</button>
        <input id="file-left" type="file" accept=".json" aria-label="Load left replay JSON" />
      </div>
    </div>
    <div id="file-error-left" class="file-error" role="status"></div>
    <div id="policy-left" class="policy"></div>
    <div id="meta-left" class="meta"></div>
    <div id="view-label-left" class="disclaimer"></div>
    <canvas id="canvas-left" width="640" height="440"></canvas>
    <div id="timing-left" class="timing"></div>
    <div id="mission-left" class="mission"></div>
    <div id="units-left" class="units"></div>
    <div id="selection-left" class="selection"></div>
  </section>
  <section class="pane" id="pane-right">
    <div class="pane-top">
      <strong>Right Replay</strong>
      <div>
        <select id="mode-right" aria-label="Right replay perspective">
          <option value="side0">Side 0 Actor</option>
          <option value="side1">Side 1 Actor</option>
          <option value="referee">Referee World · Side 0 Orders</option>
          <option value="referee1">Referee World · Side 1 Orders</option>
        </select>
        <button id="reset-cam-right" type="button">Reset Zoom</button>
        <input id="file-right" type="file" accept=".json" aria-label="Load right replay JSON" />
      </div>
    </div>
    <div id="file-error-right" class="file-error" role="status"></div>
    <div id="policy-right" class="policy"></div>
    <div id="meta-right" class="meta"></div>
    <div id="view-label-right" class="disclaimer"></div>
    <canvas id="canvas-right" width="640" height="440"></canvas>
    <div id="timing-right" class="timing"></div>
    <div id="mission-right" class="mission"></div>
    <div id="units-right" class="units"></div>
    <div id="selection-right" class="selection"></div>
  </section>
</div>
<script id="ach-compare-data" type="application/json">__ACH_COMPARE_DATA__</script>
<script>__ACH_VIEWPORT_JS__</script>
<script>__ACH_MODEL_JS__</script>
<script>__ACH_COMPARE_JS__</script>
</body>
</html>
"""


def render_comparison_html(
    left: dict[str, Any] | None,
    right: dict[str, Any] | None,
    left_label: str | None = None,
    right_label: str | None = None,
) -> str:
    """Render a standalone offline HTML page embedding shared viewport & model exports."""
    viewport_js = (VIEWER_DIR / "viewport.js").read_text(encoding="utf-8")
    model_js = (VIEWER_DIR / "model.js").read_text(encoding="utf-8")
    bundle = build_comparison_bundle(left, right, left_label, right_label)
    replacements = {
        "__ACH_COMPARE_DATA__": safe_json(bundle),
        "__ACH_VIEWPORT_JS__": viewport_js,
        "__ACH_MODEL_JS__": model_js,
        "__ACH_COMPARE_JS__": COMPARE_JS,
    }
    for placeholder in replacements:
        if HTML_TEMPLATE.count(placeholder) != 1:
            raise ValueError(f"Expected exactly one {placeholder} in template")
    return re.sub("|".join(replacements), lambda match: replacements[match.group()], HTML_TEMPLATE)


def load_replay_json(path: Path) -> dict[str, Any]:
    return json.loads(path.read_text(encoding="utf-8"))


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description="Generate synchronized ACH two-replay comparison HTML.")
    parser.add_argument("--left", type=Path, help="Left replay JSON file")
    parser.add_argument("--right", type=Path, help="Right replay JSON file")
    parser.add_argument("--left-label", type=str, default=None, help="Override left policy/bundle label")
    parser.add_argument("--right-label", type=str, default=None, help="Override right policy/bundle label")
    parser.add_argument("--out", type=Path, required=True, help="New standalone HTML output path")
    args = parser.parse_args(argv)

    left = load_replay_json(args.left) if args.left else None
    right = load_replay_json(args.right) if args.right else None
    html = render_comparison_html(left, right, args.left_label, args.right_label)
    args.out.parent.mkdir(parents=True, exist_ok=True)
    try:
        with args.out.open("x", encoding="utf-8") as output:
            output.write(html)
    except FileExistsError:
        parser.error(f"output already exists: {args.out}; choose a new HTML file")
    print(f"Wrote synchronized comparison page to {args.out}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
