(function () {
  "use strict";
  const $ = name => document.getElementById(name);
  const M = globalThis.ACHModel;
  const V = globalThis.ACHViewport, I = globalThis.ACHIcons;
  const colors = ["#59a5ff", "#f0a15d"];
  let data, prepared, state, tick = 0, mode = "side0", brainSide = 0, selection = null, platoonId = null;
  let playing = false, lastTime = 0, fractionalTick = 0, eventLimit = 100, animationFrame = null;
  let hitTargets = [], transform = null;
  let terrainCache = null;
  // Snapshots are pure functions of this page's immutable recording.
  const initialSnapshots = [null, null];
  function initialSnapshot(side) {
    if (!initialSnapshots[side]) initialSnapshots[side] = M.snapshot(prepared, 0, `side${side}`, side);
    return initialSnapshots[side];
  }
  let refereeContexts = null;
  function refereeContext(side) {
    if (refereeContexts?.tick !== tick) refereeContexts = { tick, sides: [null, null] };
    if (!refereeContexts.sides[side]) refereeContexts.sides[side] = M.snapshot(prepared, tick, "referee", side);
    return refereeContexts.sides[side];
  }
  let assignmentIndex = null;
  function assignmentFor(unitId) {
    if (!assignmentIndex) {
      assignmentIndex = new Map();
      for (const value of state.team.assignments) {
        if (!assignmentIndex.has(value.unit)) assignmentIndex.set(value.unit, value);
      }
    }
    return assignmentIndex.get(unitId);
  }
  let camera = null, icons = null, annotationPanel = null, explanationIndex = null;
  const canvas = $("map"), ctx = canvas.getContext("2d");
  const text = (element, value) => { element.textContent = value == null ? "—" : String(value); return element; };
  function element(tag, className, value) {
    const result = document.createElement(tag);
    if (className) result.className = className;
    if (value != null) text(result, value);
    return result;
  }
  const human = value => value == null ? "Not recorded" : String(value).replaceAll("_", " ");
  const number = value => typeof value === "number" && Number.isFinite(value) ? Math.round(value * 10) / 10 : "Unknown";
  const percent = value => typeof value === "number" && Number.isFinite(value) ? `${Math.round(value * 100)}%` : "Unknown";
  const position = value => value ? `${number(value.x)}, ${number(value.z)}` : "Not recorded";
  const shortId = value => String(value).length > 12 ? `…${String(value).slice(-10)}` : String(value);
  function time(value) {
    const seconds = Math.max(0, value / data.ticks_per_second);
    return `${Math.floor(seconds / 60).toString().padStart(2, "0")}:${Math.floor(seconds % 60).toString().padStart(2, "0")}.${Math.floor(seconds % 1 * 10)}`;
  }
  function details(rows) {
    const list = element("dl", "detail-grid");
    for (const [label, value] of rows) list.append(element("dt", "", label), element("dd", "", value));
    return list;
  }
  function empty(container, message) { container.append(element("p", "empty-copy", message)); }
  function render() {
    state = M.snapshot(prepared, tick, mode, brainSide, platoonId);
    platoonId = state.selectedPlatoon;
    if (!M.select(state, selection)) selection = null;
    $("scrubber").value = String(tick);
    $("tick-input").value = String(tick);
    text($("clock"), `${time(tick)} / ${time(data.final_tick)}`);
    text($("map-time"), `TICK ${tick.toLocaleString()} / ${data.final_tick.toLocaleString()}`);
    text($("sample-state"), state.frame.tick === tick ? `World frame at tick ${tick}` : `World sampled at ${state.frame.tick}; decisions through ${tick}`);
    text($("map-perspective"), state.referee ? "REFEREE · AUTHORITATIVE WORLD" : `SIDE ${state.side} · ACTOR KNOWLEDGE`);
    $("map-empty").hidden = Boolean(state.units.length || state.contacts.length);
    $("step-back").disabled = tick <= 0;
    $("step-forward").disabled = tick >= data.final_tick;
    text($("brain-label"), `SIDE ${state.side}`);
    $("brain-label").classList.toggle("side1", state.side === 1);
    renderPlatoons(); renderMetrics(); renderHierarchy(); renderMission(); renderSelection(); renderEvents(); renderOutcome(); renderFeatureStatus(); draw();
    if (globalThis.ACHOpening) globalThis.ACHOpening.render(data, tick, state.side, state.referee);
    if (annotationPanel) annotationPanel.refresh();
  }
  function setPlatoon(value) {
    pause(); platoonId = value || null; eventLimit = 100; render();
    text($("announcement"), state.selectedPlatoon ? `Inspecting platoon ${state.selectedPlatoon}. All team contacts remain visible.` : "Inspecting all platoons.");
  }
  function renderPlatoons() {
    $("platoon-control").hidden = !state.team;
    $("team-objectives").hidden = !state.team;
    const selector = $("platoon-select"), overview = $("team-objectives-detail");
    selector.replaceChildren(); overview.replaceChildren();
    const all = element("option", "", "All platoons"); all.value = ""; selector.append(all);
    if (!state.team) return;
    for (const platoon of state.team.platoons) {
      const label = `Platoon ${platoon.id} · ${human(platoon.mission?.kind)}`;
      const option = element("option", "", label); option.value = platoon.id; selector.append(option);
      const card = element("button", "objective-card"); card.type = "button";
      card.dataset.platoonId = platoon.id;
      card.classList.toggle("selected", state.selectedPlatoon === platoon.id);
      card.setAttribute("aria-pressed", String(state.selectedPlatoon === platoon.id));
      card.append(element("strong", "", label), element("span", "objective-intent", M.objectiveText(platoon.mission)));
      const status = platoon.report?.status;
      card.append(element("span", `status-tag ${status || ""}`, status ? human(status) : "No report for revision"));
      card.append(element("small", "", `${platoon.units.length} assigned units${platoon.mission?.deadline == null ? "" : ` · deadline ${platoon.mission.deadline}`}`));
      card.addEventListener("click", () => setPlatoon(platoon.id)); overview.append(card);
    }
    selector.value = state.selectedPlatoon || "";
    overview.append(element("p", "team-context-note", "Platoon selection changes mission and event details. All team units, assets and legal contacts stay on the map."));
  }
  function renderMetrics() {
    const box = $("actor-metrics"); box.replaceChildren();
    for (const [value, label] of [[state.ownUnits.length, "Owned units"], [number(state.resources?.metal), "Metal · actor"], [number(state.resources?.energy), "Energy · actor"]]) {
      const metric = element("div", "metric"); metric.append(element("span", "", value), element("small", "", label)); box.append(metric);
    }
  }
  const causeText = { destroyed: "destroyed (native event)", reclaimed: "reclaimed (native event)" };
  function renderFeatureStatus() {
    const note = $("feature-status"), features = state.features;
    $("show-features").disabled = !(state.referee && features?.recorded);
    if (!state.referee) { text(note, "Neutral native features are referee-only and are not part of this actor view."); return; }
    if (!features.recorded) { text(note, "Neutral features: not recorded in this replay. The map may still have had native cover or wrecks."); return; }
    const parts = [`${features.present.length} neutral feature${features.present.length === 1 ? "" : "s"} present at world frame ${features.tick}`];
    for (const removed of features.removed.slice(-3)) parts.push(`${removed.definition} #${shortId(removed.id)} ${causeText[removed.cause] || "removed (no native cause event)"} at tick ${removed.tick}`);
    if (features.removed.length > 3) parts.push(`${features.removed.length - 3} earlier removals`);
    if (features.rejected) parts.push(`${features.rejected} malformed record${features.rejected === 1 ? "" : "s"} ignored`);
    text(note, parts.join(" · "));
  }
  function node(parent, name, icon, suffix) {
    const wrapper = element("div", "tree-node"), head = element("div", "node-head");
    head.append(element("span", "tier-icon", icon), element("span", "", name));
    if (suffix != null) head.append(element("small", "", suffix));
    wrapper.append(head); parent.append(wrapper); return wrapper;
  }
  function unitButton(unit) {
    const button = element("button", `unit-button side${unit.side}`); button.type = "button";
    button.dataset.unitId = String(unit.id);
    button.classList.toggle("selected", selection?.kind === "unit" && selection.id === String(unit.id));
    button.append(element("i", "unit-dot"), element("span", "", unit.definition), element("span", "unit-id", `#${shortId(unit.id)}`));
    button.title = `${unit.definition} · unit ${unit.id}`;
    button.setAttribute("aria-label", `Select ${unit.definition}, unit ${unit.id}`);
    button.setAttribute("aria-pressed", String(selection?.kind === "unit" && selection.id === String(unit.id)));
    button.addEventListener("click", () => choose({ kind: "unit", id: String(unit.id) }));
    return button;
  }
  function renderHierarchy() {
    const box = $("hierarchy"); box.replaceChildren();
    const root = element("div", "tree-root"), heading = element("div", "node-head");
    heading.append(element("span", "tier-icon", "ST"), element("span", "", "Strategy"), element("small", "", "controller 1")); root.append(heading); box.append(root);
    const operations = node(root, "Operations", "OP", "2");
    if (state.team) { renderTeamHierarchy(operations, root); return; }
    const platoon = node(operations, "Platoon", "PL", "10");
    for (const squad of state.hierarchy.squads) {
      const group = node(platoon, squad.id == null ? `Controller ${squad.owner}` : `Squad ${squad.id}`, "SQ", `${squad.units.length} units`);
      if (squad.report) group.append(element("p", "node-footnote", `${human(squad.report.executing)} · quality ${percent(squad.report.quality)}`));
      for (const unit of squad.units) group.append(unitButton(unit));
    }
    if (!state.hierarchy.squads.length) platoon.append(element("p", "node-footnote", "No recorded squad ownership yet."));
    const quartermaster = node(root, "Quartermaster", "QM", `${state.hierarchy.quartermaster.units.length} units`);
    for (const unit of state.hierarchy.quartermaster.units) quartermaster.append(unitButton(unit));
    if (!state.hierarchy.quartermaster.units.length) quartermaster.append(element("p", "node-footnote", "Production & reinforcement branch"));
    if (state.hierarchy.unassigned.length) {
      const group = node(root, "Ownership not yet recorded", "?", state.hierarchy.unassigned.length);
      for (const unit of state.hierarchy.unassigned) group.append(unitButton(unit));
    }
  }
  function renderTeamHierarchy(operations, root) {
    for (const platoon of state.team.platoons) {
      const group = node(operations, `Platoon ${platoon.id}`, "PL", `${platoon.units.length} units`);
      group.classList.toggle("selected-platoon", state.selectedPlatoon === platoon.id);
      const inspect = element("button", "platoon-context-button", `${human(platoon.mission?.kind)} · inspect`);
      inspect.type = "button"; inspect.setAttribute("aria-label", `Inspect platoon ${platoon.id}`);
      inspect.addEventListener("click", () => setPlatoon(platoon.id)); group.append(inspect);
      for (const squad of platoon.hierarchy.squads) {
        const branch = node(group, squad.id == null ? "Unmapped squad" : `Squad ${squad.id}`, "SQ", `${squad.units.length} units`);
        if (squad.report) branch.append(element("p", "node-footnote", `${human(squad.report.executing)} · quality ${percent(squad.report.quality)}`));
        for (const unit of squad.units) branch.append(unitButton(unit));
      }
      if (platoon.hierarchy.scout?.units.length) {
        const scouts = node(group, "Scouts", "SC", `${platoon.hierarchy.scout.units.length} units`);
        for (const unit of platoon.hierarchy.scout.units) scouts.append(unitButton(unit));
      }
      if (platoon.hierarchy.unassigned.length) {
        const unknown = node(group, "Ownership not recorded", "?", platoon.hierarchy.unassigned.length);
        for (const unit of platoon.hierarchy.unassigned) unknown.append(unitButton(unit));
      }
      if (!platoon.units.length) group.append(element("p", "node-footnote", "No currently assigned living units."));
    }
    for (const [name, icon, units] of [["Reserve", "RS", state.team.reserve], ["Transferring", "TR", state.team.transferring]]) {
      const group = node(operations, name, icon, `${units.length} units`);
      for (const unit of units) group.append(unitButton(unit));
      if (!units.length) group.append(element("p", "node-footnote", name === "Reserve" ? "No reserve units." : "No transfers pending."));
    }
    const lost = node(operations, "Lost", "—", `${state.team.lost.length} units`);
    for (const assignment of state.team.lost) lost.append(element("p", "lost-unit", `Unit ${assignment.unit} · ${assignment.platoon == null ? "reserve" : `platoon ${assignment.platoon}`}`));
    const assignments = new Set(state.team.assignments.map(value => value.unit));
    const others = state.ownUnits.filter(unit => !assignments.has(String(unit.id)));
    if (others.length) {
      const assets = node(root, "Other owned units & assets", "QM", `${others.length} units`);
      for (const unit of others) assets.append(unitButton(unit));
    }
    for (const transfer of state.team.transfers) operations.append(element("p", "transfer-note",
      `Tick ${transfer.tick}: unit ${transfer.unit} · ${transfer.from == null ? "reserve" : `platoon ${transfer.from}`} → ${transfer.to == null ? "reserve" : `platoon ${transfer.to}`}`));
  }
  function renderMission() {
    const box = $("mission-detail"); box.replaceChildren();
    const mission = state.mission, report = state.report;
    if (!mission) { empty(box, state.team ? "Choose a platoon to inspect its mission and execution. The overview above shows every current objective." : "No mission recorded by this tick."); return; }
    if (state.team) box.append(element("p", "detail-subtitle", `Platoon ${state.selectedPlatoon}`));
    box.append(element("div", "detail-title", human(mission.kind)), element("p", "detail-subtitle", `Mission ${mission.id} · revision ${mission.revision}`));
    box.append(element("span", `status-tag ${report?.status || ""}`, report ? human(report.status) : "No report for revision"));
    const rows = [["Intent", human(mission.intent)], ["Region", `${position(mission.region?.center)} · r ${number(mission.region?.radius)}`], ["Rally", position(mission.rally)], ["Deadline", mission.deadline == null ? "Not recorded" : `tick ${mission.deadline}`], ["Status reason", human(report?.terminal_reason ?? report?.blocker)], ["Progress", percent(report?.progress)]];
    rows.unshift(["Objective", M.objectiveText(mission)]);
    if (mission.success?.kind === "reach" && mission.success.region) {
      const area = mission.success.region;
      rows.push(["Arrival area", `${position(area.center)} · r ${number(area.radius)}`]);
    }
    if (mission.success?.kind === "protect_until") {
      const asset = state.ownUnits.find(unit => unit.id === String(mission.success.target));
      rows.push(["Protected asset", asset ? `${asset.definition} · unit ${asset.id} · health ${percent(asset.health / asset.max_health)}` : `Unit ${mission.success.target} · absent from this actor frame`]);
    }
    if (report?.basis) rows.push(["Report basis", human(report.basis)]);
    if (report?.recommended) rows.push(["Recommended", human(report.recommended)]);
    box.append(details(rows));
    if (state.platoonPlan) {
      const plan = state.platoonPlan, card = element("div", "formation-card platoon-plan-card");
      card.append(element("strong", "", `Platoon plan · ${human(plan.plan)}`));
      card.append(element("div", "formation-stages", `${human(plan.stage)} · started tick ${plan.started} · stage tick ${plan.stage_started}`));
      const requests = [];
      if (plan.requested != null) requests.push(["Requested", human(plan.requested)]);
      if (plan.pending != null) requests.push(["Pending request", human(plan.pending)]);
      if (requests.length) card.append(details(requests));
      for (const squad of plan.squads) {
        const line = element("p", "platoon-squad-role");
        line.textContent = `Squad ${squad.squad} · ${human(squad.role)} · anchor ${position(squad.anchor)} · mode ${human(squad.mode)} · target ${squad.target ?? "none"} (${human(squad.target_state)}) · ${squad.units} units`;
        card.append(line);
      }
      card.append(element("p", "platoon-rationale", plan.rationale));
      box.append(card);
    }
    for (const squad of state.hierarchy.squads) {
      if (!squad.report) continue;
      const report = squad.report, card = element("div", "formation-card");
      card.append(element("strong", "", `Squad ${squad.id} · formation`));
      card.append(element("div", "formation-stages", `${human(report.requested)} → ${human(report.accepted)} → ${human(report.executing)}`));
      card.append(element("p", "", "Requested → accepted → executing"));
      card.append(element("p", "", `Measured quality ${percent(report.quality)}${report.blocker ? ` · ${human(report.blocker)}` : ""}`));
      const track = element("div", "quality-track"), fill = element("span"); fill.style.width = `${Math.max(0, Math.min(1, report.quality || 0)) * 100}%`; track.append(fill); card.append(track); box.append(card);
    }
    const asOf = state.record?.tick;
    if (asOf != null) box.append(element("p", "detail-subtitle", `Latest recorded decision: tick ${asOf}`));
  }
  function renderFeatureSelection(box, feature) {
    const bounds = feature.footprint, proxy = feature.health_basis === "simulator_proxy";
    box.append(element("div", "detail-title", feature.definition), element("p", "detail-subtitle", `Neutral feature ${feature.id}`));
    box.append(details([
      ["Kind", human(feature.kind)], ["Position", position(feature.position)],
      ["Native feature id", feature.native_feature_id ?? "Not recorded"],
      ["Heading", typeof feature.heading === "number" ? `${number(feature.heading)} rad` : "Not recorded"],
      ["Footprint", bounds ? `x ${number(bounds.min_x)} to ${number(bounds.max_x)}, z ${number(bounds.min_z)} to ${number(bounds.max_z)}` : "Not recorded"],
      ["Collision radius", feature.radius != null ? `${number(feature.radius)} world units` : "Not recorded"],
      ["Fire-blocking height", feature.fire_height != null ? `${number(feature.fire_height)} world units` : feature.blocks_fire ? "Unknown" : "Does not block fire"],
      ["Blocks movement", feature.blocks_movement ? "Yes" : "No"], ["Blocks fire", feature.blocks_fire ? "Yes" : "No"],
      ["Health", `${number(feature.current_health)} / ${number(feature.max_health)}`],
      ["Health basis", proxy ? "MiniBAR proxy hit point, not native BAR feature health" : human(feature.health_basis)],
      ["First present", `tick ${feature.first_tick}`], ["Created from entity", feature.source_entity ?? "Not applicable"]
    ]));
    empty(box, "Referee-only native state. Footprints are simplified collision geometry, not the BAR model. No actor observation contained this feature.");
  }
  function renderSelection() {
    const box = $("selection-detail"); box.replaceChildren();
    const selected = M.select(state, selection); $("clear-selection").hidden = !selected;
    if (!selected) {
      empty(box, "Select a map marker or hierarchy unit to inspect its ownership and latest command.");
      if (state.contacts.length) {
        box.append(element("p", "detail-subtitle", "Legally disclosed contacts"));
        for (const contact of state.contacts) {
          const button = element("button", "unit-button", `${human(contact.visibility)} · ${contact.identity ?? "unknown type"} #${shortId(contact.id)}`);
          button.type = "button"; button.title = `Select contact ${contact.id}`;
          button.addEventListener("click", () => choose({ kind: "contact", id: String(contact.id) })); box.append(button);
        }
      }
      return;
    }
    const item = selected.item;
    if (selected.kind === "feature") { renderFeatureSelection(box, item); return; }
    if (selected.kind === "contact") {
      box.append(element("div", "detail-title", item.identity ?? "Unknown contact"), element("p", "detail-subtitle", `Contact ${item.id}`));
      box.append(details([["Disclosure", human(item.visibility)], ["Position", position(item.position)], ["Position error", `${number(item.position_error)} world units`], ["Age", `${number(item.age_seconds)} s`], ["Health", percent(item.health_fraction)], ["Heading", "Unknown · not disclosed"]]));
      renderDamageEvidence(box, selected.damage, true);
      empty(box, "Contacts carry no inferred orders, ownership, or weapon direction."); return;
    }
    box.append(element("div", "detail-title", item.definition), element("p", "detail-subtitle", `Unit ${item.id}`));
    let owner = "No ownership recorded for this brain";
    if (selected.ownership) {
      const id = String(selected.ownership.owner);
      const assignment = state.team?.assignments.find(value => value.unit === String(item.id));
      const platoon = assignment?.platoon == null ? null : state.team.platoons.find(value => value.id === assignment.platoon);
      const squad = (platoon?.hierarchy || state.hierarchy).squads.find(group => group.owner === id);
      const controller = platoon?.hierarchy.scout?.owner === id ? "Scout" : squad?.id != null ? `Squad ${squad.id}` : `Controller ${id}`;
      const name = assignment ? `${platoon ? `Platoon ${platoon.id} · ` : ""}${assignment.state === "assigned" ? controller : human(assignment.state)}` : id === "3" ? "Quartermaster" : controller;
      owner = `${name} · controller ${id} · epoch ${selected.ownership.epoch}`;
    }
    box.append(details([["Side / role", `${item.side} · ${human(item.role)}`], ["Health", `${number(item.health)} / ${number(item.max_health)}`], ["Position", position(item.position)], ["Construction", item.active ? "Active" : "Under construction"], ["Body direction", item.heading == null ? "Not recorded" : `${number(item.heading)} rad`], ["Weapon direction", item.weapon_heading == null ? "Not modeled" : `${number(item.weapon_heading)} rad`], ["Owner", owner]]));
    const launches = selected.launches, launchCard = element("div", "launch-evidence");
    launchCard.append(element("strong", "", "Weapon launches"), element("span", "launch-total",
      launches.total == null ? "Not recorded" : `${launches.total.toLocaleString()} cumulative${launches.counts.length ? "" : " · no weapons"}`));
    launchCard.append(element("small", "launch-help", "Native launch events; may contain multiple projectiles"));
    if (launches.counts?.length) launchCard.append(element("p", "launch-counts",
      launches.counts.map((count, index) => `Weapon ${index + 1}: ${count.toLocaleString()}`).join(" · ")));
    if (launches.lastTick != null) launchCard.append(element("p", "launch-counts", `Latest recorded increase: tick ${launches.lastTick}`));
    box.append(launchCard);
    renderDamageEvidence(box, selected.damage, false);
    if (selected.command) {
      const command = selected.command;
      let status = selected.result ? (selected.result.accepted ? "Command accepted" : `Command rejected: ${selected.result.reason ?? "no reason recorded"}`) : "Issued proposal · no feedback recorded yet";
      if (command.valid_until != null && command.valid_until <= tick) status += " · proposal dispatch window elapsed; accepted orders can continue";
      box.append(element("p", "detail-subtitle", `Latest command · tick ${command.tick} · ${status}`));
      box.append(element("pre", "command-box", JSON.stringify(command.command, null, 2)));
      box.append(element("p", "detail-subtitle", `Proposal ${command.id} · owner ${command.owner} · epoch ${command.epoch}`));
    } else empty(box, item.side === state.side ? "No issued command recorded for this unit by this tick." : "Switch the inspected brain to this side to inspect its recorded commands.");
    renderExplanation(box, item);
  }
  function renderExplanation(box, item) {
    const X = globalThis.ACHExplanations;
    if (!X || item.side !== state.side) return;
    explanationIndex ??= X.prepare(data);
    const unit = String(item.id);
    const found = X.explainUnit(explanationIndex, { side: state.side, tick, unit }, { launch: state.launches[unit], damage: state.damage[unit] });
    const card = element("div", "explanation-card");
    card.append(element("strong", "", "Why this order?"));
    for (const row of X.rows(found)) {
      const line = element("p", `explanation-row basis-${row.basis}`);
      line.append(element("span", "explanation-basis", row.basis), element("span", "explanation-tick", row.tickLabel), document.createTextNode(row.text));
      card.append(line);
    }
    box.append(card);
  }
  const routine = new Set(["formation_execution", "command_proposals"]);
  function isRoutine(event) { return routine.has(event.event) || (event.event === "mission_report" && /^Active(?:\b|$)/i.test(event.detail)); }
  function renderEvents() {
    const tier = $("event-tier").value, query = $("event-search").value;
    const events = M.filterEvents(state.events, tier, query).filter(event => $("show-routine").checked || !isRoutine(event));
    text($("event-count"), events.length.toLocaleString());
    const box = $("event-list"), previousScroll = box.scrollTop; box.replaceChildren();
    for (const event of events.slice(-eventLimit).reverse()) {
      const button = element("button", `event-row${event.tick === tick ? " current" : ""}`); button.type = "button";
      button.append(element("span", "event-tick", `t ${event.tick}`), element("span", "event-tier", `${human(event.tier)}${event.platoon == null ? "" : ` · P${event.platoon}`}`), element("span", "event-name", human(event.event)), element("span", "event-detail", event.detail));
      button.title = `Inspect tick ${event.tick}`; button.addEventListener("click", () => { pause(); seek(event.tick); text($("announcement"), `Inspecting recorded event at tick ${event.tick}.`); });
      box.append(button);
    }
    if (!events.length) box.append(element("p", "event-empty", state.events.length ? "No matching events. Enable routine execution to include periodic reports and formation updates." : "No events recorded by this tick."));
    box.scrollTop = previousScroll; $("more-events").hidden = events.length <= eventLimit;
  }
  function renderOutcome() {
    $("outcome-panel").hidden = !state.summary;
    const box = $("outcome-detail"); box.replaceChildren();
    if (!state.summary) return;
    for (const outcome of state.summary.outcomes || []) {
      const first = prepared.frames[0];
      const actor = first?.tick === 0 ? first.actors.find(actor => actor.side === outcome.side) : null;
      const initial = actor?.units.filter(unit => unit.role === "combat" && unit.active).length;
      const survival = M.withdrawalSurvival(outcome, initial);
      const survivalText = survival ? ` · training survival ${survival.surviving}/${survival.initial} (${percent(survival.fraction)}, ${survival.passed ? "meets" : "below"} 75%)` : "";
      box.append(element("p", "outcome-line", `Side ${outcome.side} · ${human(outcome.mission)} · referee objective ${outcome.success ? "met" : "not met"} · actor ${human(outcome.actor_status)} (${human(outcome.actor_reason)}) · survivors ${outcome.surviving_units} · losses ${outcome.losses}${survivalText}`));
    }
    const platoons = state.summary.platoon_outcomes || [], teams = state.summary.team_outcomes || [];
    const sides = new Set([...teams, ...platoons].map(value => value.side));
    for (const side of sides) {
      const outcome = teams.find(value => value.side === side), group = element("section", "team-outcome");
      group.append(element("h3", "", `Side ${side} · ${outcome ? "team totals" : "platoon objectives"}`));
      if (outcome) {
        group.append(details([
          ["Referee objectives", outcome.success ? "All met" : "Not all met"],
          ["Actor completion", outcome.actor_completed ? "All confirmed" : "Not all confirmed"],
          ["Surviving units", outcome.surviving_units], ["Team losses", outcome.losses], ["Reserve losses", outcome.reserve_losses]
        ]));
        group.append(element("p", "outcome-accounting-note", "Team totals include the reserve. Objective losses below follow assignment at the time of loss."));
        if (outcome.economy) {
          const economy = outcome.economy, card = element("div", "team-economy");
          card.append(element("h4", "", "Team economy"), details([
            ["Generated income", resources({ metal: economy.metal_generated, energy: economy.energy_generated })],
            ["Spent", resources({ metal: economy.metal_spent, energy: economy.energy_spent })],
            ["Overflow", resources({ metal: economy.metal_overflow, energy: economy.energy_overflow })],
            ["Stored", resources({ metal: economy.metal_stored, energy: economy.energy_stored })],
            ["Idle builders", `${number(economy.idle_builder_seconds)} s`],
            ["Stalled build power", `${number(economy.stalled_build_power_seconds)} s`]
          ]));
          group.append(card);
        }
        if (outcome.combat_value) {
          const value = outcome.combat_value, card = element("div", "team-combat-value");
          card.append(element("h4", "", "Team combat resource costs"), details([
            ["Initial", resources(value.initial)], ["Lost", resources(value.lost)], ["Surviving", resources(value.surviving)]
          ]));
          group.append(card);
        }
      }
      const objectives = element("div", "platoon-outcomes");
      for (const item of platoons.filter(value => value.side === side)) {
        const mission = item.mission, card = element("section", "platoon-outcome");
        card.append(element("h4", "", `Platoon ${item.platoon} · ${human(mission.kind)}`),
          element("p", "detail-subtitle", `Mission ${mission.id} · revision ${mission.revision}`),
          element("p", "outcome-objective", M.objectiveText(mission)), details([
            ["Referee objective", item.success ? "met" : "not met"],
            ["Success tick", item.objective_success_tick == null ? "Not recorded" : `tick ${item.objective_success_tick}`],
            ["Actor completion", item.actor_completed ? "Confirmed" : "Not confirmed"],
            ["Actor report", human(item.actor_status)], ["Actor reason", human(item.actor_reason)],
            ["Assigned survivors", item.surviving_units], ["Assigned losses", item.losses], ["Lost resource costs", resources(item.lost_resources)]
          ]));
        objectives.append(card);
      }
      group.append(objectives); box.append(group);
    }
  }
  function resources(value) { return `Metal ${number(value?.metal)} · Energy ${number(value?.energy)}`; }
  function choose(value) {
    selection = M.select(state, value) ? value : null; renderHierarchy(); renderSelection(); draw();
    if (annotationPanel) annotationPanel.refresh();
    text($("announcement"), selection ? `Selected ${selection.kind} ${selection.id}.` : "Selection cleared.");
  }
  function seek(value) { tick = Math.max(0, Math.min(data.final_tick, Math.round(Number(value) || 0))); fractionalTick = tick; render(); }
  function pause() { playing = false; if (animationFrame != null) cancelAnimationFrame(animationFrame); animationFrame = null; text($("play"), "▶ Play"); $("play").setAttribute("aria-label", "Play replay"); }
  function play() {
    if (playing) { pause(); return; }
    if (tick >= data.final_tick) seek(0);
    playing = true; lastTime = 0; fractionalTick = tick; text($("play"), "Ⅱ Pause"); $("play").setAttribute("aria-label", "Pause replay"); animationFrame = requestAnimationFrame(animate);
  }
  function animate(now) {
    if (!playing) return;
    if (lastTime) fractionalTick += Math.min(0.25, (now - lastTime) / 1000) * data.ticks_per_second * Number($("speed").value);
    lastTime = now;
    const next = Math.min(data.final_tick, Math.floor(fractionalTick));
    if (next !== tick) { tick = next; render(); }
    if (tick >= data.final_tick) pause();
    else animationFrame = requestAnimationFrame(animate);
  }
  function step(direction) {
    pause();
    const frames = prepared.frames;
    const index = direction > 0 ? M.before(frames, tick) : M.before(frames, tick - 1) - 1;
    seek(frames[Math.max(0, Math.min(frames.length - 1, index))].tick);
  }
  function setView(value, side) {
    if (!["side0", "side1", "referee"].includes(value)) return;
    pause(); mode = value; if (side != null) brainSide = Number(side) === 1 ? 1 : 0;
    selection = null; platoonId = null; eventLimit = 100; $("view-mode").value = mode; $("brain-side").value = String(brainSide);
    $("brain-control").hidden = mode !== "referee";
    document.querySelector(".perspective-bar").classList.toggle("referee", mode === "referee");
    text($("evidence-note"), mode === "referee" ? "REFEREE DATA · authoritative units. Decisions belong to the selected brain." : "Owned units and legally disclosed contacts only. Orders belong to this side."); render();
  }
  function draw() {
    if (!state) return;
    const rect = canvas.getBoundingClientRect(), width = rect.width, height = rect.height, ratio = Math.min(2, window.devicePixelRatio || 1);
    if (canvas.width !== Math.round(width * ratio) || canvas.height !== Math.round(height * ratio)) { canvas.width = Math.round(width * ratio); canvas.height = Math.round(height * ratio); }
    ctx.setTransform(ratio, 0, 0, ratio, 0, 0); ctx.clearRect(0, 0, width, height); ctx.fillStyle = "#111f32"; ctx.fillRect(0, 0, width, height);
    const mapX = Math.max(1, data.map_size.x), mapZ = Math.max(1, data.map_size.z);
    transform = V.project(data.map_size, { width, height }, camera);
    const { scale, offsetX, offsetZ } = transform;
    text($("map-zoom"), `${number(camera.zoom)}×`);
    hitTargets = [];
    assignmentIndex = null;
    ctx.fillStyle = "#14243a"; ctx.fillRect(offsetX, offsetZ, mapX * scale, mapZ * scale);
    drawTerrain(offsetX, offsetZ, mapX * scale, mapZ * scale, ratio);
    ctx.strokeStyle = "#24364d"; ctx.lineWidth = 1; ctx.beginPath();
    for (let n = 0; n <= 8; n++) {
      const x = offsetX + mapX * scale * n / 8, z = offsetZ + mapZ * scale * n / 8;
      ctx.moveTo(x, offsetZ); ctx.lineTo(x, offsetZ + mapZ * scale); ctx.moveTo(offsetX, z); ctx.lineTo(offsetX + mapX * scale, z);
    }
    ctx.stroke(); ctx.strokeStyle = "#3c4f65"; ctx.strokeRect(offsetX, offsetZ, mapX * scale, mapZ * scale);
    ctx.font = "8px Consolas,monospace"; ctx.fillStyle = "#70859e"; ctx.textAlign = "center";
    for (let n = 0; n <= 4; n++) ctx.fillText(String(Math.round(mapX * n / 4)), offsetX + mapX * scale * n / 4, offsetZ + mapZ * scale + 17);
    ctx.textAlign = "right";
    for (let n = 0; n <= 4; n++) ctx.fillText(String(Math.round(mapZ * n / 4)), offsetX - 9, offsetZ + mapZ * scale * n / 4 + 3);
    ctx.save(); ctx.beginPath(); ctx.rect(offsetX - 40, offsetZ - 40, mapX * scale + 80, mapZ * scale + 80); ctx.clip();
    drawMetal();
    drawFeatures();
    if ($("show-missions").checked) {
      if (state.referee) {
        for (const side of [0, 1]) {
          const context = refereeContext(side);
          for (const mission of context.team ? context.objectives : context.mission ? [context.mission] : []) drawMission(mission, side, context);
        }
      } else for (const mission of state.team ? state.objectives : state.mission ? [state.mission] : []) drawMission(mission, state.side, state);
    }
    const selected = M.select(state, selection);
    if (selected?.kind === "unit") {
      const unit = selected.item, x = transform.x(unit.position), z = transform.z(unit.position);
      if ($("show-range").checked && unit.range > 0) { ctx.beginPath(); ctx.arc(x, z, unit.range * scale, 0, Math.PI * 2); ctx.fillStyle = "#a9c9ec08"; ctx.fill(); ctx.strokeStyle = "#8daed455"; ctx.setLineDash([3, 5]); ctx.stroke(); ctx.setLineDash([]); }
      const command = selected.command;
      const destination = command?.command.destination;
      // This is recorded command history, not an inferred currently active
      // engine order. Proposal expiry limits dispatch, not movement duration.
      if (destination && selected.result?.accepted !== false) {
        const dx = transform.x(destination), dz = transform.z(destination); ctx.strokeStyle = "#d4dfeacc"; ctx.lineWidth = 1; ctx.setLineDash([4, 4]); ctx.beginPath(); ctx.moveTo(x, z); ctx.lineTo(dx, dz); ctx.stroke(); ctx.setLineDash([]);
        ctx.beginPath(); ctx.moveTo(dx - 5, dz - 5); ctx.lineTo(dx + 5, dz + 5); ctx.moveTo(dx + 5, dz - 5); ctx.lineTo(dx - 5, dz + 5); ctx.stroke(); ctx.font = "9px Consolas,monospace"; ctx.fillStyle = "#b8c8dc"; ctx.textAlign = "left"; ctx.fillText("last issued destination", dx + 8, dz - 5);
      }
    }
    for (const contact of state.contacts) drawContact(contact);
    // BAR draws structures beneath ground units, aircraft and commanders.
    const orderedUnits = [...state.units].sort((a,b) => (icons.lookup(a.definition)?.draw_order ?? 1) - (icons.lookup(b.definition)?.draw_order ?? 1));
    for (const unit of orderedUnits) drawUnit(unit);
    ctx.restore();
    ctx.textAlign = "right"; ctx.font = "8px Consolas,monospace"; ctx.fillStyle = "#60758e"; ctx.fillText(state.battlefield.valid ? "PUBLIC NATIVE MAP · X RIGHT / Z DOWN" : "SCHEMATIC · TERRAIN NOT RECORDED OR INVALID", width - 13, height - 12);
  }
  function initializeTerrain() {
    const t = prepared.battlefield, selector = $("movement-class");
    for (const control of ["show-terrain", "show-contours", "show-metal", "movement-class"]) $(control).disabled = !t.valid;
    if (t.valid) for (const layer of t.passability) {
      const option = element("option", "", layer.movement_class); option.value = layer.movement_class; selector.append(option);
    }
    renderTerrainStatus();
  }
  function renderTerrainStatus() {
    const t = prepared.battlefield;
    if (!t.valid) { text($("terrain-status"), `${t.error}. Older replays remain usable; no terrain is inferred from unit positions.`); return; }
    const h = t.heights, mask = t.passability.find(g => g.movement_class === $("movement-class").value);
    text($("terrain-status"), `Public immutable map: ${t.map_name} · height ${number(h.minimum)} to ${number(h.maximum)} (${h.cols} × ${h.rows} native samples, steps ${number(h.step_x)} × ${number(h.step_z)}) · contours approximate height only · ${mask ? `${mask.movement_class}: red cells blocked, unshaded cells terrain-passable (${mask.cols} × ${mask.rows})` : "select a named movement mask to see blocked cells"} · cyan diamonds: ${t.metal_nodes.length} metal nodes, labels are recorded yield values${t.continuous_metal_present ? "; continuous metal density is not recorded" : ""}. Masks exclude dynamic occupancy; colors do not establish slope limits or firing eligibility.`);
  }
  function drawTerrain(left, top, width, height, ratio) {
    const t = state.battlefield;
    if (!t.valid) return;
    // Cache public terrain independently of zoom. A 32× view must not allocate
    // a many-hundred-megapixel canvas or rebuild the terrain on every wheel step.
    const raster = V.rasterSize({x:t.width,z:t.depth},t.heights.cols,t.heights.rows);
    const pixelsX = raster.width, pixelsZ = raster.height,
      key = `${pixelsX}:${pixelsZ}:${$("show-terrain").checked}:${$("show-contours").checked}:${$("movement-class").value}`;
    if (terrainCache?.key !== key) {
      const layerCanvas = document.createElement("canvas"); layerCanvas.width = pixelsX; layerCanvas.height = pixelsZ;
      const brush = layerCanvas.getContext("2d"), sx = pixelsX / t.width, sz = pixelsZ / t.depth, h = t.heights;
      if ($("show-terrain").checked) {
        // Draw every native vertex interval, never a coarsened movement grid.
        for (let row = 0; row < Math.max(1, h.rows - 1); row++) for (let col = 0; col < Math.max(1, h.cols - 1); col++) {
          const x = h.cols === 1 ? 0 : h.origin_x + col * h.step_x, z = h.rows === 1 ? 0 : h.origin_z + row * h.step_z,
            dx = h.cols === 1 ? t.width : h.step_x, dz = h.rows === 1 ? t.depth : h.step_z,
            value = M.terrainHeight(t, x + dx / 2, z + dz / 2), level = (value - h.minimum) / Math.max(1, h.maximum - h.minimum);
          brush.fillStyle = value < t.water_level ? `hsl(205, 35%, ${19 + level * 17}%)` : `hsl(${115 - level * 60}, 12%, ${18 + level * 26}%)`;
          brush.fillRect(x * sx, z * sz, dx * sx + 0.5, dz * sz + 0.5);
        }
      }
      if ($("show-contours").checked && h.maximum > h.minimum) {
        brush.strokeStyle = "#d4e6df66"; brush.lineWidth = Math.max(0.7, ratio * 0.6); brush.beginPath();
        for (let k = 1; k < 7; k++) {
          const level = h.minimum + (h.maximum - h.minimum) * k / 7;
          for (let row = 0; row < h.rows - 1; row++) for (let col = 0; col < h.cols - 1; col++) {
            const x = h.origin_x + col * h.step_x, z = h.origin_z + row * h.step_z,
              corners = [[x, z, h.values[row * h.cols + col]], [x + h.step_x, z, h.values[row * h.cols + col + 1]],
                [x + h.step_x, z + h.step_z, h.values[(row + 1) * h.cols + col + 1]], [x, z + h.step_z, h.values[(row + 1) * h.cols + col]]], crosses = [];
            for (let edge = 0; edge < 4; edge++) {
              const a = corners[edge], b = corners[(edge + 1) % 4];
              if ((a[2] < level) === (b[2] < level)) continue;
              const fraction = (level - a[2]) / (b[2] - a[2]); crosses.push([(a[0] + (b[0] - a[0]) * fraction) * sx, (a[1] + (b[1] - a[1]) * fraction) * sz]);
            }
            for (let i = 0; i + 1 < crosses.length; i += 2) { brush.moveTo(...crosses[i]); brush.lineTo(...crosses[i + 1]); }
          }
        }
        brush.stroke();
      }
      const mask = t.passability.find(g => g.movement_class === $("movement-class").value);
      if (mask) {
        brush.fillStyle = "#f0757573";
        for (let row = 0; row < mask.rows; row++) for (let col = 0; col < mask.cols; col++) {
          if (!mask.passable[row * mask.cols + col]) brush.fillRect(col * mask.cell_size_x * sx, row * mask.cell_size_z * sz, mask.cell_size_x * sx, mask.cell_size_z * sz);
        }
      }
      terrainCache = { key, canvas: layerCanvas };
    }
    ctx.save(); ctx.imageSmoothingEnabled = false;
    ctx.drawImage(terrainCache.canvas, left, top, width, height); ctx.restore();
  }
  function drawMetal() {
    if (!state.battlefield.valid || !$("show-metal").checked) return;
    for (const node of state.battlefield.metal_nodes) {
      const x = transform.x(node), z = transform.z(node); ctx.beginPath(); ctx.moveTo(x, z - 4); ctx.lineTo(x + 4, z); ctx.lineTo(x, z + 4); ctx.lineTo(x - 4, z); ctx.closePath();
      ctx.fillStyle = "#77ecdc"; ctx.fill(); ctx.strokeStyle = "#163d44"; ctx.lineWidth = 1; ctx.stroke();
      ctx.font = "9px Consolas,monospace"; ctx.textAlign = "left"; ctx.fillStyle = "#9af1e5"; ctx.fillText(`M ${node.yield_value}`, x + 7, z - 5);
    }
  }
  function drawMission(mission, side, context) {
    let region = mission.region;
    if (mission.platoon != null) {
      // Team authority covers the map; label the legally known objective site.
      // The initial disclosed site remains known after a protected asset dies.
      const target = String(mission.target ?? mission.success?.target);
      let known = [...context.ownUnits, ...context.contacts].find(unit => String(unit.id) === target);
      if (!known) {
        const initial = initialSnapshot(side);
        known = [...initial.ownUnits, ...initial.contacts].find(unit => String(unit.id) === target);
      }
      region = known ? { center: known.position, radius: 0 } : { center: mission.rally, radius: 0 };
    }
    if (!region?.center) return;
    const x = transform.x(region.center), z = transform.z(region.center), r = region.radius * transform.scale;
    ctx.beginPath(); ctx.arc(x, z, Math.max(0, r), 0, Math.PI * 2); ctx.fillStyle = `${colors[side]}09`; ctx.fill(); ctx.strokeStyle = `${colors[side]}65`; ctx.setLineDash([5, 5]); ctx.lineWidth = 1; ctx.stroke(); ctx.setLineDash([]);
    ctx.fillStyle = `${colors[side]}a0`; ctx.font = "9px Consolas,monospace"; ctx.textAlign = "center";
    const label = `S${side}${mission.platoon == null ? "" : ` P${mission.platoon}`} ${human(mission.kind).toUpperCase()} · r${mission.revision}`;
    if (mission.platoon == null) ctx.fillText(label, x, z - Math.min(r, 58) - 8);
    else drawTeamLabel(label, x, z - Math.min(r, 58) - 8);
    const arrival = mission.success?.kind === "reach" ? mission.success.region : null;
    if (arrival?.center && Number.isFinite(arrival.radius) && arrival.radius > 0) {
      const ax = transform.x(arrival.center), az = transform.z(arrival.center), ar = arrival.radius * transform.scale;
      ctx.beginPath(); ctx.arc(ax, az, ar, 0, Math.PI * 2); ctx.fillStyle = `${colors[side]}18`; ctx.fill(); ctx.strokeStyle = `${colors[side]}cc`; ctx.setLineDash([2, 3]); ctx.stroke(); ctx.setLineDash([]);
      ctx.font = "9px Consolas,monospace"; ctx.fillStyle = colors[side]; ctx.textAlign = "left"; ctx.fillText(`arrival · r${number(arrival.radius)}`, ax + ar + 6, az - 6);
    }
    if (mission.rally) {
      const rx = transform.x(mission.rally), rz = transform.z(mission.rally); ctx.beginPath(); ctx.strokeStyle = `${colors[side]}a0`; ctx.moveTo(rx - 6, rz); ctx.lineTo(rx + 6, rz); ctx.moveTo(rx, rz - 6); ctx.lineTo(rx, rz + 6); ctx.stroke();
      ctx.font = "8px Consolas,monospace"; ctx.fillStyle = `${colors[side]}a0`; ctx.textAlign = "left";
      if (mission.platoon == null) ctx.fillText("rally", rx + 8, rz + 3);
      else drawTeamLabel(`P${mission.platoon} rally`, rx + 8, rz + 3);
    }
  }
  function drawTeamLabel(label, x, z) {
    const width = ctx.measureText(label).width;
    const left = x - (ctx.textAlign === "center" ? width / 2 : 0);
    // Keep complete string IDs readable near the edge of small maps.
    ctx.textAlign = "left";
    ctx.fillText(label, Math.max(transform.left, Math.min(transform.right - width, left)), z);
  }
  function renderDamageEvidence(box, damage, contact) {
    const card = element("div", "damage-evidence");
    card.append(element("strong", "", contact ? "Observed health-fraction loss" : "Observed HP loss"));
    card.append(element("p", "", damage?.lastTick == null
      ? "No comparable decrease observed"
      : `${number(contact ? damage.amount * 100 : damage.amount)} ${contact ? "percentage-point health-fraction" : "net HP"} decrease between ticks ${damage.fromTick} and ${damage.lastTick}`));
    card.append(element("small", "", contact
      ? "Continuous identified LOS samples only; no hidden HP or hit attribution."
      : "Red pulse marks the recorded endpoint, not an attributed hit."));
    box.append(card);
  }
  function drawDamagePulse(x, z, damage, markerRadius = 6) {
    if (!damage?.recent) return;
    // A larger radius keeps HP-loss and native-launch evidence distinct.
    ctx.beginPath(); ctx.arc(x, z, Math.max(14,markerRadius+6), 0, Math.PI * 2);
    ctx.strokeStyle = `rgba(255, 92, 105, ${0.85 - (state.tick - damage.lastTick) * 0.08})`;
    ctx.lineWidth = 2.5; ctx.stroke();
  }
  function drawContact(contact) {
    const x = transform.x(contact.position), z = transform.z(contact.position);
    const current = contact.visibility === "line_of_sight", memory = ["ghost", "remembered"].includes(contact.visibility);
    const selected = selection?.kind === "contact" && selection.id === String(contact.id);
    if ($("show-errors").checked && contact.position_error > 0) {
      ctx.beginPath(); ctx.arc(x, z, contact.position_error * transform.scale, 0, Math.PI * 2); ctx.fillStyle = "#8da4b409"; ctx.fill(); ctx.strokeStyle = "#8da4b435"; ctx.setLineDash([2, 4]); ctx.stroke(); ctx.setLineDash([]);
    }
    const hostileColor = colors[1 - state.side];
    const definition=I.definitionFor(contact,true);
    const iconRadius=definition ? icons.draw(ctx,definition,x,z,current?hostileColor:"#9090aa",{opacity:memory?0.55:1}) : null;
    if (selected) ring(x, z, iconRadius ?? 6);
    if (iconRadius===0)return;
    if (iconRadius==null) {
    ctx.strokeStyle = current ? hostileColor : memory ? "#9090aa" : "#77b3bb"; ctx.fillStyle = "#15283c"; ctx.lineWidth = 1.5; ctx.setLineDash(memory ? [2, 3] : []); ctx.beginPath();
    if (contact.visibility === "ghost") ctx.rect(x - 6, z - 6, 12, 12);
    else if (current || memory) ctx.arc(x, z, 6, 0, Math.PI * 2);
    else { ctx.moveTo(x, z - 7); ctx.lineTo(x + 7, z); ctx.lineTo(x, z + 7); ctx.lineTo(x - 7, z); ctx.closePath(); }
    ctx.fill(); ctx.stroke(); ctx.setLineDash([]);
    } else if (memory) {
      const r=iconRadius+2;ctx.strokeStyle="#9090aa";ctx.lineWidth=1;ctx.setLineDash([2,3]);ctx.strokeRect(x-r,z-r,2*r,2*r);ctx.setLineDash([]);
    }
    drawDamagePulse(x, z, state.contactDamage[String(contact.id)],iconRadius ?? 6);
    ctx.font = "8px Consolas,monospace"; ctx.textAlign = "center"; ctx.fillStyle = "#a0b2c7";
    const label = current ? (selected ? contact.identity ?? "unknown" : "") : contact.visibility === "radar" ? `RADAR ${contact.identity ?? "?"}` : contact.visibility === "sonar" ? `SONAR ${contact.identity ?? "?"}` : `${human(contact.visibility).toUpperCase()}${contact.age_seconds > 0 ? ` ${number(contact.age_seconds)}s` : ""}`;
    ctx.fillText(label, x, z + (iconRadius ?? 6) + 13);
    if ($("show-health").checked && contact.health_fraction != null) healthBar(x, z, contact.health_fraction, current ? hostileColor : "#98aebd",iconRadius ?? 6);
    hitTargets.push({ x, z, selection: { kind: "contact", id: String(contact.id) } });
  }
  const featureDash = { map_feature: [], wreck: [5, 3], heap: [1.5, 3], unclassified: [2, 2] };
  function drawFeatures() {
    if (!state.features?.recorded || !$("show-features").checked) return;
    for (const feature of state.features.present) drawFeature(feature);
  }
  function drawFeature(feature) {
    const chosen = selection?.kind === "feature" && selection.id === String(feature.id), box = feature.footprint;
    const cx = transform.x(feature.position), cz = transform.z(feature.position);
    let reach, distance;
    ctx.save(); ctx.setLineDash(featureDash[feature.kind] || []); ctx.strokeStyle = chosen ? "#f1f6ff" : "#a49f92"; ctx.fillStyle = "#a49f9238"; ctx.lineWidth = chosen ? 2 : 1.2; ctx.beginPath();
    if (box) {
      const left = transform.x({ x: box.min_x }), top = transform.z({ z: box.min_z });
      const width = Math.max(4, (box.max_x - box.min_x) * transform.scale), height = Math.max(4, (box.max_z - box.min_z) * transform.scale);
      ctx.rect(left, top, width, height); reach = Math.max(width, height) / 2;
      distance = (x, z) => Math.hypot(Math.max(left - x, 0, x - left - width), Math.max(top - z, 0, z - top - height));
    } else {
      reach = Math.max(3, feature.radius * transform.scale); ctx.arc(cx, cz, reach, 0, Math.PI * 2);
      distance = (x, z) => Math.max(0, Math.hypot(x - cx, z - cz) - reach);
    }
    ctx.fill(); ctx.stroke(); ctx.setLineDash([]);
    if ($("show-headings").checked && typeof feature.heading === "number") {
      ctx.beginPath(); ctx.moveTo(cx, cz); ctx.lineTo(cx + Math.cos(feature.heading) * reach, cz + Math.sin(feature.heading) * reach); ctx.strokeStyle = "#c9c4b6"; ctx.lineWidth = 1; ctx.stroke();
    }
    if ($("show-health").checked && feature.max_health > 0 && feature.current_health < feature.max_health) healthBar(cx, cz - reach + 17, feature.current_health / feature.max_health, "#a49f92");
    ctx.restore();
    // Edge distance plus a bias lets a nearby player unit win the same click.
    hitTargets.push({ distance: (x, z) => distance(x, z) + 10, selection: { kind: "feature", id: String(feature.id) } });
  }
  function ring(x, z, radius = 6) { ctx.beginPath(); ctx.arc(x, z, Math.max(13,radius+4), 0, Math.PI * 2); ctx.strokeStyle = "#f1f6ff"; ctx.lineWidth = 1.5; ctx.stroke(); }
  function healthBar(x, z, fraction, color, radius = 6) { const top=z-Math.max(17,radius+8); ctx.fillStyle = "#08121fb0"; ctx.fillRect(x - 10, top, 20, 3); ctx.fillStyle = fraction < 0.3 ? "#ef9c7c" : color; ctx.fillRect(x - 10, top, 20 * Math.max(0, Math.min(1, fraction)), 3); }
  function drawUnit(unit) {
    const x = transform.x(unit.position), z = transform.z(unit.position), color = colors[unit.side] || "#becadd";
    const iconRadius=icons.draw(ctx,I.definitionFor(unit),x,z,color,{inactive:!unit.active});
    if (selection?.kind === "unit" && selection.id === String(unit.id)) ring(x, z,iconRadius ?? 6);
    if (iconRadius===0)return;
    if (iconRadius==null) {
    ctx.strokeStyle = color; ctx.fillStyle = `${color}3c`; ctx.lineWidth = 1.6; ctx.setLineDash(unit.active ? [] : [2, 2]); ctx.beginPath();
    if (unit.role === "factory") ctx.rect(x - 7, z - 7, 14, 14);
    else if (unit.role === "builder") { for (let n = 0; n < 6; n++) { const a = n * Math.PI / 3; if (n) ctx.lineTo(x + Math.cos(a) * 7, z + Math.sin(a) * 7); else ctx.moveTo(x + 7, z); } ctx.closePath(); }
    else ctx.arc(x, z, 6, 0, Math.PI * 2);
    ctx.fill(); ctx.stroke(); ctx.setLineDash([]);
    }
    const launches = state.launches[String(unit.id)];
    if (launches?.recent) {
      // This halo marks only a recorded native counter increase, independent of
      // the direction overlay. Contacts never enter this drawing path.
      ctx.beginPath(); ctx.arc(x, z, Math.max(10,(iconRadius ?? 6)+3), 0, Math.PI * 2);
      ctx.strokeStyle = `rgba(255, 216, 139, ${0.7 - (state.tick - launches.lastTick) * 0.07})`;
      ctx.lineWidth = 2; ctx.stroke();
    }
    drawDamagePulse(x, z, state.damage[String(unit.id)],iconRadius ?? 6);
    if ($("show-headings").checked) {
      if (typeof unit.heading === "number") {
        const c = Math.cos(unit.heading), s = Math.sin(unit.heading), length = 13;
        ctx.beginPath(); ctx.moveTo(x + c * 4, z + s * 4); ctx.lineTo(x + c * length, z + s * length); ctx.lineTo(x + c * 9 - s * 3, z + s * 9 + c * 3); ctx.moveTo(x + c * length, z + s * length); ctx.lineTo(x + c * 9 + s * 3, z + s * 9 - c * 3); ctx.strokeStyle = "#e3ebf7"; ctx.lineWidth = 1.5; ctx.stroke();
      }
      if (typeof unit.weapon_heading === "number") {
        const c = Math.cos(unit.weapon_heading), s = Math.sin(unit.weapon_heading);
        ctx.beginPath(); ctx.moveTo(x, z); ctx.lineTo(x + c * 23, z + s * 23); ctx.strokeStyle = "#efc469"; ctx.lineWidth = 1; ctx.stroke(); ctx.fillStyle = "#efc469"; ctx.fillRect(x + c * 23 - 1, z + s * 23 - 1, 2, 2);
      }
    }
    if ($("show-health").checked && unit.max_health > 0) healthBar(x, z, unit.health / unit.max_health, color,iconRadius ?? 6);
    if (!unit.active) { ctx.font = "8px Consolas,monospace"; ctx.textAlign = "center"; ctx.fillStyle = "#becbdb"; ctx.fillText("BUILDING", x, z + (iconRadius ?? 6) + 14); }
    if (state.team && unit.side === state.side) {
      const assignment = assignmentFor(String(unit.id));
      if (assignment) {
        const label = assignment.state === "assigned" ? `P${shortId(assignment.platoon)}` : `${human(assignment.state)}${assignment.platoon == null ? "" : ` · P${shortId(assignment.platoon)}`}`;
        ctx.font = "8px Consolas,monospace"; ctx.textAlign = "center"; ctx.fillStyle = color; ctx.fillText(label, x, z + (iconRadius ?? 6) + 23);
      }
    }
    hitTargets.push({ x, z, selection: { kind: "unit", id: String(unit.id) } });
  }
  function initialize() {
    data = JSON.parse($("ach-data").textContent); prepared = M.prepare(data);
    camera=V.fit(data.map_size);
    icons=I.create(JSON.parse($("ach-icon-data").textContent),{onLoad:draw});
    V.bind(canvas,{getView:()=>({map:data.map_size,camera}),update:next=>{camera=next;draw();},onDrag:active=>canvas.classList.toggle("panning",active)});
    $("map-fit").addEventListener("click",()=>{camera=V.fit(data.map_size);draw();});
    initializeTerrain();
    text($("episode-name"), data.name); document.title = `ACH · ${data.name} · Replay inspector`;
    text($("episode-meta"), `Seed ${data.seed} · ${data.ticks_per_second} ticks/s · ${data.map_size.x} × ${data.map_size.z} world units`);
    if (data.capture_mode === "live_native_pass") {
      text(document.querySelector(".verification strong"), "Live native capture");
      text($("verified-meta"), "Recorded during the original run");
      text(document.querySelector(".eyebrow"), "EPISODE / LIVE NATIVE CAPTURE");
    } else text($("verified-meta"), `${data.verified_ticks.toLocaleString()} native ticks checked`);
    text($("sample-note"), `WORLD STRIDE ${data.sample_stride} · DECISION TICKS EXACT`);
    text($("end-label"), `END ${data.final_tick.toLocaleString()}`);
    $("scrubber").max = String(data.final_tick); $("tick-input").max = String(data.final_tick);
    $("play").addEventListener("click", play);
    $("step-back").addEventListener("click", () => step(-1)); $("step-forward").addEventListener("click", () => step(1));
    $("scrubber").addEventListener("input", event => { pause(); seek(event.target.value); });
    $("jump").addEventListener("click", () => { pause(); seek($("tick-input").value); });
    $("tick-input").addEventListener("keydown", event => { if (event.key === "Enter") { pause(); seek(event.target.value); } });
    $("view-mode").addEventListener("change", event => setView(event.target.value)); $("brain-side").addEventListener("change", event => setView(mode, event.target.value));
    $("platoon-select").addEventListener("change", event => setPlatoon(event.target.value));
    for (const id of ["show-missions", "show-health", "show-headings", "show-errors", "show-range", "show-features"]) $(id).addEventListener("change", draw);
    for (const id of ["show-terrain", "show-contours", "show-metal", "movement-class"]) $(id).addEventListener("change", () => { renderTerrainStatus(); draw(); });
    for (const id of ["event-tier", "show-routine"]) $(id).addEventListener("change", () => { eventLimit = 100; renderEvents(); });
    $("event-search").addEventListener("input", () => { eventLimit = 100; renderEvents(); });
    $("more-events").addEventListener("click", () => { eventLimit += 100; renderEvents(); });
    $("clear-selection").addEventListener("click", () => choose(null));
    canvas.addEventListener("click", event => {
      if(event.button!==0)return;
      const rect = canvas.getBoundingClientRect(), x = event.clientX - rect.left, z = event.clientY - rect.top;
      let nearest = null, distance = 18;
      for (const target of hitTargets) { const d = target.distance ? target.distance(x, z) : Math.hypot(target.x - x, target.z - z); if (d <= distance) { nearest = target; distance = d; } }
      choose(nearest?.selection || null);
    });
    document.addEventListener("keydown", event => {
      if (["INPUT", "SELECT", "TEXTAREA", "BUTTON"].includes(event.target.tagName)) return;
      if (event.key === " ") { event.preventDefault(); play(); }
      else if (event.key === "ArrowLeft") { event.preventDefault(); step(-1); }
      else if (event.key === "ArrowRight") { event.preventDefault(); step(1); }
      else if (event.key === "Escape") choose(null);
    });
    if (typeof ResizeObserver !== "undefined") new ResizeObserver(draw).observe(canvas);
    else window.addEventListener("resize", draw);
    // Read-only state access plus the same user actions aid local browser qualification.
    globalThis.ACHInspector = { state: () => state, viewport:()=>({...camera}), select: choose, seek: value => { pause(); seek(value); }, setView };
    if (globalThis.ACHAnnotations) annotationPanel = globalThis.ACHAnnotations.mountPanel($("annotation-panel"), {
      data, getContext: () => ({ tick, mode, state, selection, platoonId }), isRoutine, pause,
      seek: value => { pause(); seek(value); }, setView
    });
    render();
  }
  try { initialize(); } catch (error) { $("error").hidden = false; text($("error"), `Unable to open this recording: ${error.message}`); }
})();
