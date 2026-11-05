/* Pure, time-indexed presentation model. No controllers run in the inspector. */
(function (root) {
  "use strict";
  const stateIndexes = new WeakMap();
  const id = value => String(value);
  const PULSE_TICKS = 6;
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
        lastTick, recent: pulseRecent(lastTick, tick) }];
    }));
  }
  function pulseRecent(lastTick, tick) {
    return lastTick !== null && tick - lastTick >= 0 && tick - lastTick <= PULSE_TICKS;
  }
  function healthSample(unit, tick) {
    return unit.active !== false && Number.isFinite(unit.health) && unit.health >= 0 &&
      Number.isFinite(unit.max_health) && unit.max_health > 0 && unit.health <= unit.max_health
      ? { health: unit.health, maximum: unit.max_health, definition: unit.definition, tick } : null;
  }
  function contactHealthSample(contact, tick) {
    return contact.visibility === "line_of_sight" && typeof contact.identity === "string" && contact.identity.length > 0 &&
      Number.isFinite(contact.health_fraction) && contact.health_fraction >= 0 && contact.health_fraction <= 1
      ? { health: contact.health_fraction, maximum: 1, definition: contact.identity, tick } : null;
  }
  function damageHistory(frames, unitsAt, sampleAt = healthSample) {
    const history = new Map();
    let previous = new Map();
    for (const frame of frames) {
      const current = new Map();
      for (const unit of unitsAt(frame)) {
        const key = id(unit.id), sample = sampleAt(unit, frame.tick), prior = previous.get(key);
        // Compare only continuous observations of the same physical unit.
        // A drop is net observed HP loss, not an attributed native hit event.
        if (sample && prior && prior.maximum === sample.maximum && prior.definition === sample.definition && sample.health < prior.health) {
          append(history, key, { tick: frame.tick, fromTick: prior.tick, amount: prior.health - sample.health });
        } else if (!sample || !prior || prior.maximum !== sample.maximum || prior.definition !== sample.definition) {
          append(history, key, { tick: frame.tick, reset: true });
        }
        current.set(key, sample);
      }
      previous = current;
    }
    return history;
  }
  function damageEvidence(units, history, frameTick, tick, sampleAt = healthSample) {
    return Object.fromEntries(units.map(unit => {
      const candidate = sampleAt(unit, frameTick) ? latest(history.get(id(unit.id)) || [], frameTick) : null;
      const event = candidate?.reset ? null : candidate;
      return [id(unit.id), { lastTick: event?.tick ?? null, fromTick: event?.fromTick ?? null,
        amount: event?.amount ?? null, recent: pulseRecent(event?.tick ?? null, tick) }];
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
  function prepareBattlefield(data) {
    const t = data.battlefield;
    if (t == null) return { recorded: false, valid: false, error: "Public terrain not recorded" };
    const invalid = () => ({ recorded: true, valid: false, error: "Invalid public battlefield grids; terrain display disabled" });
    const dimensions = g => Number.isInteger(g?.cols) && g.cols > 0 && Number.isInteger(g.rows) && g.rows > 0 && g.cols * g.rows <= 4194304;
    const positive = n => finite(n) && n > 0;
    if (t.schema_version !== 1 || !positive(t.width) || !positive(t.depth) ||
        t.width !== data.map_size.x || t.depth !== data.map_size.z || !finite(t.water_level) ||
        typeof t.map_name !== "string" || typeof t.content_hash !== "string") return invalid();
    const h = t.heights;
    if (!dimensions(h) || !finite(h.origin_x) || !finite(h.origin_z) || !positive(h.step_x) || !positive(h.step_z) ||
        !finite(h.offset) || !positive(h.scale) || !Array.isArray(h.samples) || h.samples.length !== h.cols * h.rows ||
        h.samples.some(n => !Number.isInteger(n) || n < 0 || n > 65535)) return invalid();
    const names = new Set();
    let cells = h.samples.length;
    if (!Array.isArray(t.passability) || t.passability.some(g => {
      cells += (g?.cols || 0) * (g?.rows || 0);
      if (!dimensions(g) || typeof g.movement_class !== "string" || !g.movement_class || names.has(g.movement_class) ||
          !positive(g.cell_size_x) || !positive(g.cell_size_z) || Math.abs(g.cols * g.cell_size_x - t.width) > 0.01 ||
          Math.abs(g.rows * g.cell_size_z - t.depth) > 0.01 || !Array.isArray(g.passable) ||
          g.passable.length !== g.cols * g.rows || g.passable.some(v => typeof v !== "boolean")) return true;
      names.add(g.movement_class); return false;
    }) || cells > 4194304 || !Array.isArray(t.metal_nodes) || t.metal_nodes.some(n =>
      !finite(n?.x) || !finite(n.y) || !finite(n.z) || !finite(n.yield_value) || n.yield_value < 0 ||
      n.x < 0 || n.z < 0 || n.x > t.width || n.z > t.depth)) return invalid();
    const values = Float64Array.from(h.samples, n => h.offset + n * h.scale);
    let minimum = Infinity, maximum = -Infinity;
    for (const value of values) { if (!finite(value)) return invalid(); minimum = Math.min(minimum, value); maximum = Math.max(maximum, value); }
    return { recorded: true, valid: true, map_name: t.map_name, content_hash: t.content_hash,
      width: t.width, depth: t.depth, water_level: t.water_level,
      heights: { cols: h.cols, rows: h.rows, origin_x: h.origin_x, origin_z: h.origin_z, step_x: h.step_x, step_z: h.step_z, values, minimum, maximum },
      passability: t.passability.map(g => ({ movement_class: g.movement_class, cols: g.cols, rows: g.rows,
        cell_size_x: g.cell_size_x, cell_size_z: g.cell_size_z, passable: g.passable })),
      metal_nodes: t.metal_nodes.map(n => ({ x: n.x, y: n.y, z: n.z, yield_value: n.yield_value })),
      continuous_metal_present: t.continuous_metal_present === true };
  }
  function terrainHeight(terrain, x, z) {
    if (!terrain?.valid || !finite(x) || !finite(z)) return null;
    const h = terrain.heights, fx = Math.max(0, Math.min(h.cols - 1, (x - h.origin_x) / h.step_x)),
      fz = Math.max(0, Math.min(h.rows - 1, (z - h.origin_z) / h.step_z)), col = Math.floor(fx), row = Math.floor(fz),
      nextCol = Math.min(col + 1, h.cols - 1), nextRow = Math.min(row + 1, h.rows - 1), tx = fx - col, tz = fz - row;
    const top = h.values[row * h.cols + col] * (1 - tx) + h.values[row * h.cols + nextCol] * tx,
      bottom = h.values[nextRow * h.cols + col] * (1 - tx) + h.values[nextRow * h.cols + nextCol] * tx;
    return top * (1 - tz) + bottom * tz;
  }
  function terrainPassable(terrain, movementClass, x, z) {
    const layer = terrain?.valid && terrain.passability.find(g => g.movement_class === movementClass);
    if (!layer || !finite(x) || !finite(z) || x < 0 || z < 0) return null;
    const col = Math.floor(x / layer.cell_size_x), row = Math.floor(z / layer.cell_size_z);
    return col < layer.cols && row < layer.rows ? layer.passable[row * layer.cols + col] : null;
  }
  const stringId = value => typeof value === "string" && value.length > 0;
  function teamRecord(envelope) {
    const team = envelope.team;
    if (!record(team) || team.tick !== envelope.tick || team.side !== envelope.side || !Array.isArray(team.platoons) ||
        !Array.isArray(team.assignments) || !Array.isArray(team.operations) || !Array.isArray(team.transfers)) return null;
    const counts = new Map();
    for (const child of team.platoons) if (stringId(child?.platoon)) counts.set(child.platoon, (counts.get(child.platoon) || 0) + 1);
    const platoons = team.platoons.filter(child => record(child) && stringId(child.platoon) && counts.get(child.platoon) === 1 &&
      record(child.decision) && child.decision.tick === envelope.tick && child.decision.side === envelope.side && child.decision.team == null &&
      (child.decision.mission == null || record(child.decision.mission) && stringId(child.decision.mission.id) &&
        (stringId(child.decision.mission.revision) || Number.isInteger(child.decision.mission.revision))) &&
      ["order_acks", "closures"].every(key => child.decision[key] == null || Array.isArray(child.decision[key])) &&
      ["reports", "squads", "events", "ownership"].every(key => Array.isArray(child.decision[key])));
    const known = new Set(platoons.map(child => child.platoon)), units = new Map();
    for (const item of team.assignments) if (stringId(item?.unit)) units.set(item.unit, (units.get(item.unit) || 0) + 1);
    const assignments = team.assignments.filter(item => record(item) && stringId(item.unit) && units.get(item.unit) === 1 &&
      (item.platoon === null || stringId(item.platoon) && known.has(item.platoon)) &&
      ["assigned", "reserve", "transferring", "lost"].includes(item.state) &&
      (item.state !== "assigned" || item.platoon !== null) && (item.state !== "reserve" || item.platoon === null));
    const transfers = team.transfers.filter(item => record(item) && stringId(item.unit) &&
      [item.from, item.to].every(value => value === null || stringId(value)) &&
      stringId(item.old_owner) && stringId(item.new_owner) && wholeTick(item.tick) && item.tick <= envelope.tick &&
      [item.old_epoch, item.new_epoch].every(value => typeof value === "string" ? /^[0-9]+$/.test(value) : Number.isSafeInteger(value) && value >= 0));
    return { ...team, platoons, assignments, transfers };
  }
  function indexPlatoon(index, child, tick, side) {
    const decision = child.decision;
    for (const report of decision.reports) if (record(report)) append(index.reports, missionKey(report.mission), { tick, value: report });
    for (const squad of decision.squads) if (record(squad) && stringId(squad.squad)) append(index.squads, squad.squad, { tick, value: squad });
    for (const event of decision.events) {
      if (!record(event) || event.side != null && event.side !== side) continue;
      index.events.push({ ...event, tick, side, platoon: child.platoon, category: "decision" });
      if (String(event.tier).toLowerCase() === "platoon" && event.event === "platoon_plan") {
        const plan = parsePlatoonPlan(event.detail);
        if (plan) append(index.plans, missionKey(plan.mission), { tick, value: plan });
      }
    }
    for (const ack of decision.order_acks || []) index.events.push({ tick, side, platoon: child.platoon, tier: "operations", event: "order_ack", category: "acknowledgement", detail: JSON.stringify(ack) });
    for (const closure of decision.closures || []) index.events.push({ tick, side, platoon: child.platoon, tier: "operations", event: "mission_closed", category: "report", detail: JSON.stringify(closure) });
  }
  function prepare(data) {
    if (data.schema_version !== 1 || !Array.isArray(data.frames) || !data.frames.length) throw new Error("Unsupported or empty inspector recording.");
    const sides = [0, 1].map(() => ({ records: [], missions: [], ownership: [], squads: new Map(), reports: new Map(), plans: new Map(), commands: new Map(), results: new Map(), events: [], teams: new Map(), platoons: new Map() }));
    const decisions = [...(data.decisions || [])].sort((a, b) => a.tick - b.tick);
    for (const record of decisions) {
      const side = sides[record.side];
      if (!side) continue;
      const tick = record.tick;
      side.records.push(record);
      const team = teamRecord(record);
      if (team) {
        side.teams.set(record, team);
        for (const child of team.platoons) {
          if (!side.platoons.has(child.platoon)) side.platoons.set(child.platoon, { reports: new Map(), squads: new Map(), plans: new Map(), events: [] });
          const index = side.platoons.get(child.platoon), start = index.events.length;
          indexPlatoon(index, child, tick, record.side);
          side.events.push(...index.events.slice(start));
        }
        for (const event of team.operations) if (event && (event.side == null || event.side === record.side) &&
          !(record.events || []).some(value => JSON.stringify(value) === JSON.stringify(event))) {
          side.events.push({ ...event, tick, side: record.side, category: "decision" });
        }
      }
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
    const damage = {
      referee: damageHistory(frames, frame => frame.referee.units),
      actors: [0, 1].map(side => damageHistory(frames, frame => frame.actors.find(actor => actor.side === side)?.units || []))
    };
    const contactDamage = [0, 1].map(side => damageHistory(frames,
      frame => frame.actors.find(actor => actor.side === side)?.contacts || [], contactHealthSample));
    return { data, frames, sides, launches, damage, contactDamage, battlefield: prepareBattlefield(data), features: prepareFeatures(data) };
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
  function teamHierarchy(units, ownership, squads, child) {
    const bindings = Array.isArray(child.squad_owners) ? child.squad_owners.filter(value => record(value) && stringId(value.squad) && stringId(value.owner)) : [];
    // Ambiguous bindings are deliberately unbound; controller IDs carry no local squad arithmetic.
    const boundOwner = squad => {
      const matches = bindings.filter(value => value.squad === squad);
      return matches.length === 1 && bindings.filter(value => value.owner === matches[0].owner).length === 1 ? matches[0].owner : null;
    };
    const groups = squads.map(squad => ({ id: squad.squad, owner: boundOwner(squad.squad), report: squad, units: [] }));
    const scout = { owner: stringId(child.scout_owner) ? child.scout_owner : null, units: [] }, unassigned = [];
    const owners = new Map(ownership.filter(value => record(value) && stringId(value.unit) && stringId(value.owner)).map(value => [value.unit, value]));
    for (const unit of units) {
      const token = owners.get(id(unit.id)), member = { ...unit, ownership: token || null };
      if (!token) { unassigned.push(member); continue; }
      if (scout.owner !== null && token.owner === scout.owner) { scout.units.push(member); continue; }
      let group = groups.find(value => value.owner === token.owner);
      if (!group) { group = { id: null, owner: token.owner, report: null, units: [] }; groups.push(group); }
      group.units.push(member);
    }
    return { quartermaster: { owner: "3", units: [] }, squads: groups, scout, unassigned };
  }
  function teamSnapshot(index, team, tick, ownUnits) {
    const assignments = team.assignments, members = new Map(assignments.map(value => [value.unit, value]));
    const platoons = team.platoons.map(child => {
      const history = index.platoons.get(child.platoon), mission = child.decision.mission || null;
      const report = latest(history.reports.get(missionKey(mission)) || [], tick)?.value || null;
      const platoonPlan = latest(history.plans.get(missionKey(mission)) || [], tick)?.value || null;
      const squads = [...history.squads.values()].map(items => latest(items, tick)?.value)
        .filter(value => value && (!value.assignment || missionKey(value.assignment) === missionKey(mission)));
      const units = ownUnits.filter(unit => members.get(id(unit.id))?.state === "assigned" && members.get(id(unit.id)).platoon === child.platoon);
      return { id: child.platoon, mission, report, platoonPlan, units,
        hierarchy: teamHierarchy(units, child.decision.ownership, squads, child) };
    });
    return { platoons, assignments, transfers: team.transfers,
      reserve: ownUnits.filter(unit => members.get(id(unit.id))?.state === "reserve"),
      transferring: ownUnits.filter(unit => members.get(id(unit.id))?.state === "transferring"),
      lost: assignments.filter(value => value.state === "lost") };
  }
  function snapshot(prepared, requestedTick, mode, brainSide, platoonId = null) {
    const data = prepared.data;
    const tick = Math.max(0, Math.min(data.final_tick, Number(requestedTick) || 0));
    const referee = mode === "referee";
    const side = referee ? (Number(brainSide) === 1 ? 1 : 0) : (mode === "side1" ? 1 : 0);
    const index = prepared.sides[side];
    const frame = latest(prepared.frames, tick) || prepared.frames[0];
    const actor = frame.actors.find(value => value.side === side);
    const ownUnits = actor?.units || [];
    const currentRecord = latest(index.records, tick);
    const teamRecord = index.teams.get(currentRecord);
    const team = teamRecord ? teamSnapshot(index, teamRecord, tick, ownUnits) : null;
    const selected = team?.platoons.find(value => value.id === platoonId) || null;
    const mission = latest(index.missions, tick)?.value || null;
    const report = latest(index.reports.get(missionKey(mission)) || [], tick)?.value || null;
    const platoonPlan = mission ? latest(index.plans.get(missionKey(mission)) || [], tick)?.value || null : null;
    const ownership = latest(index.ownership, tick)?.value || [];
    // Some old fixtures omit assignment; membership is still grounded in ownership.
    const currentSquads = [...index.squads.values()].map(history => latest(history, tick)?.value).filter(value => value && (!value.assignment || missionKey(value.assignment) === missionKey(mission)));
    const state = { tick, frame: { tick: frame.tick }, side, referee, mode, ownUnits,
      battlefield: prepared.battlefield,
      units: referee ? frame.referee.units : ownUnits,
      launches: launchEvidence(referee ? frame.referee.units : ownUnits,
        referee ? prepared.launches.referee : prepared.launches.actors[side], frame.tick, tick),
      damage: damageEvidence(referee ? frame.referee.units : ownUnits,
        referee ? prepared.damage.referee : prepared.damage.actors[side], frame.tick, tick),
      contactDamage: referee ? {} : damageEvidence(actor?.contacts || [],
        prepared.contactDamage[side], frame.tick, tick, contactHealthSample),
      // Neutral native geometry is referee truth: actor modes receive null, never an empty list.
      features: referee ? featuresAt(prepared.features, frame.tick) : null,
      contacts: referee ? [] : (actor?.contacts || []).map(contactView),
      resources: actor?.resources || null, mission, report, ownership, platoonPlan,
      record: currentRecord, hierarchy: team ? selected?.hierarchy || {
        quartermaster: { owner: "3", units: [] }, squads: [], unassigned: [],
        platoons: team.platoons, reserve: team.reserve, transferring: team.transferring, lost: team.lost
      } : hierarchy(ownUnits, ownership, currentSquads),
      events: index.events.slice(0, before(index.events, tick)).filter(event => !team || !selected || !event.platoon || event.platoon === selected.id),
      summary: referee && tick === data.final_tick ? data.summary : null
    };
    state.team = team;
    state.selectedPlatoon = selected?.id || null;
    state.objectives = team ? team.platoons.filter(value => value.mission).map(value => ({ ...value.mission, platoon: value.id })) : [];
    if (team) {
      state.mission = selected?.mission || null;
      state.report = selected?.report || null;
      state.platoonPlan = selected?.platoonPlan || null;
      if (!state.ownership.length) state.ownership = [...new Map(teamRecord.platoons.flatMap(child => child.decision.ownership)
        .filter(value => record(value) && stringId(value.unit)).map(value => [value.unit, value])).values()];
    }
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
      launches: selection.kind === "unit" ? state.launches[id(item.id)] : null,
      damage: selection.kind === "unit" ? state.damage[id(item.id)] : state.contactDamage[id(item.id)] };
  }
  function reconcileSelection(selection, previousContext, context, state) {
    return previousContext === context && select(state, selection) ? selection : null;
  }
  function filterEvents(events, tier = "all", text = "") {
    const query = text.toLowerCase().trim();
    return events.filter(event => (tier === "all" || event.tier === tier) && (!query || `${event.event} ${event.detail} ${event.unit ?? ""}`.toLowerCase().includes(query)));
  }
  const api = { prepare, snapshot, select, reconcileSelection, filterEvents, before, objectiveText, withdrawalSurvival, terrainHeight, terrainPassable };
  root.ACHModel = api;
  if (typeof module !== "undefined" && module.exports) module.exports = api;
})(globalThis);
