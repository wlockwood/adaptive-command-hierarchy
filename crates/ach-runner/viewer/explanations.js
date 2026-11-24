/* Pure replay decision-explanation model (ACH-1286). No DOM, no controllers, no network.
 *
 * Connects, for one unit at one replay tick: ownership -> mission -> recorded platoon plan ->
 * issued command(s) -> scheduler suppression -> adapter ACK/rejection -> latest executing order.
 * Every statement carries a basis:
 *   "recorded"    a field the decision trace stored (or a value computed only from stored fields);
 *   "inferred"    an association the viewer makes between records; the trace does not state it;
 *   "unavailable" the recording does not contain the data. It is never replaced by a guess.
 * All times are native ticks; each item carries `tick` and a `tickLabel`.
 *
 * Reads only the existing DecisionRecord wire shape (contracts.rs / runtime/step.rs). It does
 * not need, and must not cause, any runtime trace or schema change.
 */
(function (root) {
  "use strict";
  const SCHEMA = "ach.replay_explanation.v1";
  const isRecord = v => v !== null && typeof v === "object" && !Array.isArray(v);
  const arr = v => Array.isArray(v) ? v : [];
  const text = v => v == null ? null : String(v);
  const tickOk = v => Number.isSafeInteger(v) && v >= 0;
  const finite = v => typeof v === "number" && Number.isFinite(v);
  const tl = t => tickOk(t) ? `tick ${t}` : "tick unavailable";
  const unavailable = reason => ({ status: "unavailable", basis: "unavailable", reason });
  const round = n => Math.round(n * 10) / 10;
  const keyOf = m => isRecord(m) && m.id != null && m.revision != null ? `${m.id}:${m.revision}` : null;

  // u64 identifiers arrive as strings (or numbers in old fixtures); order them exactly when possible.
  function idCompare(a, b) {
    try { const x = BigInt(a), y = BigInt(b); return x < y ? -1 : x > y ? 1 : 0; }
    catch { return a < b ? -1 : a > b ? 1 : 0; }
  }
  function latestAt(items, tick) {
    let low = 0, high = items.length;
    while (low < high) { const mid = (low + high) >>> 1; if (items[mid].tick <= tick) low = mid + 1; else high = mid; }
    return low ? items[low - 1] : null;
  }
  function push(map, key, value) { if (!map.has(key)) map.set(key, []); map.get(key).push(value); }
  function parseJson(detail) {
    if (isRecord(detail)) return detail;
    if (typeof detail !== "string") return null;
    try { const value = JSON.parse(detail); return isRecord(value) ? value : null; } catch { return null; }
  }
  function parsePlan(detail) {
    const v = parseJson(detail);
    if (!v || !isRecord(v.mission) || keyOf(v.mission) === null || typeof v.plan !== "string" ||
        typeof v.stage !== "string" || !Array.isArray(v.squads)) return null;
    return { mission: keyOf(v.mission), plan: v.plan, stage: v.stage,
      started: tickOk(v.started) ? v.started : null, stage_started: tickOk(v.stage_started) ? v.stage_started : null,
      requested: v.requested ?? null, pending: v.pending ?? null,
      rationale: typeof v.rationale === "string" ? v.rationale : null,
      squads: v.squads.filter(isRecord).map(s => ({ squad: text(s.squad), role: s.role ?? null, target: text(s.target),
        target_state: s.target_state ?? null, mode: s.mode ?? null, units: Number.isInteger(s.units) ? s.units : null })) };
  }

  // ---- prepare ------------------------------------------------------------------------------
  function newSide() {
    return { records: [], channels: new Map(), commands: new Map(), byUnit: new Map(), results: new Map(),
      resultKeys: new Set(), eventKeys: new Set(), unitEvents: new Map(), allEvents: [], assignments: [],
      diagnostics: [] };
  }
  function channelOf(side, key) {
    if (!side.channels.has(key)) side.channels.set(key, { key, snapshots: [], plans: new Map(), reports: new Map(),
      squadReports: new Map(), orderAcks: [], counts: [] });
    return side.channels.get(key);
  }
  function ingest(side, sideIndex, tick, key, src, child) {
    const ch = channelOf(side, key);
    ch.snapshots.push({ tick, decision: src, child: child || null });
    if (Number.isInteger(src.proposed) || Number.isInteger(src.suppressed)) {
      ch.counts.push({ tick, proposed: Number.isInteger(src.proposed) ? src.proposed : null,
        suppressed: Number.isInteger(src.suppressed) ? src.suppressed : null,
        issued: Array.isArray(src.issued) ? src.issued.length : null });
    }
    for (const report of arr(src.reports)) if (isRecord(report) && keyOf(report.mission)) push(ch.reports, keyOf(report.mission), { tick, value: report });
    for (const squad of arr(src.squads)) if (isRecord(squad) && squad.squad != null) push(ch.squadReports, text(squad.squad), { tick, value: squad });
    for (const event of arr(src.events)) {
      if (!isRecord(event) || typeof event.event !== "string" || (event.side != null && event.side !== sideIndex)) continue;
      const rawDetail = typeof event.detail === "string" ? event.detail : JSON.stringify(event.detail ?? null);
      const dedupe = `${tick}|${event.tier}|${event.event}|${text(event.unit)}|${rawDetail}`;
      if (side.eventKeys.has(dedupe)) continue;
      side.eventKeys.add(dedupe);
      const entry = { tick, channel: key, tier: String(event.tier ?? "").toLowerCase(), event: event.event,
        unit: text(event.unit), mission: keyOf(event.mission), detail: parseJson(event.detail), rawDetail };
      side.allEvents.push(entry);
      if (entry.unit !== null) push(side.unitEvents, entry.unit, entry);
      if (entry.tier === "platoon" && entry.event === "platoon_plan") {
        const plan = parsePlan(event.detail);
        if (plan) push(ch.plans, plan.mission, { tick, value: plan });
        else side.diagnostics.push({ code: "malformed_platoon_plan", tick });
      }
    }
    for (const p of arr(src.issued)) {
      const command = isRecord(p) ? p.command : null;
      const unit = isRecord(command) ? text(command.unit ?? command.factory ?? command.builder) : null;
      if (!isRecord(p) || p.id == null || unit === null) { side.diagnostics.push({ code: "malformed_issued_proposal", tick }); continue; }
      const id = text(p.id), old = side.commands.get(id);
      if (old) { if (old.tick !== tick) side.diagnostics.push({ code: "duplicate_proposal_id", proposal: id, tick }); continue; }
      const cmd = { id, tick, unit, platoon: key === "" ? null : key, owner: text(p.owner), epoch: text(p.epoch),
        mission: keyOf(p.mission), valid_until: tickOk(p.valid_until) ? p.valid_until : null, command };
      side.commands.set(id, cmd);
      push(side.byUnit, unit, cmd);
    }
    for (const r of arr(src.feedback?.commands)) {
      if (!isRecord(r) || r.proposal == null || typeof r.accepted !== "boolean") { side.diagnostics.push({ code: "malformed_command_result", tick }); continue; }
      const dedupe = `${r.proposal}|${tick}|${r.accepted}|${r.reason ?? ""}`;
      if (side.resultKeys.has(dedupe)) continue;
      side.resultKeys.add(dedupe);
      push(side.results, text(r.proposal), { tick, accepted: r.accepted, reason: typeof r.reason === "string" ? r.reason : null });
    }
    for (const a of arr(src.order_acks)) {
      if (!isRecord(a) || !keyOf(a.proposed)) { side.diagnostics.push({ code: "malformed_order_ack", tick }); continue; }
      const dedupe = `${tick}|${JSON.stringify(a)}`;
      if (side.eventKeys.has(dedupe)) continue;
      side.eventKeys.add(dedupe);
      ch.orderAcks.push({ tick, proposed: keyOf(a.proposed), proposed_id: text(a.proposed.id), proposed_revision: Number(a.proposed.revision),
        active_revision: a.active_revision ?? null, result: String(a.result ?? "unknown"), reason: typeof a.reason === "string" ? a.reason : null });
    }
  }
  function prepare(data) {
    const prepared = { sides: [newSide(), newSide()], diagnostics: [] };
    const decisions = isRecord(data) && Array.isArray(data.decisions) ? data.decisions : [];
    if (!decisions.length) prepared.diagnostics.push({ code: "no_decision_records" });
    const sorted = decisions.map((record, order) => ({ record, order }))
      .filter(({ record }) => isRecord(record) && (record.side === 0 || record.side === 1) && tickOk(record.tick))
      .sort((a, b) => a.record.tick - b.record.tick || a.order - b.order);
    if (sorted.length !== decisions.length) prepared.diagnostics.push({ code: "skipped_invalid_decision_records", count: decisions.length - sorted.length });
    for (const { record } of sorted) {
      const side = prepared.sides[record.side], tick = record.tick, team = isRecord(record.team) && Array.isArray(record.team.platoons) ? record.team : null;
      side.records.push({ tick, record });
      if (team) {
        const counts = new Map();
        for (const child of team.platoons) if (isRecord(child) && typeof child.platoon === "string") counts.set(child.platoon, (counts.get(child.platoon) || 0) + 1);
        const byUnit = new Map();
        for (const a of arr(team.assignments)) if (isRecord(a) && typeof a.unit === "string") byUnit.set(a.unit, { platoon: typeof a.platoon === "string" ? a.platoon : null, state: a.state ?? null });
        side.assignments.push({ tick, byUnit, transfers: arr(team.transfers).filter(isRecord) });
        // Children first so a command or event is labelled with its platoon, not the aggregate root.
        for (const child of team.platoons) {
          if (!isRecord(child) || typeof child.platoon !== "string" || !isRecord(child.decision)) continue;
          if (counts.get(child.platoon) !== 1) { side.diagnostics.push({ code: "ambiguous_platoon_id", platoon: child.platoon, tick }); continue; }
          ingest(side, record.side, tick, child.platoon, child.decision, child);
        }
        for (const event of arr(team.operations)) {
          if (isRecord(event)) ingest(side, record.side, tick, "", { events: [event] }, null);
        }
      }
      ingest(side, record.side, tick, "", record, null);
    }
    for (const side of prepared.sides) {
      for (const list of side.byUnit.values()) list.sort((a, b) => a.tick - b.tick || idCompare(a.id, b.id));
    }
    return prepared;
  }

  // ---- vocabulary -----------------------------------------------------------------------------
  function commandSummary(c) {
    if (!isRecord(c)) return "command not recorded";
    const point = p => isRecord(p) && finite(p.x) && finite(p.z) ? `(${round(p.x)}, ${round(p.z)})` : "an unrecorded point";
    switch (c.kind) {
      case "combat_intent": {
        const t = c.target;
        const target = isRecord(t) ? (t.kind === "entity" ? ` against unit ${text(t.unit)}` : t.kind === "ground" ? ` at ground ${point(t.position)}` : " with an unrecognised target") : "";
        if (c.destination == null && !target) return "stop in place (combat intent with no destination or target)";
        return `${c.destination == null ? "no movement" : `move to ${point(c.destination)}`}${target}${c.pursuit ? "; pursuit requested" : ""}`;
      }
      case "set_fire_target": return c.target == null ? "clear fire-target preference" : `prefer fire target unit ${text(c.target)} (never moves the unit)`;
      case "cancel_orders": return "cancel current orders";
      default: return typeof c.kind === "string" ? c.kind.replaceAll("_", " ") : "unrecognised command";
    }
  }
  const channelOfCommand = c => isRecord(c) && c.kind === "set_fire_target" ? "fire_target" : "primary";
  const isStop = c => isRecord(c) && (c.kind === "cancel_orders" || (c.kind === "combat_intent" && c.destination == null && c.target == null));
  const snake = s => s.replace(/([a-z0-9])([A-Z])/g, "$1_$2").toLowerCase();
  // Recorded refusal text -> known cause codes. `exact` means the text is a core error code.
  const ERROR_CODES = { stale_revision: "stale_revision", conflicting_revision: "stale_revision", not_owner: "ownership_changed",
    authority_violation: "ownership_changed", expired: "delivery_gate", unknown_identity: "unknown_contact",
    invalid_target: "unknown_contact", no_route: "no_route", engine_rejected: "engine_rejected", duplicate: "duplicate" };
  function classifyReason(reason) {
    if (typeof reason !== "string" || !reason.trim()) return [];
    const norm = snake(reason.trim()).replace(/[^a-z0-9]+/g, "_").replace(/^_+|_+$/g, ""), out = [];
    if (ERROR_CODES[norm]) return [{ cause: ERROR_CODES[norm], classifiedBy: "error_code" }];
    if (/range/.test(norm)) out.push({ cause: "range_refusal", classifiedBy: "keyword" });
    if (/(^|_)arc(_|$)|angle|facing/.test(norm)) out.push({ cause: "arc_refusal", classifiedBy: "keyword" });
    if (/unknown|not_visible|no_contact|lost_contact/.test(norm)) out.push({ cause: "unknown_contact", classifiedBy: "keyword" });
    if (/stale/.test(norm)) out.push({ cause: "stale_revision", classifiedBy: "keyword" });
    return out;
  }
  const BLOCKERS = { target_not_observed: "unknown_contact", delivery_too_late: "delivery_gate", no_route: "no_route",
    exit_blocked: "no_route", execution_drift: "execution_drift", invalid_authority: "ownership_changed",
    insufficient_force: "insufficient_force", no_capability: "no_capability", missing_prerequisite: "missing_prerequisite",
    budget_unavailable: "budget_unavailable" };
  const SHARED_FIRE = { requested: "selected by the shared-fire selection", inactive: "unit inactive or dead",
    not_member: "unit is not a squad member", not_engagement: "its squad is not in an engagement intent",
    approach_held: "unit is held by the approach pacer", no_legal_focus: "no legal shared-fire focus existed",
    unknown_profile: "unit profile unknown to the observation", front_limited: "weapon is front-limited",
    outside_individual_eligibility: "outside individual eligibility" };

  // ---- explainUnit ----------------------------------------------------------------------------
  function resolveOwnership(side, tick, unit, channelKey) {
    const tryChannel = key => {
      const ch = side.channels.get(key), snap = ch && latestAt(ch.snapshots, tick);
      const hit = snap && arr(snap.decision.ownership).find(o => isRecord(o) && text(o.unit) === unit);
      return hit ? { owner: text(hit.owner), epoch: text(hit.epoch), tick: snap.tick, channel: key, basis: "recorded" } : null;
    };
    return tryChannel(channelKey) || tryChannel("") ||
      [...side.channels.keys()].map(tryChannel).find(Boolean) || null;
  }
  function squadFor(owner, snap, teamMode) {
    if (owner === null) return { status: "unavailable", reason: "no owner recorded" };
    const child = snap?.child;
    if (child) {
      if (text(child.scout_owner) === owner) return { status: "scout", squad: null };
      const bindings = arr(child.squad_owners).filter(b => isRecord(b) && typeof b.squad === "string" && typeof b.owner === "string");
      const hits = bindings.filter(b => b.owner === owner);
      if (hits.length === 1 && bindings.filter(b => b.squad === hits[0].squad).length === 1) return { status: "squad", squad: hits[0].squad, via: "squad_owners" };
      return { status: "unavailable", reason: hits.length > 1 ? "controller bound to several squads" : "controller not bound to a squad in this platoon record" };
    }
    if (teamMode) return { status: "unavailable", reason: "platoon record carries no squad bindings" };
    if (owner === "3") return { status: "quartermaster", squad: null };
    try { const n = BigInt(owner); if (n > 10n) return { status: "squad", squad: (n - 10n).toString(), via: "legacy controller numbering (10 + squad id)" }; } catch { /* fallthrough */ }
    return { status: "unavailable", reason: "controller id is not a squad controller" };
  }

  function buildTimeline(side, unit, tick, ownership, mission, view) {
    const visible = arr(side.byUnit.get(unit)).filter(c => c.tick <= tick);
    const entries = visible.map(cmd => {
      const answers = arr(side.results.get(cmd.id)).filter(a => a.tick <= tick); // never reveal a future ACK
      const premature = answers.filter(a => a.tick <= cmd.tick), valid = answers.filter(a => a.tick > cmd.tick);
      const ack = valid[0] || null, anomalies = [];
      if (premature.length) anomalies.push({ code: "ack_not_after_issue", ticks: premature.map(a => a.tick),
        text: `${premature.length} ACK(s) for proposal ${cmd.id} are stamped at or before its issue (${tl(cmd.tick)}); ignored as that proposal's answer.` });
      for (const later of valid.slice(1)) {
        const same = later.accepted === ack.accepted && later.reason === ack.reason;
        anomalies.push({ code: same ? "duplicate_ack" : "conflicting_later_ack", tick: later.tick,
          text: same ? `Duplicate ACK at ${tl(later.tick)}.` : `A later ACK at ${tl(later.tick)} ${later.accepted ? "accepted" : `rejected (${later.reason ?? "no reason"})`} after the first answer; the first is kept.` });
      }
      const windowElapsed = cmd.valid_until !== null && cmd.valid_until <= tick;
      return { id: cmd.id, tick: cmd.tick, tickLabel: tl(cmd.tick), kind: isRecord(cmd.command) ? cmd.command.kind ?? null : null,
        channel: channelOfCommand(cmd.command), summary: commandSummary(cmd.command), command: cmd.command,
        owner: cmd.owner, epoch: cmd.epoch, platoon: cmd.platoon, mission: cmd.mission, validUntil: cmd.valid_until,
        ack: ack ? { tick: ack.tick, tickLabel: tl(ack.tick), accepted: ack.accepted, reason: ack.reason, causes: ack.accepted ? [] : classifyReason(ack.reason) } : null,
        status: ack ? (ack.accepted ? "accepted" : "rejected") : (windowElapsed ? "unacknowledged_window_elapsed" : "pending"),
        anomalies, replacedBy: null, replacedBeforeAck: false,
        ownerRelation: ownership && cmd.owner !== null ? (cmd.owner === ownership.owner && cmd.epoch === ownership.epoch ? "current_owner" : "previous_owner") : "unknown",
        missionRelation: !cmd.mission ? "no_mission" : !mission ? "unknown" : cmd.mission === mission.key ? "current_mission" :
          cmd.mission.split(":")[0] === mission.id ? (Number(cmd.mission.split(":")[1]) < mission.revision ? "earlier_revision" : "later_revision") : "different_mission" };
    });
    for (const chan of ["primary", "fire_target"]) {
      const list = entries.filter(e => e.channel === chan);
      list.forEach((e, i) => {
        const next = list[i + 1];
        if (next) { e.replacedBy = { id: next.id, tick: next.tick, tickLabel: next.tickLabel }; e.replacedBeforeAck = !e.ack || e.ack.tick > next.tick; }
      });
    }
    return entries;
  }
  // The latest accepted primary order, judged in ISSUE order (the engine received them in that order);
  // ACK order only decides what the viewer may know by `tick`.
  function executingOrder(entries) {
    const primary = entries.filter(e => e.channel === "primary");
    if (!primary.length) return { status: "none_recorded", basis: "recorded", text: "No issued primary command is recorded for this unit by this tick." };
    let current = null;
    for (const e of primary) if (e.status === "accepted") current = e;
    if (!current) return { status: "unconfirmed", basis: "recorded", latest: primary[primary.length - 1].id,
      text: "No primary command has an accepted ACK yet; what the unit is doing is not established by the recording." };
    const newer = primary.filter(e => (e.tick > current.tick || (e.tick === current.tick && idCompare(e.id, current.id) > 0)));
    const newerRejected = newer.filter(e => e.status === "rejected").map(e => ({ id: e.id, tick: e.tick, reason: e.ack.reason }));
    const newerPending = newer.filter(e => e.status === "pending" || e.status === "unacknowledged_window_elapsed").map(e => e.id);
    const stop = isStop(current.command);
    const caveat = newerRejected.length || newerPending.length;
    return { status: stop ? "stop_accepted" : "accepted_order", basis: caveat ? "inferred" : "recorded", id: current.id, tick: current.tick,
      tickLabel: current.tickLabel, ackTick: current.ack.tick, summary: current.summary, newerRejected, newerPending,
      text: `${stop ? "Latest accepted order is a stop/cancel" : "Latest accepted order"}: ${current.summary} (proposal ${current.id}, issued ${current.tickLabel}, accepted ${current.ack.tickLabel}).` +
        (caveat ? ` Newer proposal(s) ${[...newerRejected.map(r => `${r.id} rejected`), ...newerPending.map(id => `${id} unanswered`)].join(", ")} did not replace it in the record, so it is presumed still current; the engine state itself is not recorded.` : " Whether the unit has since completed it is not recorded.") };
  }
  function fireTargetOrder(entries) {
    const fire = entries.filter(e => e.channel === "fire_target");
    if (!fire.length) return { status: "none_recorded", basis: "recorded", text: "No fire-target preference command is recorded by this tick." };
    const accepted = fire.filter(e => e.status === "accepted").pop();
    if (!accepted) return { status: "unconfirmed", basis: "recorded", text: "Fire-target preference commands exist but none has an accepted ACK by this tick.", latest: fire[fire.length - 1].id };
    const target = accepted.command.target;
    return { status: target == null ? "cleared" : "set", basis: "recorded", id: accepted.id, target: text(target), tick: accepted.tick,
      text: `${target == null ? "Fire-target preference cleared" : `Fire-target preference set on unit ${text(target)}`} (proposal ${accepted.id}, accepted ${accepted.ack.tickLabel}). A preference is not a launch.` };
  }

  function explainUnit(prepared, query, evidence) {
    query = isRecord(query) ? query : {};
    evidence = isRecord(evidence) ? evidence : {};
    const sideIndex = query.side === 1 ? 1 : 0, side = prepared.sides[sideIndex], unit = text(query.unit), tick = query.tick;
    const out = { schema: SCHEMA, side: sideIndex, unit, tick: tickOk(tick) ? tick : null, tickLabel: tl(tick), available: false,
      view: null, assignment: null, ownership: null, mission: null, missionAcks: [], plan: null, squad: null, commands: [],
      latestCommand: null, executing: null, fireTarget: null, suppression: null, causes: [], observed: null, missing: [],
      diagnostics: [], cautions: [
        "A drawn arrow is the last issued destination. It is not evidence of movement, cover or silence.",
        "Orders, weapon launches, observed HP loss and aim are separate evidence; none is inferred from another."] };
    const miss = (section, reason) => { out.missing.push({ section, reason }); return unavailable(reason); };
    if (unit === null || !tickOk(tick)) { out.view = miss("view", "A unit id and a whole native tick are required."); return out; }
    const record = latestAt(side.records, tick);
    if (!record) { out.view = miss("view", `No decision record exists at or before ${tl(tick)} for side ${sideIndex}.`); out.observed = observedBlock(evidence, out); return out; }
    out.available = true;
    out.view = { status: "recorded", basis: "recorded", requestedTick: tick, decisionTick: record.tick, decisionTickLabel: tl(record.tick),
      offCadence: record.tick !== tick, ticksSinceDecision: tick - record.tick,
      text: record.tick === tick ? `Decision recorded at ${tl(tick)}.` : `No decision record at ${tl(tick)}; showing the latest at ${tl(record.tick)} (${tick - record.tick} tick(s) earlier). Later changes in between are not recorded.` };
    const causes = out.causes;
    const cause = (code, basis, source, ctick, textValue, extra) => {
      if (!causes.some(c => c.cause === code && c.source === source && c.tick === ctick && c.text === textValue)) {
        causes.push({ cause: code, basis, source, tick: ctick, tickLabel: tl(ctick), text: textValue, ...extra });
      }
    };

    // platoon / assignment
    const teamMode = side.assignments.length > 0, asg = latestAt(side.assignments, tick);
    let channelKey = "";
    if (teamMode) {
      const a = asg && asg.byUnit.get(unit);
      if (!a) out.assignment = miss("assignment", asg ? "Unit is absent from the team assignment list at the latest record." : "No team assignment record exists by this tick.");
      else {
        out.assignment = { status: "recorded", basis: "recorded", platoon: a.platoon, state: a.state, tick: asg.tick, tickLabel: tl(asg.tick),
          text: `Team assignment (${tl(asg.tick)}): ${a.state ?? "unknown state"}${a.platoon ? `, platoon ${a.platoon}` : ""}.` };
        if (a.state === "assigned" && a.platoon) channelKey = a.platoon;
        else cause(a.state === "transferring" ? "ownership_transfer" : "no_platoon_mission", "recorded", "team.assignments", asg.tick,
          `Unit is ${a.state ?? "unassigned"}${a.platoon ? ` (platoon ${a.platoon})` : ""}; no platoon mission directs it at this tick.`);
      }
    } else out.assignment = { status: "legacy_single_brain", basis: "recorded", platoon: null, state: null };
    if (isRecord(query) && typeof query.platoon === "string") channelKey = query.platoon;
    const ch = side.channels.get(channelKey), snap = ch && latestAt(ch.snapshots, tick);
    out.platoon = channelKey || null;
    if (!snap) miss("platoon", channelKey ? `No decision record for platoon ${channelKey} at or before ${tl(tick)}.` : "No decision record for this brain by this tick.");

    // ownership
    const own = resolveOwnership(side, tick, unit, channelKey);
    out.ownership = own ? { status: "recorded", ...own, tickLabel: tl(own.tick), text: `Owned by controller ${own.owner}, epoch ${own.epoch} (record ${tl(own.tick)}).` } : miss("ownership", "No ownership record names this unit by this tick.");

    // mission + mission ACKs
    let mission = null;
    const order = snap && isRecord(snap.decision.mission) ? snap.decision.mission : null;
    if (order && keyOf(order)) {
      mission = { key: keyOf(order), id: text(order.id), revision: Number(order.revision) };
      out.mission = { status: "recorded", basis: "recorded", key: mission.key, id: mission.id, revision: mission.revision, kind: order.kind ?? null,
        issued: tickOk(order.issued) ? order.issued : null, expires: tickOk(order.expires) ? order.expires : null, deadline: tickOk(order.deadline) ? order.deadline : null,
        recordedAt: snap.tick, recordedAtLabel: tl(snap.tick), report: null,
        text: `Mission ${mission.id} revision ${mission.revision}${order.kind ? ` (${order.kind})` : ""}, recorded ${tl(snap.tick)}.` };
      const report = latestAt(ch.reports.get(mission.key) || [], tick);
      if (report) {
        const r = report.value;
        out.mission.report = { tick: report.tick, tickLabel: tl(report.tick), status: r.status ?? null, kind: r.kind ?? null, blocker: r.blocker ?? null, terminal_reason: r.terminal_reason ?? null };
        if (typeof r.blocker === "string" && BLOCKERS[r.blocker]) cause(BLOCKERS[r.blocker], "recorded", "reports[].blocker", report.tick, `Mission report blocker "${r.blocker}".`);
        if (r.kind === "refusal") cause("mission_refusal", "recorded", "reports[].kind", report.tick, `Mission ${mission.key} reported a refusal (status ${r.status ?? "unknown"}).`);
      }
    } else if (snap) out.mission = miss("mission", "The decision record carries no mission order.");
    else out.mission = unavailable("No platoon decision record to read a mission from.");
    if (ch) {
      out.missionAcks = ch.orderAcks.filter(a => a.tick <= tick && (!mission || a.proposed_id === mission.id)).slice(-4).map(a => {
        const relation = !mission ? "unknown" : a.proposed_revision === mission.revision ? "current_revision" : a.proposed_revision < mission.revision ? "earlier_revision" : "later_revision";
        const item = { tick: a.tick, tickLabel: tl(a.tick), proposed: a.proposed, activeRevision: a.active_revision, result: a.result, reason: a.reason, relation, basis: "recorded" };
        if (a.result === "rejected") {
          const classes = classifyReason(a.reason);
          if (!classes.length) classes.push({ cause: "mission_order_rejected", classifiedBy: "none" });
          for (const c of classes) {
            cause(c.cause, "recorded", "order_acks[]", a.tick, `Mission order ${a.proposed} was rejected${a.reason ? ` (${a.reason})` : " with no reason recorded"}${a.active_revision != null ? `; active revision was ${a.active_revision}` : ""}.`, { classifiedBy: c.classifiedBy });
          }
        }
        return item;
      });
    }

    // plan
    if (!mission) out.plan = out.mission.status === "unavailable" ? unavailable("No mission, so no plan can be tied to this unit.") : unavailable("No mission, so no plan is tied to it.");
    else {
      const plans = ch.plans.get(mission.key) || [], plan = latestAt(plans, tick);
      if (!plan) {
        const other = [...ch.plans.entries()].map(([k, list]) => [k, latestAt(list, tick)]).filter(([, p]) => p).sort((a, b) => b[1].tick - a[1].tick)[0];
        out.plan = miss("plan", `No platoon_plan event is recorded for mission ${mission.key} by ${tl(tick)}.` + (other ? ` The newest plan on record is for mission ${other[0]} at ${tl(other[1].tick)}; it is not applied to this revision.` : ""));
        if (other) cause("stale_revision", "inferred", "platoon_plan.mission", other[1].tick, `Only an earlier mission revision (${other[0]}) has a recorded plan; the plan for ${mission.key} is not recorded.`);
      } else {
        const p = plan.value, squadRef = squadFor(own ? own.owner : null, snap, teamMode), row = squadRef.squad ? p.squads.find(s => s.squad === squadRef.squad) : null;
        out.plan = { status: "recorded", basis: "recorded", recordedAt: plan.tick, recordedAtLabel: tl(plan.tick), ageTicks: tick - plan.tick,
          plan: p.plan, stage: p.stage, planStarted: p.started, stageStarted: p.stage_started, requested: p.requested, pending: p.pending,
          rationale: p.rationale, squadRole: row ? row.role : null, target: row ? row.target : null, targetState: row ? row.target_state : null, formation: row ? row.mode : null,
          squadBinding: squadRef,
          text: `Plan ${p.plan}, stage ${p.stage}, last changed in the trace at ${tl(plan.tick)}. Plans are logged only when their text changes, so a later recompute with identical text leaves no newer event.` };
        if (row) out.plan.squadRow = { status: "recorded", basis: "recorded", ...row };
        else if (squadRef.status === "scout") out.plan.squadRow = unavailable("This unit's controller is the platoon scout; scouts are detached from squad plan rows.");
        else if (!row) out.plan.squadRow = unavailable(squadRef.status === "unavailable" ? squadRef.reason : `Squad ${squadRef.squad ?? "?"} has no row in the recorded plan.`);
        if (row && (row.target_state === "hidden" || row.target_state === "live_unidentified")) {
          cause("unknown_contact", "recorded", "platoon_plan.squads[].target_state", plan.tick, `Plan target ${row.target ?? "?"} is ${row.target_state === "hidden" ? "not currently sensed (hidden)" : "a live but unidentified contact"}.`);
        }
        if (p.rationale && /front was in place/.test(p.rationale)) cause("formation_wait", "recorded", "platoon_plan.rationale", plan.tick, "Plan rationale records that an engagement ended before the front was in place, so squads returned to staging.", { classifiedBy: "keyword" });
        if (p.pending) cause("plan_dwell", "recorded", "platoon_plan.pending", plan.tick, `A switch to plan ${p.pending} is held back by the minimum plan time.`);
        if (!(p.rationale && /front was in place/.test(p.rationale)) && (p.stage === "staging" || p.stage === "assemble")) {
          cause("formation_wait", "inferred", "platoon_plan.stage", plan.tick, `Plan stage is ${p.stage}, in which squads gather before committing. That this explains the unit's current movement is inferred, not recorded.`);
        }
        const squadReport = squadRef.squad ? latestAt(ch.squadReports.get(squadRef.squad) || [], tick) : null;
        if (squadReport) {
          const s = squadReport.value;
          out.squad = { status: "recorded", basis: "recorded", squad: squadRef.squad, tick: squadReport.tick, tickLabel: tl(squadReport.tick), requested: s.requested ?? null, accepted: s.accepted ?? null, executing: s.executing ?? null, quality: finite(s.quality) ? s.quality : null, blocker: s.blocker ?? null };
          if (typeof s.blocker === "string" && BLOCKERS[s.blocker]) cause(BLOCKERS[s.blocker], "recorded", "squads[].blocker", squadReport.tick, `Squad ${squadRef.squad} reports blocker "${s.blocker}".`);
          if (s.requested != null && s.executing != null && s.requested !== s.executing) cause("formation_wait", "recorded", "squads[].executing", squadReport.tick, `Squad formation requested ${s.requested} but is executing ${s.executing}.`);
        } else out.squad = miss("squad", squadRef.squad ? `No squad report for squad ${squadRef.squad} by this tick.` : "No squad is identified for this unit's owner.");
      }
    }

    // commands, ACKs, replacement
    const timeline = buildTimeline(side, unit, tick, own, mission, out.view);
    const limit = Number.isInteger(query.limit) && query.limit > 0 ? query.limit : 6;
    out.commands = timeline.slice(-limit);
    out.latestCommand = timeline.length ? timeline[timeline.length - 1] : null;
    out.executing = executingOrder(timeline);
    out.fireTarget = fireTargetOrder(timeline);
    if (!timeline.length) out.commands = [];
    for (const e of timeline.slice(-limit)) {
      if (e.ack && !e.ack.accepted) {
        const classes = e.ack.causes.length ? e.ack.causes : [{ cause: e.ack.reason ? "rejected_unclassified" : "rejected_no_reason", classifiedBy: "none" }];
        for (const c of classes) cause(c.cause, "recorded", `feedback.commands[proposal ${e.id}]`, e.ack.tick, `Proposal ${e.id} (${e.summary}) was rejected${e.ack.reason ? `: "${e.ack.reason}"` : " with no reason recorded"}.`, { classifiedBy: c.classifiedBy, proposal: e.id });
      }
      if (e.status === "unacknowledged_window_elapsed") cause("delivery_gate", "inferred", "command.valid_until", e.validUntil, `Proposal ${e.id} has no ACK by ${tl(tick)} and its dispatch window ended at ${tl(e.validUntil)}. The ACK may simply be missing from the recording; delivery is unknown.`, { proposal: e.id });
      if (e.ownerRelation === "previous_owner" && own) cause("ownership_changed", "recorded", "issued[].owner/epoch vs ownership", e.tick, `Proposal ${e.id} was issued by controller ${e.owner} epoch ${e.epoch}; the unit is now owned by controller ${own.owner} epoch ${own.epoch}.`, { proposal: e.id });
      if (e.missionRelation === "earlier_revision") cause("stale_revision", "inferred", "issued[].mission vs mission", e.tick, `Proposal ${e.id} was issued under mission ${e.mission}, an earlier revision than ${mission.key}.`, { proposal: e.id });
      if (e.replacedBy && e.replacedBeforeAck) cause("replaced_command", "recorded", "issued[]", e.replacedBy.tick, `Proposal ${e.id} was replaced by proposal ${e.replacedBy.id} (${e.replacedBy.tickLabel}) before its ACK${e.ack ? " arrived" : " was recorded"}.`, { proposal: e.id });
    }
    if (out.executing.status === "stop_accepted") cause("stopped_movement", "recorded", "feedback.commands", out.executing.ackTick, `A stop/cancel order was accepted at ${tl(out.executing.ackTick)}; the unit's physical stop is not observed by this record.`);

    // unit-keyed events: navigation redirects, terrain refusal, shared fire
    const evs = arr(side.unitEvents.get(unit)).filter(e => e.tick <= tick);
    for (const e of evs) {
      const d = e.detail;
      if (e.event === "assault_navigation" && d && timeline.some(t => t.id === text(d.proposal_id))) {
        if (timeline.slice(-limit).some(t => t.id === text(d.proposal_id))) cause("destination_redirected", "recorded", "assault_navigation", e.tick, `Destination of proposal ${d.proposal_id} was moved from ${commandPoint(d.original_destination)} to ${commandPoint(d.actual_destination)} to avoid enemy unit ${text(d.threat)}'s weapon range (${finite(d.threat_range) ? round(d.threat_range) : "?"}).`, { proposal: text(d.proposal_id) });
      }
    }
    const refusal = evs.filter(e => e.event === "terrain_refusal" && e.detail).pop();
    if (refusal) {
      const d = refusal.detail;
      if (d.status === "observed_stopped") cause("stopped_movement", "recorded", "terrain_refusal.status", refusal.tick, `Terrain refusal recorded the unit as observed stopped${Array.isArray(d.stopped_observation_ticks) ? ` (observations at ticks ${d.stopped_observation_ticks.join(" and ")})` : ""}.`);
      else cause("terrain_refusal", "recorded", "terrain_refusal.status", refusal.tick, `Terrain refusal status ${d.status ?? "unknown"}.`);
      if (d.gated === true) cause("delivery_gate", "recorded", "terrain_refusal.gated", refusal.tick, "Terrain refusal gated this unit: its pending proposals were discarded while the refusal was active.");
    }
    // Latest selection that actually lists this unit (another platoon's selection must not mask it).
    let selection = null, sharedRow = null;
    for (const e of side.allEvents.filter(e => e.event === "shared_fire_selection" && e.tick <= tick && e.detail).reverse()) {
      const row = arr(e.detail.units).find(r => isRecord(r) && text(r.unit) === unit);
      if (row) { selection = e; sharedRow = row; break; }
    }
    {
      if (sharedRow) {
        const why = typeof sharedRow.reason === "string" ? sharedRow.reason : "unknown";
        cause("shared_target", "recorded", "shared_fire_selection.units[]", selection.tick, `Shared-fire selection for focus ${text(selection.detail.focus) ?? "none"}: ${SHARED_FIRE[why] ?? why}.`, { reason: why });
        if (why === "approach_held") cause("formation_wait", "recorded", "shared_fire_selection.units[]", selection.tick, "The approach pacer was holding this unit so the cohort arrives together.");
        if (why === "front_limited") cause("arc_refusal", "recorded", "shared_fire_selection.units[]", selection.tick, "The unit's weapon profile is front-limited and is excluded from shared fire.");
      }
    }
    const fires = evs.filter(e => e.event === "shared_fire_target" && e.detail);
    const lastFire = fires[fires.length - 1] || null;
    const recordedSuppression = [];
    for (const e of fires.slice(-3)) {
      const d = e.detail;
      if (d.delivery === "suppressed") {
        recordedSuppression.push({ tick: e.tick, tickLabel: tl(e.tick), source: "shared_fire_target", request: d.request ?? null, focus: text(d.focus), basis: "recorded",
          text: `The scheduler suppressed the shared-fire ${d.request ?? "request"} as an equivalent delivery.` });
        cause("delivery_gate", "recorded", "shared_fire_target.delivery", e.tick, `Shared-fire ${d.request ?? "request"}${d.focus != null ? ` on unit ${d.focus}` : ""} was suppressed by the scheduler.`);
      }
    }
    if (lastFire && finite(lastFire.detail.range) && finite(lastFire.detail.distance) && lastFire.detail.distance > lastFire.detail.range) {
      cause("range_refusal", "inferred", "shared_fire_target.range/distance", lastFire.tick, `At ${tl(lastFire.tick)} the shared-fire target was ${round(lastFire.detail.distance)} away against range ${round(lastFire.detail.range)}. The numbers are recorded; that they stopped a launch is not.`);
    }
    if (refusal && refusal.detail?.gated === true) recordedSuppression.push({ tick: refusal.tick, tickLabel: tl(refusal.tick), source: "terrain_refusal", basis: "recorded", text: "Pending proposals for this unit were discarded by the terrain-refusal gate." });

    // aggregate scheduler suppression (not attributable to a unit)
    const counts = latestAt(ch ? ch.counts : [], tick) || latestAt(side.channels.get("")?.counts || [], tick);
    const aggregate = counts ? { status: "recorded", basis: "recorded", tick: counts.tick, tickLabel: tl(counts.tick), proposed: counts.proposed, issued: counts.issued, suppressed: counts.suppressed, unitAttribution: "unavailable",
      text: `At ${tl(counts.tick)} the scheduler was offered ${counts.proposed ?? "?"} proposal(s), issued ${counts.issued ?? "?"} and suppressed ${counts.suppressed ?? "?"}. The trace does not say which units were suppressed.` } : unavailable("No proposed/suppressed counts are recorded by this tick.");
    const inferred = [];
    if (counts && counts.suppressed > 0 && counts.tick === record.tick && !timeline.some(t => t.tick === counts.tick) && timeline.some(t => t.tick < counts.tick)) {
      inferred.push({ tick: counts.tick, tickLabel: tl(counts.tick), basis: "inferred",
        text: `${counts.suppressed} proposal(s) were suppressed at ${tl(counts.tick)} and this unit received no new command then. A suppressed duplicate of its earlier order is possible, but the trace does not attribute it.` });
    }
    out.suppression = { recorded: recordedSuppression, inferred, aggregate };
    if (!evs.length && !sharedRow) out.missing.push({ section: "unit_events", reason: "No unit-keyed event (shared fire, terrain refusal, navigation) is recorded for this unit by this tick." });

    out.observed = observedBlock(evidence, out);
    out.diagnostics = side.diagnostics.filter(d => d.tick == null || d.tick <= tick);
    return out;
  }
  function commandPoint(p) { return isRecord(p) && finite(p.x) && finite(p.z) ? `(${round(p.x)}, ${round(p.z)})` : "an unrecorded point"; }

  // Launch evidence, observed HP loss and aim are kept apart, and none is used to judge an order.
  function observedBlock(evidence, out) {
    const launch = evidence.launch, damage = evidence.damage;
    const block = { note: "Observation, not intent: nothing here confirms or refutes an order.",
      aim: unavailable("Weapon aim and weapon heading are not modeled in the recording."),
      cover: unavailable("Seeking cover is not a recorded event, and none is inferred from an order or an arrow.") };
    if (!isRecord(launch) || !Array.isArray(launch.counts)) block.launch = unavailable("Weapon launch counters are not recorded for this unit.");
    else {
      const total = finite(launch.total) ? launch.total : launch.counts.reduce((a, b) => a + b, 0);
      block.launch = { status: "recorded", basis: "recorded", total, counts: launch.counts, lastIncreaseTick: tickOk(launch.lastTick) ? launch.lastTick : null,
        lastIncreaseTickLabel: tickOk(launch.lastTick) ? tl(launch.lastTick) : null,
        text: tickOk(launch.lastTick) ? `Cumulative launch counter ${total}; latest sampled increase at ${tl(launch.lastTick)}.` :
          `Cumulative launch counter ${total}; no increase was seen between sampled frames. Sampling can miss launches, so this is not a statement about intent.` };
    }
    if (!isRecord(damage) || (damage.lastTick === undefined && damage.amount === undefined)) block.damage = unavailable("Observed health history is not available for this unit.");
    else block.damage = tickOk(damage.lastTick) ? { status: "recorded", basis: "recorded", lastTick: damage.lastTick, lastTickLabel: tl(damage.lastTick), amount: finite(damage.amount) ? damage.amount : null,
      text: `Net observed HP loss${finite(damage.amount) ? ` of ${round(damage.amount)}` : ""} at ${tl(damage.lastTick)}. This is a drop between sampled frames, not an attributed hit.` } :
      { status: "recorded", basis: "recorded", lastTick: null, text: "No HP loss was seen between sampled frames." };
    if (out) for (const k of ["launch", "damage"]) if (block[k].status === "unavailable") out.missing.push({ section: k, reason: block[k].reason });
    return block;
  }

  // ---- explainPlatoons: simultaneous platoons, one consistent view ------------------------------
  function explainPlatoons(prepared, query) {
    query = isRecord(query) ? query : {};
    const sideIndex = query.side === 1 ? 1 : 0, side = prepared.sides[sideIndex], tick = query.tick;
    const result = { schema: SCHEMA, side: sideIndex, tick: tickOk(tick) ? tick : null, tickLabel: tl(tick), available: false, platoons: [], reserve: [], missing: [] };
    if (!tickOk(tick)) { result.missing.push({ section: "view", reason: "A whole native tick is required." }); return result; }
    const record = latestAt(side.records, tick);
    if (!record) { result.missing.push({ section: "view", reason: `No decision record exists at or before ${tl(tick)}.` }); return result; }
    result.available = true;
    result.decisionTick = record.tick; result.offCadence = record.tick !== tick;
    const asg = latestAt(side.assignments, tick);
    const keys = asg ? [...side.channels.keys()].filter(k => k !== "") : [""];
    const members = new Map(keys.map(k => [k, []]));
    if (asg) for (const [unit, a] of asg.byUnit) {
      if (a.state === "assigned" && members.has(a.platoon)) members.get(a.platoon).push(unit);
      else result.reserve.push({ unit, state: a.state, platoon: a.platoon });
    } else for (const unit of side.byUnit.keys()) members.get("").push(unit);
    for (const key of keys) {
      const ch = side.channels.get(key), snap = ch && latestAt(ch.snapshots, tick);
      if (!snap) { result.platoons.push({ id: key || null, status: "unavailable", reason: `No decision record for platoon ${key} by ${tl(tick)}.` }); continue; }
      const units = members.get(key).sort(idCompare).map(unit => {
        const e = explainUnit(prepared, { side: sideIndex, tick, unit, platoon: key, limit: 3 });
        return { unit, ownership: e.ownership.status === "recorded" ? { owner: e.ownership.owner, epoch: e.ownership.epoch } : null,
          latestCommand: e.latestCommand ? { id: e.latestCommand.id, tick: e.latestCommand.tick, summary: e.latestCommand.summary, status: e.latestCommand.status } : null,
          executing: e.executing.status, executingText: e.executing.text, causes: e.causes.map(c => c.cause) };
      });
      // Mission, plan and counts are platoon-level; a member (or a placeholder) only supplies the squad binding.
      const e0 = explainUnit(prepared, { side: sideIndex, tick, unit: units.length ? units[0].unit : "(no member)", platoon: key, limit: 1 });
      result.platoons.push({ id: key || null, status: "recorded", recordedAt: snap.tick, recordedAtLabel: tl(snap.tick),
        mission: e0.mission, plan: e0.plan, suppression: e0.suppression.aggregate, units });
    }
    return result;
  }

  // ---- display rows (plain text only; the caller must use textContent) ---------------------------
  function rows(ex) {
    const out = [], add = (section, basis, tick, textValue) => out.push({ section, basis, tick: tickOk(tick) ? tick : null, tickLabel: tl(tick), text: textValue });
    if (!ex || !ex.view) return [{ section: "view", basis: "unavailable", tick: null, tickLabel: tl(null), text: "No explanation available." }];
    const sec = (name, v, tick) => { if (v && v.status === "unavailable") add(name, "unavailable", tick, v.reason); };
    if (ex.view.status === "unavailable") { add("view", "unavailable", ex.tick, ex.view.reason); return out; }
    add("view", "recorded", ex.view.decisionTick, ex.view.text);
    for (const [name, v] of [["ownership", ex.ownership], ["mission", ex.mission], ["plan", ex.plan], ["squad", ex.squad], ["assignment", ex.assignment]]) {
      if (!v) continue;
      if (v.status === "unavailable") sec(name, v, ex.tick);
      else if (v.text) add(name, v.basis || "recorded", v.tick ?? v.recordedAt ?? ex.view.decisionTick, v.text);
    }
    if (ex.plan && ex.plan.rationale) add("plan", "recorded", ex.plan.recordedAt, `Recorded plan rationale: ${ex.plan.rationale}`);
    for (const a of ex.missionAcks) add("mission_ack", "recorded", a.tick, `Mission order ${a.proposed} ${a.result}${a.reason ? ` (${a.reason})` : ""}; ${a.relation.replaceAll("_", " ")}.`);
    for (const c of ex.commands) {
      add("command", "recorded", c.tick, `Proposal ${c.id}: ${c.summary} (owner ${c.owner ?? "?"}, epoch ${c.epoch ?? "?"}); ${c.ack ? `${c.ack.accepted ? "accepted" : `rejected${c.ack.reason ? ` (${c.ack.reason})` : ""}`} at ${c.ack.tickLabel}` : c.status === "pending" ? "no ACK recorded yet" : "no ACK recorded and dispatch window elapsed"}${c.replacedBy ? `; replaced by ${c.replacedBy.id} at ${c.replacedBy.tickLabel}` : ""}.`);
      for (const an of c.anomalies) add("command", "recorded", an.tick ?? c.tick, an.text);
    }
    if (ex.executing) add("executing", ex.executing.basis, ex.executing.tick ?? ex.view.decisionTick, ex.executing.text);
    if (ex.fireTarget) add("fire_target", ex.fireTarget.basis, ex.fireTarget.tick ?? ex.view.decisionTick, ex.fireTarget.text);
    if (ex.suppression) {
      for (const r of ex.suppression.recorded) add("suppression", "recorded", r.tick, r.text);
      for (const r of ex.suppression.inferred) add("suppression", "inferred", r.tick, r.text);
      if (ex.suppression.aggregate.status === "unavailable") sec("suppression", ex.suppression.aggregate, ex.tick); else add("suppression", "recorded", ex.suppression.aggregate.tick, ex.suppression.aggregate.text);
    }
    for (const c of ex.causes) add(`cause:${c.cause}`, c.basis, c.tick, c.text);
    if (ex.observed) for (const k of ["launch", "damage", "aim", "cover"]) {
      const v = ex.observed[k];
      if (v.status === "unavailable") add(k, "unavailable", ex.tick, v.reason); else add(k, v.basis, v.lastTick ?? v.lastIncreaseTick ?? ex.tick, v.text);
    }
    return out;
  }

  const api = { SCHEMA, prepare, explainUnit, explainPlatoons, rows, classifyReason, commandSummary };
  root.ACHExplanations = api;
  if (typeof module !== "undefined" && module.exports) module.exports = api;
})(globalThis);
