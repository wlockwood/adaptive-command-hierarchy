/* Synthetic demonstration data for the annotation sidecar. Every identity, hash, unit and
 * decision below is invented for this fixture; it is not derived from any real replay, bundle,
 * policy or run. Used by annotations.test.js, demo.html and the checked-in v1 sidecar fixture. */
(function (root) {
  "use strict";
  const A = typeof require === "function" ? require("../../annotations.js") : root.ACHAnnotations;

  const replay = { name: "synthetic-demo-replay", seed: 7, ticks_per_second: 30, final_tick: 3000, capture_mode: "synthetic_fixture" };
  const declared = {
    replay: { id: "synthetic-replay-0001", sha256: "0123456789abcdef".repeat(4) },
    bundle: { id: "synthetic-bundle-A", version: "1.0.0", sha256: "fedcba9876543210".repeat(4) },
    policy: { id: "synthetic-policy-v3", version: "3", sha256: "00112233445566778899aabbccddeeff".repeat(2) }
  };
  const events = [
    { tick: 600, side: 0, platoon: "2", tier: "platoon", event: "platoon_plan", category: "decision", detail: "synthetic plan: escort to ridge" },
    { tick: 1200, side: 0, platoon: "2", tier: "squad", event: "mode_change", category: "decision", detail: "synthetic: advance -> hold" },
    { tick: 1800, side: 0, platoon: "2", tier: "operations", event: "mission_report", category: "report", detail: "Blocked: synthetic path obstruction" },
    { tick: 2400, side: 0, platoon: "3", tier: "platoon", event: "platoon_plan", category: "decision", detail: "synthetic plan: withdraw" }
  ];
  const missions = { "2": { id: "m-synthetic-7", revision: 3 }, "3": { id: "m-synthetic-9", revision: "r1" } };
  /** Minimal stand-in for a viewer snapshot: only the fields the annotation model reads. */
  function viewerContext(tick, mode, unit, platoonId) {
    return {
      tick, mode, platoonId: platoonId ?? null,
      selection: unit == null ? null : { kind: "unit", id: unit },
      state: { tick, mission: platoonId ? missions[platoonId] ?? null : null, selectedPlatoon: platoonId ?? null, events: events.filter(e => e.tick <= tick) }
    };
  }
  const identity = () => A.identityFromReplay(replay, declared);
  /** Deterministic sidecar covering every judgment type, both views and the observation boundary. */
  function buildDemoSidecar() {
    const id = identity(), at = "2026-11-13T09:00:00Z";
    const ctx = (tick, mode, unit, platoon, index) => {
      const c = A.contextFromViewer(viewerContext(tick, mode, unit, platoon));
      return { tick, view: c.view, actor_side: c.actor_side, subject: c.subject, decision: c.decisions[index ?? 0] ?? null };
    };
    const make = (n, tick, mode, unit, platoon, extra, index) => A.createAnnotation({
      annotation_id: `demo-${n}`, created_at: at, identity: id, ...ctx(tick, mode, unit, platoon, index), ...extra
    });
    const annotations = [
      make(1, 1250, "side0", "4411", "2", {
        responsible_tier: "squad", finding: "wrong_mode", judgment: "preference", reason: "Held while the objective required advancing; an advance mode was in the recorded candidates.",
        confidence: "medium", ratings: { effectiveness: 2, efficiency: 3, sanity: 4 },
        preferred_alternative: { kind: "mode", label: "advance", candidate_ref: "mode:advance", legality: "recorded_candidate" },
        notes: [{ origin: "actor_view", actor_knowledge: "known", text: "A contact was listed 400 units ahead with radar-only visibility." }]
      }),
      make(2, 1850, "side0", "4412", "2", {
        responsible_tier: "platoon", judgment: "unusual_but_effective", reason: "Unconventional detour kept the escort alive and still met the deadline.",
        confidence: "high", ratings: { effectiveness: 5, efficiency: 4, sanity: 3 }
      }),
      make(3, 1850, "side0", null, "2", {
        responsible_tier: "operations", judgment: "tie", reason: "Both branches reach the objective with similar cost; no clear preference.",
        confidence: "low", ratings: { effectiveness: 3, efficiency: 3, sanity: 3 },
        comparison: { relation: "tie", other: { label: "sibling branch from the same initial situation", tick: null } }
      }, 1),
      make(4, 2450, "side0", null, "3", {
        responsible_tier: "platoon", judgment: "cannot_judge", reason: "Withdrawal reason depends on information the recording does not show.",
        confidence: "low", ratings: { effectiveness: "cannot_judge", efficiency: "cannot_judge", sanity: "cannot_judge" }
      }),
      make(5, 1250, "referee", "4411", "2", {
        responsible_tier: "squad", finding: "missing_information", judgment: "rating",
        reason: "Debug view: the hold was sensible only if the hidden threat were known, which the actor could not see.",
        confidence: "medium", ratings: { effectiveness: 2, efficiency: null, sanity: 2 }, authorized_sacrifice: true,
        notes: [{ origin: "referee_view", actor_knowledge: "unknown", text: "Synthetic hidden artillery battery at (1800, 900) was never disclosed to side 0." }]
      })
    ];
    return A.createSidecar(id, annotations);
  }
  const api = { replay, declared, events, missions, viewerContext, identity, buildDemoSidecar, exportedAt: "2026-11-13T09:30:00Z" };
  root.ACHAnnotationDemo = api;
  if (typeof module !== "undefined" && module.exports) module.exports = api;
})(globalThis);
