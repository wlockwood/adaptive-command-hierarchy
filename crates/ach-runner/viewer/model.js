/* Pure, time-indexed presentation model. No controllers run in the inspector. */
(function (root) {
  "use strict";
  const stateIndexes = new WeakMap();
  const id = value => String(value);
  function before(items, tick) {
    let low = 0, high = items.length;
    while (low < high) {
      const middle = (low + high) >>> 1;
      if (items[middle].tick <= tick) low = middle + 1;
      else high = middle;
    }
    return low;
  }
  function latest(items, tick) { return items[before(items, tick) - 1] || null; }
  function append(map, key, value) {
    if (!map.has(key)) map.set(key, []);
    map.get(key).push(value);
  }
  const missionKey = mission => mission ? `${mission.id}:${mission.revision}` : "";
  function parsePlatoonPlan(detail) {
    let value;
    try { value = typeof detail === "string" ? JSON.parse(detail) : detail; }
    catch { return null; }
    const record = item => item !== null && typeof item === "object" && !Array.isArray(item);
    const optionalText = item => item == null || typeof item === "string";
    if (!record(value) || !record(value.mission) || typeof value.mission.id !== "string" ||
        !(typeof value.mission.revision === "string" || Number.isInteger(value.mission.revision)) ||
        typeof value.plan !== "string" || typeof value.stage !== "string" ||
        !Number.isFinite(value.started) || !Number.isFinite(value.stage_started) ||
        !optionalText(value.requested) || !optionalText(value.pending) ||
        typeof value.rationale !== "string" || !Array.isArray(value.squads)) return null;
    const squads = [];
    for (const squad of value.squads) {
      if (!record(squad) || typeof squad.squad !== "string" || typeof squad.role !== "string" ||
          !record(squad.anchor) || !Number.isFinite(squad.anchor.x) || !Number.isFinite(squad.anchor.z) ||
          !optionalText(squad.target) || !optionalText(squad.target_state) || !optionalText(squad.mode) ||
          !Number.isInteger(squad.units) || squad.units < 0) return null;
      squads.push({ squad: squad.squad, role: squad.role, anchor: { x: squad.anchor.x, z: squad.anchor.z },
        target: squad.target ?? null, target_state: squad.target_state ?? null, mode: squad.mode ?? null, units: squad.units });
    }
    return { mission: { id: value.mission.id, revision: value.mission.revision }, plan: value.plan, stage: value.stage,
      started: value.started, stage_started: value.stage_started, requested: value.requested ?? null,
      pending: value.pending ?? null, squads, rationale: value.rationale };
  }
  function objectiveText(mission) {
    const goal = mission?.success;
    if (!goal) return "Not recorded";
    if (goal.kind === "protect_until") return `Protect unit ${goal.target} through tick ${goal.tick}`;
    if (goal.kind === "destroy") return `Destroy unit ${goal.target} by tick ${mission.deadline}`;
    if (goal.kind === "occupy_until") return `Maintain uncontested control through tick ${goal.tick}`;
    if (goal.kind === "reach") return `Reach the destination${goal.region?.radius == null ? "" : ` area (radius ${goal.region.radius})`} by tick ${mission.deadline}`;
    if (goal.kind === "attrition") return `Inflict ${goal.min_enemy_losses} enemy combat loss(es) in the objective region by tick ${mission.deadline}`;
    return goal.kind.replaceAll("_", " ");
  }
  // This is the training survival floor, not the raw Reach condition or a
  // complete learned-model qualification. Call only with a known initial force.
  function withdrawalSurvival(outcome, initial) {
    if (outcome?.mission !== "withdraw" || !Number.isInteger(initial) || initial <= 0 || !Number.isInteger(outcome.surviving_units) || outcome.surviving_units < 0) return null;
    const surviving = outcome.surviving_units;
    return { initial, surviving, fraction: Math.min(1, surviving / initial), passed: surviving * 4 >= initial * 3 };
  }
  function launchCounts(unit) {
    const counts = unit.shots_fired;
    return Array.isArray(counts) && counts.every(value => Number.isSafeInteger(value) && value >= 0) ? counts : null;
  }
  function launchHistory(frames, unitsAt) {
    const history = new Map();
    let previous = new Map();
    for (const frame of frames) {
      const current = new Map();
      for (const unit of unitsAt(frame)) {
        const key = id(unit.id), counts = launchCounts(unit), prior = previous.get(key);
        // A first positive sample is only a baseline. Require the same weapon
        // slots in consecutive frames before treating a counter as an increase.
        if (counts && prior && counts.length === prior.length && counts.some((count, weapon) => count > prior[weapon])) {
          append(history, key, { tick: frame.tick });
        }
        current.set(key, counts);
      }
      previous = current;
    }
    return history;
  }
  function launchEvidence(units, history, frameTick, tick) {
    return Object.fromEntries(units.map(unit => {
      const counts = launchCounts(unit);
      const lastTick = counts ? latest(history.get(id(unit.id)) || [], frameTick)?.tick ?? null : null;
      return [id(unit.id), { counts, total: counts ? counts.reduce((sum, value) => sum + value, 0) : null,
        lastTick, recent: lastTick !== null && tick - lastTick >= 0 && tick - lastTick <= 6 }];
    }));
  }
  // Referee-only neutral native features. A recording without the field has
  // not recorded them; that is never the same as a map with no features.
  const FEATURE_KINDS = ["map_feature", "wreck", "heap", "unclassified"];
  const finite = value => typeof value === "number" && Number.isFinite(value);
  const wholeTick = value => Number.isInteger(value) && value >= 0;
  const record = value => value !== null && typeof value === "object" && !Array.isArray(value);
  function validFeature(item) {
    if (!record(item) || typeof item.id !== "string" || !/^[0-9]+$/.test(item.id) || !FEATURE_KINDS.includes(item.kind) ||
        typeof item.definition !== "string" || !record(item.position) || !finite(item.position.x) || !finite(item.position.z) ||
        !wholeTick(item.first_tick) || !finite(item.max_health) || typeof item.blocks_movement !== "boolean" || typeof item.blocks_fire !== "boolean" ||
        !Array.isArray(item.health) || !item.health.length || item.health.some(sample => !record(sample) || !wholeTick(sample.tick) || !finite(sample.health))) return false;
    if (item.removal != null && (!record(item.removal) || !wholeTick(item.removal.tick) || item.removal.tick <= item.first_tick)) return false;
    if (item.health[0].tick !== item.first_tick || item.health.some((sample, index) =>
      (index > 0 && sample.tick <= item.health[index - 1].tick) ||
      (item.removal != null && sample.tick >= item.removal.tick))) return false;
    const box = item.footprint;
    if (box != null && (!record(box) || ![box.min_x, box.min_z, box.max_x, box.max_z].every(finite) || box.min_x > box.max_x || box.min_z > box.max_z)) return false;
    if (item.radius != null && (!finite(item.radius) || item.radius < 0)) return false;
    return box != null || item.radius != null;
  }
  function prepareFeatures(data) {
    if (!Array.isArray(data.neutral_features)) return { recorded: false, items: [], rejected: 0 };
    const items = data.neutral_features.filter(validFeature);
    return { recorded: true, items, rejected: data.neutral_features.length - items.length };
  }
  function featuresAt(features, tick) {
    if (!features.recorded) return { recorded: false, tick, present: [], removed: [], rejected: 0 };
    const present = [], removed = [];
    for (const item of features.items) {
      if (item.first_tick > tick) continue;
      if (item.removal && item.removal.tick <= tick) {
        removed.push({ id: item.id, kind: item.kind, definition: item.definition, tick: item.removal.tick, cause: item.removal.cause ?? "unclassified" });
      } else present.push({ ...item, current_health: latest(item.health, tick).health });
    }
    removed.sort((a, b) => a.tick - b.tick);
    return { recorded: true, tick, present, removed, rejected: features.rejected };
  }
  function prepare(data) {
    if (data.schema_version !== 1 || !Array.isArray(data.frames) || !data.frames.length) throw new Error("Unsupported or empty inspector recording.");
    const sides = [0, 1].map(() => ({ records: [], missions: [], ownership: [], squads: new Map(), reports: new Map(), plans: new Map(), commands: new Map(), results: new Map(), events: [] }));
    const decisions = [...(data.decisions || [])].sort((a, b) => a.tick - b.tick);
    for (const record of decisions) {
      const side = sides[record.side];
      if (!side) continue;
      const tick = record.tick;
      side.records.push(record);
      if (record.mission) side.missions.push({ tick, value: record.mission });
      if (Array.isArray(record.ownership)) side.ownership.push({ tick, value: record.ownership });
      for (const report of record.reports || []) append(side.reports, missionKey(report.mission), { tick, value: report });
      for (const squad of record.squads || []) append(side.squads, id(squad.squad), { tick, value: squad });
      for (const proposal of record.issued || []) {
        const unit = proposal.command?.unit ?? proposal.command?.factory;
        if (unit != null) append(side.commands, id(unit), { ...proposal, tick });
      }
      for (const result of record.feedback?.commands || []) append(side.results, id(result.proposal), { ...result, tick });
      for (const event of record.events || []) {
        side.events.push({ ...event, tick, side: record.side, category: "decision" });
        if (String(event.tier).toLowerCase() === "platoon" && event.event === "platoon_plan" &&
            (event.side == null || event.side === record.side)) {
          const report = parsePlatoonPlan(event.detail);
          if (report) append(side.plans, missionKey(report.mission), { tick, value: report });
        }
      }
      for (const ack of record.order_acks || []) side.events.push({ tick, side: record.side, tier: "operations", event: "order_ack", category: "acknowledgement", detail: JSON.stringify(ack) });
      for (const closure of record.closures || []) side.events.push({ tick, side: record.side, tier: "operations", event: "mission_closed", category: "report", detail: JSON.stringify(closure) });
      for (const production of record.feedback?.production || []) {
        // Progress is available in decisions; the event feed keeps discrete changes readable.
        if (production.kind !== "progress") side.events.push({ tick, side: record.side, tier: "quartermaster", event: `production_${production.kind}`, category: "production", detail: JSON.stringify(production) });
      }
      for (const result of record.feedback?.commands || []) side.events.push({ tick, side: record.side, tier: "unit", event: result.accepted ? "command_accepted" : "command_rejected", category: "command", detail: JSON.stringify(result) });
      for (const destruction of record.feedback?.destructions || []) side.events.push({
        tick, side: record.side, tier: "platoon", event: "witnessed_destruction", category: "observation",
        unit: id(destruction.victim),
        detail: `LOS witnessed destruction of ${id(destruction.victim)} (${destruction.role}); event tick ${destruction.tick}`
      });
    }
    const frames = [...data.frames].sort((a, b) => a.tick - b.tick);
    const launches = {
      referee: launchHistory(frames, frame => frame.referee.units),
      actors: [0, 1].map(side => launchHistory(frames, frame => frame.actors.find(actor => actor.side === side)?.units || []))
    };
    return { data, frames, sides, launches, features: prepareFeatures(data) };
  }
  function contactView(contact) {
    return { id: id(contact.id), position: contact.position, identity: contact.identity ?? null, health_fraction: contact.health_fraction ?? null, visibility: contact.visibility, age_seconds: contact.age_seconds, position_error: contact.position_error };
  }
  function hierarchy(units, ownership, squads) {
    const groups = new Map();
    for (const squad of squads) {
      // ACH runtime controller IDs: Strategy 1, Operations 2, QM 3, Platoon 10,
      // squad controller = 10 + squad ID. BigInt preserves u64 identifiers.
      const owner = (BigInt(squad.squad) + 10n).toString();
      groups.set(owner, { id: id(squad.squad), owner, report: squad, units: [] });
    }
    const quartermaster = { owner: "3", units: [] }, unassigned = [];
    const owners = new Map(ownership.map(value => [id(value.unit), value]));
    for (const unit of units) {
      const record = owners.get(id(unit.id));
      const member = { ...unit, ownership: record || null };
      if (!record) { unassigned.push(member); continue; }
      const owner = id(record.owner);
      if (owner === "3") { quartermaster.units.push(member); continue; }
      if (!groups.has(owner)) {
        const number = BigInt(owner);
        groups.set(owner, { id: number > 10n ? (number - 10n).toString() : null, owner, report: null, units: [] });
      }
      groups.get(owner).units.push(member);
    }
    return { quartermaster, squads: [...groups.values()], unassigned };
  }
  function snapshot(prepared, requestedTick, mode, brainSide) {
    const data = prepared.data;
    const tick = Math.max(0, Math.min(data.final_tick, Number(requestedTick) || 0));
    const referee = mode === "referee";
    const side = referee ? (Number(brainSide) === 1 ? 1 : 0) : (mode === "side1" ? 1 : 0);
    const index = prepared.sides[side];
    const frame = latest(prepared.frames, tick) || prepared.frames[0];
    const actor = frame.actors.find(value => value.side === side);
    const ownUnits = actor?.units || [];
    const mission = latest(index.missions, tick)?.value || null;
    const report = latest(index.reports.get(missionKey(mission)) || [], tick)?.value || null;
    const platoonPlan = mission ? latest(index.plans.get(missionKey(mission)) || [], tick)?.value || null : null;
    const ownership = latest(index.ownership, tick)?.value || [];
    // Some old fixtures omit assignment; membership is still grounded in ownership.
    const currentSquads = [...index.squads.values()].map(history => latest(history, tick)?.value).filter(value => value && (!value.assignment || missionKey(value.assignment) === missionKey(mission)));
    const state = { tick, frame: { tick: frame.tick }, side, referee, mode, ownUnits,
      units: referee ? frame.referee.units : ownUnits,
      launches: launchEvidence(referee ? frame.referee.units : ownUnits,
        referee ? prepared.launches.referee : prepared.launches.actors[side], frame.tick, tick),
      // Neutral native geometry is referee truth: actor modes receive null, never an empty list.
      features: referee ? featuresAt(prepared.features, frame.tick) : null,
      contacts: referee ? [] : (actor?.contacts || []).map(contactView),
      resources: actor?.resources || null, mission, report, ownership, platoonPlan,
      record: latest(index.records, tick), hierarchy: hierarchy(ownUnits, ownership, currentSquads),
      events: index.events.slice(0, before(index.events, tick)),
      summary: referee && tick === data.final_tick ? data.summary : null
    };
    stateIndexes.set(state, index);
    return state;
  }
  function select(state, selection) {
    if (!selection) return null;
    if (selection.kind === "feature") {
      const feature = state.features?.present.find(value => id(value.id) === id(selection.id));
      return feature ? { kind: "feature", item: feature, command: null, result: null, ownership: null, launches: null } : null;
    }
    if (!["unit", "contact"].includes(selection.kind)) return null;
    const item = (selection.kind === "unit" ? state.units : state.contacts).find(value => id(value.id) === id(selection.id));
    if (!item) return null;
    const owned = selection.kind === "unit" && item.side === state.side;
    const index = stateIndexes.get(state);
    const command = owned ? latest(index.commands.get(id(item.id)) || [], state.tick) : null;
    const result = command ? latest(index.results.get(id(command.id)) || [], state.tick) : null;
    const ownership = owned ? state.ownership.find(value => id(value.unit) === id(item.id)) || null : null;
    return { kind: selection.kind, item, command, result, ownership,
      launches: selection.kind === "unit" ? state.launches[id(item.id)] : null };
  }
  function reconcileSelection(selection, previousContext, context, state) {
    return previousContext === context && select(state, selection) ? selection : null;
  }
  function filterEvents(events, tier = "all", text = "") {
    const query = text.toLowerCase().trim();
    return events.filter(event => (tier === "all" || event.tier === tier) && (!query || `${event.event} ${event.detail} ${event.unit ?? ""}`.toLowerCase().includes(query)));
  }
  const api = { prepare, snapshot, select, reconcileSelection, filterEvents, before, objectiveText, withdrawalSurvival };
  root.ACHModel = api;
  if (typeof module !== "undefined" && module.exports) module.exports = api;
})(globalThis);
