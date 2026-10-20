// Development-only browser qualification; the exported viewer needs no Node.
"use strict";
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const { pathToFileURL } = require("node:url");

const options = {};
for (let i = 2; i < process.argv.length; i += 2) {
  const key = process.argv[i];
  if (!key.startsWith("--") || !process.argv[i + 1]) throw new Error(`Expected --option VALUE: ${key}`);
  options[key.slice(2)] = process.argv[i + 1];
}
for (const key of ["replay", "radar", "combat", "screenshots"]) {
  if (!options[key]) throw new Error(`Required --${key} PATH`);
}
const { chromium } = require(options["playwright-module"] || "playwright-core");
const screenshotRoot = path.resolve(options.screenshots);
fs.mkdirSync(screenshotRoot, { recursive: true });
const errors = [];
const checks = [];
const check = message => { checks.push(message); console.log(`PASS ${message}`); };

(async () => {
  const browser = await chromium.launch({ headless: true, ...(options.browser ? { executablePath: options.browser } : {}) });
  try {
    const context = await browser.newContext({ viewport: { width: 1440, height: 1000 } });
    const page = await context.newPage();
    page.on("pageerror", error => errors.push(error.message));
    page.on("request", request => {
      if (/^https?:/.test(request.url())) errors.push(`Unexpected network request: ${request.url()}`);
    });
    async function load(file) {
      await page.goto(pathToFileURL(path.resolve(file)).href);
      await page.waitForFunction(() => !!window.ACHInspector);
      assert.equal(await page.locator("#error").isVisible(), false);
      return page.locator("#ach-data").evaluate(node => JSON.parse(node.textContent));
    }
    async function seek(tick) {
      await page.locator("#tick-input").fill(String(tick));
      await page.locator("#jump").click();
      await page.waitForFunction(value => window.ACHInspector.state().tick === value, tick);
    }
    async function screenshot(name) {
      await page.screenshot({ path: path.join(screenshotRoot, `${name}.png`) });
    }
    const reinforcement = await load(options.replay);
    assert.equal(await page.locator("#view-mode").inputValue(), "side0");
    assert.equal(await page.locator("#outcome-panel").isVisible(), false);
    const initialMission = reinforcement.decisions.find(d => d.side === 0 && d.mission)?.mission;
    if (initialMission?.success?.kind === "protect_until") {
      const missionText = await page.locator("#mission-detail").innerText();
      assert.ok(missionText.includes(`Protect unit ${initialMission.success.target} through tick ${initialMission.success.tick}`));
      assert.match(missionText, /Protected asset/i);
      assert.match(missionText, /fixture-factory/i);
    }
    const mapBox = await page.locator("#map").boundingBox();
    const firstUnit = reinforcement.frames[0].actors[0].units[0];
    const scale = Math.min((mapBox.width - 86) / reinforcement.map_size.x, (mapBox.height - 86) / reinforcement.map_size.z);
    await page.locator("#map").click({ position: {
      x: (mapBox.width - reinforcement.map_size.x * scale) / 2 + firstUnit.position.x * scale,
      y: (mapBox.height - reinforcement.map_size.z * scale) / 2 + firstUnit.position.z * scale,
    } });
    assert.match(await page.locator("#selection-detail").innerText(), new RegExp(firstUnit.id));
    await page.locator("#clear-selection").click();
    await page.locator("#step-forward").click();
    assert.equal(await page.evaluate(() => window.ACHInspector.state().tick), 1);
    await page.locator("#step-back").click();
    assert.equal(await page.evaluate(() => window.ACHInspector.state().tick), 0);
    await page.locator("#speed").selectOption("2");
    await page.locator("#play").click();
    await page.waitForFunction(() => window.ACHInspector.state().tick >= 3);
    await page.locator("#play").click();
    const stopped = await page.evaluate(() => window.ACHInspector.state().tick);
    await page.waitForTimeout(120);
    assert.equal(await page.evaluate(() => window.ACHInspector.state().tick), stopped);
    check("offline load, canvas selection, step, speed and play/pause controls");

    const handoff = reinforcement.decisions.find(d => d.side === 0 && d.events.some(e => e.event === "handoff"));
    assert.ok(handoff, "recorded reinforcement handoff");
    const unit = handoff.events.find(e => e.event === "handoff").unit;
    await seek(handoff.tick - 1);
    await page.locator(`[data-unit-id="${unit}"]`).click();
    assert.match(await page.locator("#selection-detail").innerText(), /Quartermaster/i);
    await seek(handoff.tick);
    assert.match(await page.locator("#selection-detail").innerText(), /Squad 1/i);
    await screenshot("reinforcement-handoff-desktop");
    await seek(handoff.tick - 1);
    assert.match(await page.locator("#selection-detail").innerText(), /Quartermaster/i);
    check("real hierarchy click, handoff ownership and backward scrub");
    await seek(reinforcement.final_tick);
    await page.locator("#event-tier").selectOption("quartermaster");
    await page.locator("#event-search").fill("handoff");
    const event = page.locator("#event-list button").filter({ hasText: "handoff" }).first();
    await event.click();
    assert.equal(await page.evaluate(() => window.ACHInspector.state().tick), handoff.tick);
    await page.locator("#event-search").fill("");
    await page.locator("#event-tier").selectOption("all");
    check("filtered event timeline navigates to the recorded handoff tick");

    await page.locator("#view-mode").selectOption("side1");
    assert.match(await page.locator("#selection-detail").innerText(), /select/i);
    await page.locator("#view-mode").selectOption("referee");
    await seek(reinforcement.final_tick);
    assert.equal(await page.locator("#outcome-panel").isVisible(), true);
    await page.locator("#brain-side").selectOption("1");
    const sideOneReason = reinforcement.summary.outcomes.find(outcome => outcome.side === 1).actor_reason;
    if (sideOneReason) assert.ok((await page.locator("#mission-detail").innerText()).toLowerCase().includes(sideOneReason.replaceAll("_", " ")));
    const finalMission = reinforcement.decisions.find(d => d.side === 1 && d.mission)?.mission;
    if (finalMission?.success?.kind === "destroy") assert.ok((await page.locator("#mission-detail").innerText()).includes(`Destroy unit ${finalMission.success.target}`));
    await screenshot("referee-outcome-desktop");
    await seek(0);
    assert.equal(await page.locator("#outcome-panel").isVisible(), false);
    check("view changes clear selection; terminal referee outcome and actual actor failure reason");

    const radar = await load(options.radar);
    const unknown = radar.frames[0].actors[0].contacts.find(c => c.identity == null);
    assert.ok(unknown, "radar fixture contains an unknown contact");
    await page.evaluate(id => window.ACHInspector.select({ kind: "contact", id }), unknown.id);
    const contactText = await page.locator("#selection-detail").innerText();
    assert.match(contactText, /unknown/i);
    assert.doesNotMatch(contactText, /fixture-foe/i);
    const legal = await page.evaluate(() => window.ACHInspector.state());
    assert.equal(legal.referee, false);
    assert.equal(legal.contacts.find(c => c.id === unknown.id).health_fraction, null);
    assert.ok(!legal.frame.referee, "actor state does not retain referee frame");
    await screenshot("radar-unknown-desktop");
    await page.locator("#view-mode").selectOption("referee");
    assert.match(await page.locator("#selection-detail").innerText(), /select/i);
    check("unknown radar identity/health retained; perspective switch cannot retain hidden selection");

    const combat = await load(options.combat);
    const damaged = combat.frames.find(f => f.referee.units.some(u => u.health < u.max_health * 0.95));
    assert.ok(damaged, "combat fixture actually deals damage");
    await page.locator("#view-mode").selectOption("referee");
    await seek(damaged.tick);
    await screenshot("combat-desktop");
    await seek(combat.final_tick);
    assert.ok((await page.evaluate(() => window.ACHInspector.state().units.length)) < combat.frames[0].referee.units.length);
    check("native combat damage and casualties are represented in replay");

    await load(options.replay);
    await page.setViewportSize({ width: 390, height: 844 });
    assert.ok(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth + 1), "no narrow viewport overflow");
    assert.ok(await page.locator("#clock").evaluate(node => node.getBoundingClientRect().height < 24), "narrow playback clock remains on one readable line");
    await screenshot("mobile-map");
    await page.locator("#hierarchy-heading").scrollIntoViewIfNeeded();
    await screenshot("mobile-hierarchy");
    check("narrow viewport layout and readable hierarchy controls");
    assert.deepEqual(errors, [], "no browser errors or external network requests");
    const receipt = { browser: await browser.version(), checks, screenshots: fs.readdirSync(screenshotRoot).filter(n => n.endsWith(".png")), errors };
    fs.writeFileSync(path.join(screenshotRoot, "browser-checks.json"), JSON.stringify(receipt, null, 2) + "\n");
    console.log(`Browser receipt: ${screenshotRoot}`);
  } finally { await browser.close(); }
})().catch(error => { console.error(error.stack || error); process.exitCode = 1; });
