(function () {
  "use strict";
  const $ = name => document.getElementById(name);
  const M = globalThis.ACHModel;
  const colors = ["#59a5ff", "#f0a15d"];
  let data, prepared, state, tick = 0, mode = "side0", brainSide = 0, selection = null;
  let playing = false, lastTime = 0, fractionalTick = 0, eventLimit = 100, animationFrame = null;
  let hitTargets = [], transform = null;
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
    state = M.snapshot(prepared, tick, mode, brainSide);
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
    renderMetrics(); renderHierarchy(); renderMission(); renderSelection(); renderEvents(); renderOutcome(); draw();
  }
  function renderMetrics() {
    const box = $("actor-metrics"); box.replaceChildren();
    for (const [value, label] of [[state.ownUnits.length, "Owned units"], [number(state.resources?.metal), "Metal · actor"], [number(state.resources?.energy), "Energy · actor"]]) {
      const metric = element("div", "metric"); metric.append(element("span", "", value), element("small", "", label)); box.append(metric);
    }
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
  function renderMission() {
    const box = $("mission-detail"); box.replaceChildren();
    const mission = state.mission, report = state.report;
    if (!mission) { empty(box, "No mission recorded by this tick."); return; }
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
    if (selected.kind === "contact") {
      box.append(element("div", "detail-title", item.identity ?? "Unknown contact"), element("p", "detail-subtitle", `Contact ${item.id}`));
      box.append(details([["Disclosure", human(item.visibility)], ["Position", position(item.position)], ["Position error", `${number(item.position_error)} world units`], ["Age", `${number(item.age_seconds)} s`], ["Health", percent(item.health_fraction)], ["Heading", "Unknown · not disclosed"]]));
      empty(box, "Contacts carry no inferred orders, ownership, or weapon direction."); return;
    }
    box.append(element("div", "detail-title", item.definition), element("p", "detail-subtitle", `Unit ${item.id}`));
    let owner = "No ownership recorded for this brain";
    if (selected.ownership) {
      const id = String(selected.ownership.owner), squad = state.hierarchy.squads.find(group => group.owner === id);
      const name = id === "3" ? "Quartermaster" : squad?.id != null ? `Squad ${squad.id}` : `Controller ${id}`;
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
    if (selected.command) {
      const command = selected.command;
      let status = selected.result ? (selected.result.accepted ? "Command accepted" : `Command rejected: ${selected.result.reason ?? "no reason recorded"}`) : "Issued proposal · no feedback recorded yet";
      if (command.valid_until != null && command.valid_until <= tick) status += " · proposal dispatch window elapsed; accepted orders can continue";
      box.append(element("p", "detail-subtitle", `Latest command · tick ${command.tick} · ${status}`));
      box.append(element("pre", "command-box", JSON.stringify(command.command, null, 2)));
      box.append(element("p", "detail-subtitle", `Proposal ${command.id} · owner ${command.owner} · epoch ${command.epoch}`));
    } else empty(box, item.side === state.side ? "No issued command recorded for this unit by this tick." : "Switch the inspected brain to this side to inspect its recorded commands.");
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
      button.append(element("span", "event-tick", `t ${event.tick}`), element("span", "event-tier", human(event.tier)), element("span", "event-name", human(event.event)), element("span", "event-detail", event.detail));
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
  }
  function choose(value) {
    selection = M.select(state, value) ? value : null; renderHierarchy(); renderSelection(); draw();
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
    selection = null; eventLimit = 100; $("view-mode").value = mode; $("brain-side").value = String(brainSide);
    $("brain-control").hidden = mode !== "referee";
    document.querySelector(".perspective-bar").classList.toggle("referee", mode === "referee");
    text($("evidence-note"), mode === "referee" ? "REFEREE DATA · authoritative units. Decisions belong to the selected brain." : "Owned units and legally disclosed contacts only. Orders belong to this side."); render();
  }
  function draw() {
    if (!state) return;
    const rect = canvas.getBoundingClientRect(), width = rect.width, height = rect.height, ratio = Math.min(2, window.devicePixelRatio || 1);
    if (canvas.width !== Math.round(width * ratio) || canvas.height !== Math.round(height * ratio)) { canvas.width = Math.round(width * ratio); canvas.height = Math.round(height * ratio); }
    ctx.setTransform(ratio, 0, 0, ratio, 0, 0); ctx.clearRect(0, 0, width, height); ctx.fillStyle = "#111f32"; ctx.fillRect(0, 0, width, height);
    const mapX = Math.max(1, data.map_size.x), mapZ = Math.max(1, data.map_size.z), padding = 43;
    const scale = Math.min((width - padding * 2) / mapX, (height - padding * 2) / mapZ);
    const offsetX = (width - mapX * scale) / 2, offsetZ = (height - mapZ * scale) / 2;
    transform = { x: p => offsetX + p.x * scale, z: p => offsetZ + p.z * scale, scale };
    hitTargets = [];
    ctx.fillStyle = "#14243a"; ctx.fillRect(offsetX, offsetZ, mapX * scale, mapZ * scale);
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
    ctx.save(); ctx.beginPath(); ctx.rect(offsetX - 14, offsetZ - 14, mapX * scale + 28, mapZ * scale + 28); ctx.clip();
    if ($("show-missions").checked) {
      if (state.referee) {
        for (const side of [0, 1]) { const mission = M.snapshot(prepared, tick, "referee", side).mission; if (mission) drawMission(mission, side); }
      } else if (state.mission) drawMission(state.mission, state.side);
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
    for (const unit of state.units) drawUnit(unit);
    ctx.restore();
    ctx.textAlign = "right"; ctx.font = "8px Consolas,monospace"; ctx.fillStyle = "#60758e"; ctx.fillText("SCHEMATIC · WORLD UNITS · NO TERRAIN LAYER", width - 13, height - 12);
  }
  function drawMission(mission, side) {
    if (!mission.region?.center) return;
    const x = transform.x(mission.region.center), z = transform.z(mission.region.center), r = mission.region.radius * transform.scale;
    ctx.beginPath(); ctx.arc(x, z, Math.max(0, r), 0, Math.PI * 2); ctx.fillStyle = `${colors[side]}09`; ctx.fill(); ctx.strokeStyle = `${colors[side]}65`; ctx.setLineDash([5, 5]); ctx.lineWidth = 1; ctx.stroke(); ctx.setLineDash([]);
    ctx.fillStyle = `${colors[side]}a0`; ctx.font = "9px Consolas,monospace"; ctx.textAlign = "center"; ctx.fillText(`S${side} ${human(mission.kind).toUpperCase()} · r${mission.revision}`, x, z - Math.min(r, 58) - 8);
    const arrival = mission.success?.kind === "reach" ? mission.success.region : null;
    if (arrival?.center && Number.isFinite(arrival.radius) && arrival.radius > 0) {
      const ax = transform.x(arrival.center), az = transform.z(arrival.center), ar = arrival.radius * transform.scale;
      ctx.beginPath(); ctx.arc(ax, az, ar, 0, Math.PI * 2); ctx.fillStyle = `${colors[side]}18`; ctx.fill(); ctx.strokeStyle = `${colors[side]}cc`; ctx.setLineDash([2, 3]); ctx.stroke(); ctx.setLineDash([]);
      ctx.font = "9px Consolas,monospace"; ctx.fillStyle = colors[side]; ctx.textAlign = "left"; ctx.fillText(`arrival · r${number(arrival.radius)}`, ax + ar + 6, az - 6);
    }
    if (mission.rally) {
      const rx = transform.x(mission.rally), rz = transform.z(mission.rally); ctx.beginPath(); ctx.strokeStyle = `${colors[side]}a0`; ctx.moveTo(rx - 6, rz); ctx.lineTo(rx + 6, rz); ctx.moveTo(rx, rz - 6); ctx.lineTo(rx, rz + 6); ctx.stroke();
      ctx.font = "8px Consolas,monospace"; ctx.fillStyle = `${colors[side]}a0`; ctx.textAlign = "left"; ctx.fillText("rally", rx + 8, rz + 3);
    }
  }
  function drawContact(contact) {
    const x = transform.x(contact.position), z = transform.z(contact.position);
    const current = contact.visibility === "line_of_sight", memory = ["ghost", "remembered"].includes(contact.visibility);
    const selected = selection?.kind === "contact" && selection.id === String(contact.id);
    if ($("show-errors").checked && contact.position_error > 0) {
      ctx.beginPath(); ctx.arc(x, z, contact.position_error * transform.scale, 0, Math.PI * 2); ctx.fillStyle = "#8da4b409"; ctx.fill(); ctx.strokeStyle = "#8da4b435"; ctx.setLineDash([2, 4]); ctx.stroke(); ctx.setLineDash([]);
    }
    if (selected) ring(x, z);
    const hostileColor = colors[1 - state.side];
    ctx.strokeStyle = current ? hostileColor : memory ? "#9090aa" : "#77b3bb"; ctx.fillStyle = "#15283c"; ctx.lineWidth = 1.5; ctx.setLineDash(memory ? [2, 3] : []); ctx.beginPath();
    if (contact.visibility === "ghost") ctx.rect(x - 6, z - 6, 12, 12);
    else if (current || memory) ctx.arc(x, z, 6, 0, Math.PI * 2);
    else { ctx.moveTo(x, z - 7); ctx.lineTo(x + 7, z); ctx.lineTo(x, z + 7); ctx.lineTo(x - 7, z); ctx.closePath(); }
    ctx.fill(); ctx.stroke(); ctx.setLineDash([]);
    ctx.font = "8px Consolas,monospace"; ctx.textAlign = "center"; ctx.fillStyle = "#a0b2c7";
    const label = current ? (selected ? contact.identity ?? "unknown" : "") : contact.visibility === "radar" ? `RADAR ${contact.identity ?? "?"}` : contact.visibility === "sonar" ? `SONAR ${contact.identity ?? "?"}` : `${human(contact.visibility).toUpperCase()}${contact.age_seconds > 0 ? ` ${number(contact.age_seconds)}s` : ""}`;
    ctx.fillText(label, x, z + 19);
    if ($("show-health").checked && contact.health_fraction != null) healthBar(x, z, contact.health_fraction, current ? hostileColor : "#98aebd");
    hitTargets.push({ x, z, selection: { kind: "contact", id: String(contact.id) } });
  }
  function ring(x, z) { ctx.beginPath(); ctx.arc(x, z, 13, 0, Math.PI * 2); ctx.strokeStyle = "#f1f6ff"; ctx.lineWidth = 1.5; ctx.stroke(); }
  function healthBar(x, z, fraction, color) { ctx.fillStyle = "#08121fb0"; ctx.fillRect(x - 10, z - 17, 20, 3); ctx.fillStyle = fraction < 0.3 ? "#ef9c7c" : color; ctx.fillRect(x - 10, z - 17, 20 * Math.max(0, Math.min(1, fraction)), 3); }
  function drawUnit(unit) {
    const x = transform.x(unit.position), z = transform.z(unit.position), color = colors[unit.side] || "#becadd";
    if (selection?.kind === "unit" && selection.id === String(unit.id)) ring(x, z);
    ctx.strokeStyle = color; ctx.fillStyle = `${color}3c`; ctx.lineWidth = 1.6; ctx.setLineDash(unit.active ? [] : [2, 2]); ctx.beginPath();
    if (unit.role === "factory") ctx.rect(x - 7, z - 7, 14, 14);
    else if (unit.role === "builder") { for (let n = 0; n < 6; n++) { const a = n * Math.PI / 3; if (n) ctx.lineTo(x + Math.cos(a) * 7, z + Math.sin(a) * 7); else ctx.moveTo(x + 7, z); } ctx.closePath(); }
    else ctx.arc(x, z, 6, 0, Math.PI * 2);
    ctx.fill(); ctx.stroke(); ctx.setLineDash([]);
    const launches = state.launches[String(unit.id)];
    if (launches?.recent) {
      // This halo marks only a recorded native counter increase, independent of
      // the direction overlay. Contacts never enter this drawing path.
      ctx.beginPath(); ctx.arc(x, z, 10, 0, Math.PI * 2);
      ctx.strokeStyle = `rgba(255, 216, 139, ${0.7 - (state.tick - launches.lastTick) * 0.07})`;
      ctx.lineWidth = 2; ctx.stroke();
    }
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
    if ($("show-health").checked && unit.max_health > 0) healthBar(x, z, unit.health / unit.max_health, color);
    if (!unit.active) { ctx.font = "8px Consolas,monospace"; ctx.textAlign = "center"; ctx.fillStyle = "#becbdb"; ctx.fillText("BUILDING", x, z + 20); }
    hitTargets.push({ x, z, selection: { kind: "unit", id: String(unit.id) } });
  }
  function initialize() {
    data = JSON.parse($("ach-data").textContent); prepared = M.prepare(data);
    text($("episode-name"), data.name); document.title = `ACH · ${data.name} · Replay inspector`;
    text($("episode-meta"), `Seed ${data.seed} · ${data.ticks_per_second} ticks/s · ${data.map_size.x} × ${data.map_size.z} world units`);
    text($("verified-meta"), `${data.verified_ticks.toLocaleString()} native ticks checked`);
    text($("sample-note"), `WORLD STRIDE ${data.sample_stride} · DECISION TICKS EXACT`);
    text($("end-label"), `END ${data.final_tick.toLocaleString()}`);
    $("scrubber").max = String(data.final_tick); $("tick-input").max = String(data.final_tick);
    $("play").addEventListener("click", play);
    $("step-back").addEventListener("click", () => step(-1)); $("step-forward").addEventListener("click", () => step(1));
    $("scrubber").addEventListener("input", event => { pause(); seek(event.target.value); });
    $("jump").addEventListener("click", () => { pause(); seek($("tick-input").value); });
    $("tick-input").addEventListener("keydown", event => { if (event.key === "Enter") { pause(); seek(event.target.value); } });
    $("view-mode").addEventListener("change", event => setView(event.target.value)); $("brain-side").addEventListener("change", event => setView(mode, event.target.value));
    for (const id of ["show-missions", "show-health", "show-headings", "show-errors", "show-range"]) $(id).addEventListener("change", draw);
    for (const id of ["event-tier", "show-routine"]) $(id).addEventListener("change", () => { eventLimit = 100; renderEvents(); });
    $("event-search").addEventListener("input", () => { eventLimit = 100; renderEvents(); });
    $("more-events").addEventListener("click", () => { eventLimit += 100; renderEvents(); });
    $("clear-selection").addEventListener("click", () => choose(null));
    canvas.addEventListener("click", event => {
      const rect = canvas.getBoundingClientRect(), x = event.clientX - rect.left, z = event.clientY - rect.top;
      let nearest = null, distance = 18;
      for (const target of hitTargets) { const d = Math.hypot(target.x - x, target.z - z); if (d <= distance) { nearest = target; distance = d; } }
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
    globalThis.ACHInspector = { state: () => state, select: choose, seek: value => { pause(); seek(value); }, setView };
    render();
  }
  try { initialize(); } catch (error) { $("error").hidden = false; text($("error"), `Unable to open this recording: ${error.message}`); }
})();
