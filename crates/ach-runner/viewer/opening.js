/* Optional, historical opening economy panel. No controllers run here. */
(function (root) {
  "use strict";
  const PANEL_ID = "ach-opening-economy";
  const finite = value => typeof value === "number" && Number.isFinite(value);
  const recordedTick = (value, tick) => finite(value) && value >= 0 && value <= tick ? value : null;
  const nonnegative = value => finite(value) && value >= 0 ? value : null;
  const identifier = value => typeof value === "string" && value.length ? value : finite(value) && value >= 0 ? String(value) : null;
  const temporalFields = ["elapsed_seconds", "metal_generated_time", "energy_generated_time", "metal_usable_time", "energy_usable_time", "metal_overflow_time", "energy_overflow_time", "combat_dps_seconds", "combat_hp_seconds"];
  const utilizationFields = ["productive_builder_seconds", "travel_builder_seconds", "unassigned_builder_seconds", "assigned_nonproductive_builder_seconds", "health_repaired", "metal_reclaimed", "energy_reclaimed"];

  function numericRecord(value, fields) {
    return value && typeof value === "object" && !Array.isArray(value)
      ? Object.fromEntries(fields.map(key => [key, nonnegative(value[key])])) : null;
  }

  function latestAssignments(history, tick) {
    const latest = new Map();
    for (const assignment of Array.isArray(history) ? history : []) {
      const builder = identifier(assignment?.builder), at = recordedTick(assignment?.tick, tick);
      if (builder === null || at === null || (latest.get(builder)?.tick ?? -1) > at) continue;
      const work = ["assist", "repair", "reclaim"].includes(assignment.work?.kind) && identifier(assignment.work.target) !== null
        ? { kind: assignment.work.kind, target: identifier(assignment.work.target) } : null;
      const destination = finite(assignment.destination?.x) && finite(assignment.destination?.z)
        ? { x: assignment.destination.x, z: assignment.destination.z } : null;
      const phase = assignment.work == null && assignment.destination == null ? "No utility assignment"
        : !work || (assignment.destination != null && !destination) ? "Assignment not recorded"
          : destination ? "Travel assigned" : "Work assigned";
      latest.set(builder, { tick: at, builder, work, destination, phase,
        reason: typeof assignment.reason === "string" ? assignment.reason : "Not recorded" });
    }
    return [...latest.values()].sort((a, b) => a.builder.localeCompare(b.builder));
  }

  function currentPriorities(history, through, selectedTick, jobs) {
    const latest = new Map(), clears = new Map();
    for (const event of Array.isArray(history) ? history : []) {
      const at = recordedTick(event?.tick, through), change = event?.change;
      const builder = identifier(change?.builder), project = identifier(change?.project);
      if (at === null || builder === null || project === null || typeof change.high !== "boolean") continue;
      const reason = typeof change.reason === "string" ? change.reason : "Not recorded";
      if (!change.high && (clears.get(builder)?.tick ?? -1) <= at) clears.set(builder, { tick: at, reason });
      if ((latest.get(builder)?.tick ?? -1) <= at) {
        latest.set(builder, { tick: at, builder, project, requestedHigh: change.high, expires: nonnegative(change.expires), reason });
      }
    }
    return [...latest.values()].map(record => {
      const clear = clears.get(record.builder), expires = record.expires;
      const high = record.requestedHigh && expires !== null && selectedTick < expires;
      const job = (Array.isArray(jobs) ? jobs : []).find(j => identifier(j?.project) === record.project);
      return { tick: record.tick, builder: record.builder, project: record.project, job: identifier(job?.job),
        high, expires, reason: record.reason,
        state: high ? "High" : record.requestedHigh ? expires === null ? "Normal / expiry not recorded" : "Normal / expired" : "Normal",
        last_clear_reason: clear?.reason ?? null, last_clear_tick: clear?.tick ?? null };
    }).sort((a, b) => a.builder.localeCompare(b.builder));
  }

  function recentEconomicDecisions(history, through) {
    return (Array.isArray(history) ? history : []).map((record, order) => ({ record, order, at: recordedTick(record?.tick, through) }))
      .filter(({ at }) => at !== null)
      .sort((a, b) => b.at - a.at || b.order - a.order).slice(0, 20)
      .map(({ record, at }) => ({ tick: at, job: identifier(record.job), builder: identifier(record.builder),
        definition: typeof record.definition === "string" ? record.definition : "Not recorded",
        position: finite(record.position?.x) && finite(record.position?.z) ? { x: record.position.x, z: record.position.z } : null,
        decision: typeof record.decision === "string" ? record.decision : "Not recorded" }));
  }

  function select(data, tick, side, referee) {
    const empty = { tick: null, sides: [], events: [], builder_sides: [], priority_sides: [], economic_sides: [], final_tick: null, final_sides: [], referee: null };
    if (!data?.opening || !finite(tick)) return empty;
    const permitted = value => (value === 0 || value === 1) && (referee === true || value === side);
    const atEnd = finite(data.final_tick) && data.final_tick >= 0 && tick >= data.final_tick;
    const recordedSides = (Array.isArray(data.opening.final_sides) ? data.opening.final_sides : []).filter(s => permitted(s?.side));
    // Final artifacts contain the assignment history, but only past records
    // enter the selected-time view. Final totals are projected separately below.
    const historyTick = finite(data.final_tick) && data.final_tick >= 0 ? Math.min(tick, data.final_tick) : tick;
    const builderSides = recordedSides.map(s => ({ side: s.side, assignments: latestAssignments(s.builder_assignments, historyTick) }))
      .filter(s => s.assignments.length);
    // Project fields explicitly: an actor's own objective record contains a
    // referee physical_success field in the export, but never in this view.
    const finalSides = atEnd
      ? recordedSides.map(s => ({
        side: s.side,
        plan_completed: s.plan_completed,
        commander_travel: nonnegative(s.commander_travel),
        temporal: s.temporal?.schema_version === 1 ? { ...numericRecord(s.temporal, temporalFields),
          observed_through_tick: recordedTick(s.temporal.observed_through_tick, data.final_tick) } : null,
        builder_utilization: numericRecord(s.builder_utilization, utilizationFields),
        jobs: (Array.isArray(s.jobs) ? s.jobs : []).filter(j => j && typeof j === "object").map(j => ({ ...j,
          completed_tick: recordedTick(j.completed_tick, data.final_tick),
          first_income_tick: recordedTick(j.first_income_tick, data.final_tick) })),
        objectives: (Array.isArray(s.objectives) ? s.objectives : []).filter(o => o && typeof o === "object").map(o => ({
          platoon: o.platoon,
          mission: { id: o.mission?.id, revision: o.mission?.revision, kind: o.mission?.kind, target: o.mission?.target },
          actor_status: o.actor_status,
          actor_reason: o.actor_reason,
          ...(referee === true ? { physical_success: o.physical_success } : {})
        }))
      })) : [];
    const evidence = atEnd && referee === true && data.opening.referee && typeof data.opening.referee === "object"
      ? { native_combat_enabled: data.opening.referee.native_combat_enabled,
        damage_events: data.opening.referee.damage_events,
        damage_received: data.opening.referee.damage_received,
        destroyed_units: data.opening.referee.destroyed_units } : null;
    const final = { final_tick: atEnd ? data.final_tick : null, final_sides: finalSides, referee: evidence };
    const samples = Array.isArray(data.opening.samples) ? data.opening.samples : [];
    let sample = null;
    for (const candidate of samples) {
      if (finite(candidate?.tick) && candidate.tick <= tick && candidate.tick >= 0 &&
          (!sample || candidate.tick >= sample.tick)) sample = candidate;
    }
    // A project/job identity is known only when it appeared in a historical
    // sample, or once the final artifact's horizon has actually been reached.
    const knownJobs = side => atEnd ? finalSides.find(s => s.side === side)?.jobs
      : (Array.isArray(sample?.sides) ? sample.sides : []).find(s => s?.side === side)?.jobs;
    const prioritySides = recordedSides.map(s => ({ side: s.side,
      priorities: currentPriorities(s.build_priority_events, historyTick, tick, knownJobs(s.side)) })).filter(s => s.priorities.length);
    const economicSides = recordedSides.map(s => ({ side: s.side,
      decisions: recentEconomicDecisions(s.economic_decisions, historyTick) })).filter(s => s.decisions.length);
    const history = { builder_sides: builderSides, priority_sides: prioritySides, economic_sides: economicSides };
    if (!sample) return { ...empty, ...history, ...final };
    const sides = (Array.isArray(sample.sides) ? sample.sides : []).filter(s => permitted(s?.side)).map(s => ({
      ...s,
      jobs: (Array.isArray(s.jobs) ? s.jobs : []).filter(j => j && typeof j === "object").map(j => ({
        ...j,
        completed_tick: recordedTick(j.completed_tick, sample.tick),
        first_income_tick: recordedTick(j.first_income_tick, sample.tick)
      }))
    }));
    const events = (Array.isArray(data.opening.events) ? data.opening.events : [])
      .filter(e => permitted(e?.side) && recordedTick(e?.event?.tick, tick) !== null);
    return { tick: sample.tick, sides, events, ...history, ...final };
  }

  const number = value => finite(value) ? value.toLocaleString("en-US", { maximumFractionDigits: 2 }) : "Not recorded";
  const pair = value => `${number(value?.metal)} M / ${number(value?.energy)} E`;
  const milestone = value => value === null || value === undefined ? "Not yet recorded" : `${number(value / 30)} s (tick ${value})`;
  const human = value => typeof value === "string" && value.length ? value.replaceAll("_", " ") : "Not recorded";
  const identity = value => (typeof value === "string" && value.length) || finite(value) ? String(value) : "Not recorded";
  function element(document, tag, text, className) {
    const node = document.createElement(tag);
    if (text !== undefined) node.textContent = text;
    if (className) node.className = className;
    return node;
  }
  function metric(document, parent, label, value) {
    parent.appendChild(element(document, "dt", label));
    parent.appendChild(element(document, "dd", value));
  }
  function sidePanel(document, value, tick) {
    const section = element(document, "section");
    section.appendChild(element(document, "h3", `Side ${value.side}`));
    const economy = value.economy || {};
    const metrics = element(document, "dl", undefined, "detail-grid");
    metric(document, metrics, "Bank", pair({ metal: economy.metal_stored, energy: economy.energy_stored }));
    metric(document, metrics, "Storage capacity", pair(value.capacity));
    metric(document, metrics, "Income / second", pair(value.income));
    metric(document, metrics, "Actual generated", pair({ metal: economy.metal_generated, energy: economy.energy_generated }));
    metric(document, metrics, "Actual spent", pair({ metal: economy.metal_spent, energy: economy.energy_spent }));
    metric(document, metrics, "Storage overflow", pair({ metal: economy.metal_overflow, energy: economy.energy_overflow }));
    metric(document, metrics, "Idle builder time", `${number(economy.idle_builder_seconds)} builder-seconds`);
    metric(document, metrics, "Stalled build work", `${number(economy.stalled_build_power_seconds)} build-power seconds`);
    section.appendChild(metrics);
    section.appendChild(constructionTable(document, value.jobs, tick));
    return section;
  }

  function constructionTable(document, jobs, tick) {
    if (!jobs.length) return element(document, "p", "No construction jobs recorded at this time.", "muted");
    const scroll = element(document, "div");
    scroll.setAttribute("style", "overflow-x:auto;max-width:100%");
    const table = element(document, "table");
    table.setAttribute("style", "width:100%;text-align:left;border-spacing:12px 8px");
    table.appendChild(element(document, "caption", `Construction history through tick ${tick}`));
    const head = element(document, "thead");
    const titles = element(document, "tr");
    for (const title of ["Definition", "Job", "Builder / producer", "Project", "Frame", "Current state", "Progress", "Actual spend", "Completion recorded", "Activation recorded", "First income", "Productive time"]) {
      const cell = element(document, "th", title);
      cell.setAttribute("scope", "col");
      titles.appendChild(cell);
    }
    head.appendChild(titles);
    table.appendChild(head);
    const body = element(document, "tbody");
    for (const job of jobs) {
      const row = element(document, "tr");
      const definition = job.definition == null ? "Not recorded" : String(job.definition);
      const state = typeof job.state === "string" ? job.state.replaceAll("_", " ") : "Not recorded";
      const progress = finite(job.progress) && job.progress >= 0 && job.progress <= 1 ? `${number(job.progress * 100)}%` : "Not recorded";
      const productive = finite(job.productive_ticks) && job.productive_ticks >= 0 ? `${number(job.productive_ticks / 30)} s` : "Not recorded";
      const activation = job.activated === true ? "Yes" : job.activated === false ? "Not yet recorded" : "Not recorded";
      for (const text of [definition, identity(job.job), identity(job.builder), identity(job.project), identity(job.frame), state, progress, pair(job.spent), milestone(job.completed_tick), activation, milestone(job.first_income_tick), productive]) {
        row.appendChild(element(document, "td", text));
      }
      body.appendChild(row);
    }
    table.appendChild(body);
    scroll.appendChild(table);
    return scroll;
  }

  function finalSidePanel(document, value, tick, referee) {
    const section = element(document, "section");
    section.appendChild(element(document, "h3", `Side ${value.side} · actor objectives at the horizon`));
    if (!value.objectives.length) {
      section.appendChild(element(document, "p", "No final objectives recorded for this side.", "muted"));
    } else {
      const scroll = element(document, "div");
      scroll.setAttribute("style", "overflow-x:auto;max-width:100%");
      const table = element(document, "table");
      table.setAttribute("style", "width:100%;text-align:left;border-spacing:12px 8px");
      table.appendChild(element(document, "caption", `Final objective evidence at tick ${tick}`));
      const head = element(document, "thead");
      const titles = element(document, "tr");
      for (const title of ["Platoon", "Mission", "Exact asset", "Actor status", "Actor reason", ...(referee === true ? ["Physical objective · referee"] : [])]) {
        const cell = element(document, "th", title);
        cell.setAttribute("scope", "col"); titles.appendChild(cell);
      }
      head.appendChild(titles); table.appendChild(head);
      const body = element(document, "tbody");
      for (const objective of value.objectives) {
        const row = element(document, "tr");
        const cells = [identity(objective.platoon), human(objective.mission.kind), identity(objective.mission.target),
          human(objective.actor_status), objective.actor_reason == null ? "No terminal reason recorded" : human(objective.actor_reason)];
        if (referee === true) cells.push(objective.physical_success === true ? "Met" : objective.physical_success === false ? "Not met" : "Not recorded");
        for (const text of cells) row.appendChild(element(document, "td", text));
        body.appendChild(row);
      }
      table.appendChild(body); scroll.appendChild(table); section.appendChild(scroll);
    }
    section.appendChild(finalTemporalPanel(document, value));
    section.appendChild(constructionTable(document, value.jobs, tick));
    return section;
  }

  function builderPanel(document, value, tick) {
    const section = element(document, "section");
    section.appendChild(element(document, "h3", `Side ${value.side} · Builder utility assignments`));
    section.appendChild(element(document, "p", "Latest recorded assignment per builder. Assigned work does not confirm productive progress; primary construction may take precedence.", "muted"));
    const scroll = element(document, "div"); scroll.setAttribute("style", "overflow-x:auto;max-width:100%");
    const table = element(document, "table"); table.setAttribute("style", "width:100%;text-align:left;border-spacing:12px 8px");
    table.appendChild(element(document, "caption", `Builder assignments through selected tick ${tick}`));
    const head = element(document, "thead"), titles = element(document, "tr");
    for (const title of ["Builder", "Assignment tick", "State", "Work", "Target", "Destination", "Reason"]) {
      const cell = element(document, "th", title); cell.setAttribute("scope", "col"); titles.appendChild(cell);
    }
    head.appendChild(titles); table.appendChild(head);
    const body = element(document, "tbody");
    for (const assignment of value.assignments) {
      const row = element(document, "tr");
      const destination = assignment.destination ? `(${number(assignment.destination.x)}, ${number(assignment.destination.z)})` : "None";
      const target = assignment.work ? `${assignment.work.kind === "assist" ? "Own frame" : assignment.work.kind === "repair" ? "Own unit" : "Disclosed target"} · ${identity(assignment.work.target)}` : "None";
      for (const text of [identity(assignment.builder), number(assignment.tick), assignment.phase, assignment.work ? human(assignment.work.kind) : "None",
        target, destination, assignment.reason]) row.appendChild(element(document, "td", text));
      body.appendChild(row);
    }
    table.appendChild(body); scroll.appendChild(table); section.appendChild(scroll); return section;
  }

  function historyTable(document, caption, titles, rows) {
    const scroll = element(document, "div"); scroll.setAttribute("style", "overflow-x:auto;max-width:100%");
    const table = element(document, "table"); table.setAttribute("style", "width:100%;text-align:left;border-spacing:12px 8px");
    table.appendChild(element(document, "caption", caption));
    const head = element(document, "thead"), headings = element(document, "tr");
    for (const title of titles) {
      const cell = element(document, "th", title); cell.setAttribute("scope", "col"); headings.appendChild(cell);
    }
    head.appendChild(headings); table.appendChild(head);
    const body = element(document, "tbody");
    for (const texts of rows) {
      const row = element(document, "tr");
      for (const text of texts) row.appendChild(element(document, "td", text));
      body.appendChild(row);
    }
    table.appendChild(body); scroll.appendChild(table); return scroll;
  }

  function priorityPanel(document, value, tick) {
    const section = element(document, "section");
    section.appendChild(element(document, "h3", `Side ${value.side} · Construction priority`));
    const active = value.priorities.filter(p => p.high).length;
    section.appendChild(element(document, "p", `${active} urgent ${active === 1 ? "builder" : "builders"} at selected tick ${number(tick)}. Expired promotions return to Normal even when no clear event was recorded.`, "muted"));
    const rows = value.priorities.map(p => [identity(p.builder), identity(p.job), identity(p.project), p.state,
      p.expires === null ? "Not recorded" : `tick ${number(p.expires)} (${number(p.expires / 30)} s)`,
      `tick ${number(p.tick)}`, human(p.reason),
      p.last_clear_reason === null ? "No clear recorded" : `${human(p.last_clear_reason)} · tick ${number(p.last_clear_tick)}`]);
    section.appendChild(historyTable(document, `Latest priority per builder through selected tick ${tick}`,
      ["Builder", "Job", "Project", "Current priority", "Expires", "Last change", "Recorded reason", "Last clear reason"], rows));
    return section;
  }

  function economicPanel(document, value, tick) {
    const section = element(document, "section");
    section.appendChild(element(document, "h3", `Side ${value.side} · Recent economic decisions`));
    const rows = value.decisions.map(d => [number(d.tick), identity(d.job), identity(d.builder), d.definition,
      d.position ? `(${number(d.position.x)}, ${number(d.position.z)})` : "Not recorded", d.decision]);
    section.appendChild(historyTable(document, `Most recent decisions through selected tick ${tick} · up to 20`,
      ["Tick", "Job", "Builder", "Definition", "Position", "Decision"], rows));
    return section;
  }

  function finalTemporalPanel(document, value) {
    const section = element(document, "section");
    section.appendChild(element(document, "h4", "Final temporal totals"));
    section.appendChild(element(document, "p", "Horizon totals only. Integrals retain timing; nominal mobile combat availability is a proxy, not damage dealt.", "muted"));
    const metrics = element(document, "dl", undefined, "detail-grid"), t = value.temporal, u = value.builder_utilization;
    metric(document, metrics, "Measured commander travel", `${number(value.commander_travel)} world units`);
    metric(document, metrics, "Temporal record through", t?.observed_through_tick == null ? "Not recorded" : `tick ${number(t.observed_through_tick)}`);
    for (const [label, field, units] of [["Generated metal integral", "metal_generated_time", "metal-seconds"], ["Generated energy integral", "energy_generated_time", "energy-seconds"],
      ["Usable metal integral", "metal_usable_time", "metal-seconds"], ["Usable energy integral", "energy_usable_time", "energy-seconds"],
      ["Metal overflow integral", "metal_overflow_time", "metal-seconds"], ["Energy overflow integral", "energy_overflow_time", "energy-seconds"],
      ["Nominal combat DPS integral", "combat_dps_seconds", "DPS-seconds"], ["Combat HP integral", "combat_hp_seconds", "HP-seconds"]]) {
      metric(document, metrics, label, `${number(t?.[field])} ${units}`);
    }
    if (u) {
      for (const [label, field] of [["Productive builder time", "productive_builder_seconds"], ["Builder travel time", "travel_builder_seconds"],
        ["Unassigned builder time", "unassigned_builder_seconds"], ["Assigned, nonproductive builder time", "assigned_nonproductive_builder_seconds"]]) {
        metric(document, metrics, label, `${number(u[field])} builder-seconds`);
      }
      metric(document, metrics, "Health repaired", number(u.health_repaired));
      metric(document, metrics, "Resources reclaimed", pair({metal:u.metal_reclaimed, energy:u.energy_reclaimed}));
    }
    section.appendChild(metrics); return section;
  }

  function refereePanel(document, value) {
    const section = element(document, "section");
    section.appendChild(element(document, "h3", "Referee combat totals"));
    const metrics = element(document, "dl", undefined, "detail-grid");
    metric(document, metrics, "Native combat enabled", value.native_combat_enabled === true ? "Yes" : value.native_combat_enabled === false ? "No" : "Not recorded");
    metric(document, metrics, "Damage events", number(value.damage_events));
    metric(document, metrics, "Damage received · side 0", number(value.damage_received?.[0]));
    metric(document, metrics, "Damage received · side 1", number(value.damage_received?.[1]));
    metric(document, metrics, "Destroyed entities", Array.isArray(value.destroyed_units) ? number(value.destroyed_units.length) : "Not recorded");
    section.appendChild(metrics);
    return section;
  }

  function render(data, tick, side, referee) {
    const document = root.document;
    if (!document) return null;
    let panel = document.getElementById(PANEL_ID);
    if (!data?.opening) {
      if (panel) panel.remove();
      return null;
    }
    const main = document.querySelector("main");
    if (!main) return null;
    if (!panel) {
      panel = element(document, "section", undefined, "panel");
      panel.id = PANEL_ID;
      panel.setAttribute("aria-labelledby", `${PANEL_ID}-heading`);
      panel.setAttribute("style", "padding:20px;margin-bottom:20px;min-width:0");
      main.appendChild(panel);
    }
    panel.replaceChildren();
    const heading = element(document, "h2", "Opening economy");
    heading.id = `${PANEL_ID}-heading`;
    panel.appendChild(heading);
    panel.appendChild(element(document, "p", "Actual generation excludes starting stock. Spending and storage overflow are shown separately.", "muted"));
    const view = select(data, tick, side, referee);
    if (view.tick === null || !view.sides.length) {
      panel.appendChild(element(document, "p", "No opening sample recorded for this perspective at or before this time.", "muted"));
    } else {
      panel.appendChild(element(document, "p", `Recorded at ${number(view.tick / 30)} s (tick ${view.tick}). ${referee === true ? "Referee view: both sides when recorded." : `Own economy only: side ${side}.`}`, "muted"));
      for (const value of view.sides) panel.appendChild(sidePanel(document, value, view.tick));
    }
    for (const value of view.builder_sides) panel.appendChild(builderPanel(document, value, tick));
    for (const value of view.priority_sides) panel.appendChild(priorityPanel(document, value, tick));
    for (const value of view.economic_sides) panel.appendChild(economicPanel(document, value, tick));
    if (view.final_sides.length || view.referee) {
      panel.appendChild(element(document, "h2", "Final opening objectives"));
      panel.appendChild(element(document, "p", `Recorded at the opening horizon: tick ${view.final_tick}. Construction completion and activation are historical milestones; a later loss remains visible. Individual objectives do not declare match victory.`, "muted"));
      for (const value of view.final_sides) panel.appendChild(finalSidePanel(document, value, view.final_tick, referee));
      if (view.referee) panel.appendChild(refereePanel(document, view.referee));
    }
    return panel;
  }

  const api = { select, render };
  root.ACHOpening = api;
  if (typeof module !== "undefined" && module.exports) module.exports = api;
})(globalThis);
