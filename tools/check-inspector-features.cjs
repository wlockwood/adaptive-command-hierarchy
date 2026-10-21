// Development-only browser qualification for referee-only neutral features.
// Needs only Node 22 and an installed Chrome/Chromium: it speaks the DevTools
// protocol directly, so no packages are installed. The exported viewer needs no Node.
"use strict";
const assert = require("node:assert/strict");
const { spawn } = require("node:child_process");
const fs = require("node:fs");
const os = require("node:os");
const path = require("node:path");
const { pathToFileURL } = require("node:url");

const options = {};
for (let i = 2; i < process.argv.length; i += 2) {
  const key = process.argv[i];
  if (!key.startsWith("--") || !process.argv[i + 1]) throw new Error(`Expected --option VALUE: ${key}`);
  options[key.slice(2)] = process.argv[i + 1];
}
for (const key of ["replay", "old-replay", "screenshots", "browser"]) {
  if (!options[key]) throw new Error(`Required --${key} PATH`);
}
const screenshotRoot = path.resolve(options.screenshots);
fs.mkdirSync(screenshotRoot, { recursive: true });
const checks = [];
const check = message => { checks.push(message); console.log(`PASS ${message}`); };
const sleep = ms => new Promise(resolve => setTimeout(resolve, ms));

async function main() {
  const profile = fs.mkdtempSync(path.join(os.tmpdir(), "ach-925-chrome-"));
  let port;
  const chrome = spawn(options.browser, [
    "--headless=new", "--no-sandbox", "--remote-debugging-port=0", `--user-data-dir=${profile}`, "--window-size=1440,1000",
    "--hide-scrollbars", "--force-device-scale-factor=1", "--no-first-run", "--disable-gpu", "about:blank"
  ], { stdio: "ignore", windowsHide: true });
  try {
    let target;
    for (let attempt = 0; attempt < 100 && !target; attempt++) {
      try {
        port = Number(fs.readFileSync(path.join(profile, "DevToolsActivePort"), "utf8").split(/\r?\n/)[0]);
        const list = await (await fetch(`http://127.0.0.1:${port}/json/list`)).json();
        target = list.find(item => item.type === "page");
      } catch { await sleep(100); }
    }
    assert.ok(target, "Chrome DevTools endpoint");
    const socket = new WebSocket(target.webSocketDebuggerUrl);
    await new Promise((resolve, reject) => { socket.onopen = resolve; socket.onerror = reject; });
    let nextId = 0;
    const pending = new Map();
    const errors = [];
    socket.onmessage = event => {
      const message = JSON.parse(event.data);
      if (message.id && pending.has(message.id)) { pending.get(message.id)(message); pending.delete(message.id); }
      else if (message.method === "Runtime.exceptionThrown") errors.push(message.params.exceptionDetails.text);
      else if (message.method === "Network.requestWillBeSent" && /^https?:/.test(message.params.request.url)) errors.push(`network request ${message.params.request.url}`);
    };
    const send = (method, params = {}) => new Promise((resolve, reject) => {
      const id = ++nextId;
      pending.set(id, message => message.error ? reject(new Error(`${method}: ${message.error.message}`)) : resolve(message.result));
      socket.send(JSON.stringify({ id, method, params }));
    });
    await send("Runtime.enable"); await send("Page.enable"); await send("Network.enable");
    await send("Emulation.setDeviceMetricsOverride", { width: 1440, height: 1000, deviceScaleFactor: 1, mobile: false });
    const run = async expression => {
      const result = await send("Runtime.evaluate", { expression, awaitPromise: true, returnByValue: true });
      if (result.exceptionDetails) throw new Error(result.exceptionDetails.exception?.description || result.exceptionDetails.text);
      return result.result.value;
    };
    const load = async file => {
      await send("Page.navigate", { url: pathToFileURL(path.resolve(file)).href });
      for (let attempt = 0; attempt < 100; attempt++) {
        if (await run("!!window.ACHInspector")) return run("JSON.parse(document.getElementById('ach-data').textContent)");
        await sleep(100);
      }
      throw new Error("viewer did not initialize");
    };
    const shot = async name => {
      const { data } = await send("Page.captureScreenshot", { format: "png" });
      fs.writeFileSync(path.join(screenshotRoot, `${name}.png`), Buffer.from(data, "base64"));
    };
    const seek = async tick => { await run(`ACHInspector.seek(${tick}); ACHInspector.state().tick`); };
    // Color at a world position, read back from the real canvas pixels.
    const pixel = (x, z) => run(`(() => {
      const canvas = document.getElementById("map"), rect = canvas.getBoundingClientRect(), data = ACHInspector.state();
      const map = JSON.parse(document.getElementById("ach-data").textContent).map_size, pad = 43;
      const scale = Math.min((rect.width - pad * 2) / map.x, (rect.height - pad * 2) / map.z);
      const px = (rect.width - map.x * scale) / 2 + ${x} * scale, pz = (rect.height - map.z * scale) / 2 + ${z} * scale;
      const ratio = canvas.width / rect.width;
      return Array.from(canvas.getContext("2d").getImageData(Math.round(px * ratio), Math.round(pz * ratio), 1, 1).data).join(",");
    })()`);
    const worldToClient = (x, z) => run(`(() => {
      const canvas = document.getElementById("map"), rect = canvas.getBoundingClientRect();
      const map = JSON.parse(document.getElementById("ach-data").textContent).map_size, pad = 43;
      const scale = Math.min((rect.width - pad * 2) / map.x, (rect.height - pad * 2) / map.z);
      return { x: rect.left + (rect.width - map.x * scale) / 2 + ${x} * scale, y: rect.top + (rect.height - map.z * scale) / 2 + ${z} * scale };
    })()`);
    const click = async (x, y) => {
      for (const type of ["mousePressed", "mouseReleased"]) await send("Input.dispatchMouseEvent", { type, x, y, button: "left", clickCount: 1 });
    };
    const text = selector => run(`document.querySelector(${JSON.stringify(selector)}).innerText`);
    const setFeatures = checked => run(`(() => { const box = document.getElementById("show-features"); if (box.checked !== ${checked}) box.click(); return box.checked; })()`);

    const data = await load(options.replay);
    assert.ok(Array.isArray(data.neutral_features) && data.neutral_features.length >= 1, "replay records neutral features");
    const cover = data.neutral_features.find(feature => feature.removal);
    assert.ok(cover, "replay contains a destroyed feature");
    const removal = cover.removal.tick;
    assert.equal(data.sample_stride, 1, "exact destruction tick requires an unsampled replay");
    const box = cover.footprint;
    const probe = [box.min_x + 6, box.min_z + 6];

    await run("ACHInspector.setView('referee')");
    await seek(removal - 1);
    assert.equal(await run("ACHInspector.state().referee"), true);
    await shot("referee-before-destruction");
    const featuresOn = await pixel(...probe);
    await setFeatures(false);
    const featuresOff = await pixel(...probe);
    assert.notEqual(featuresOn, featuresOff, "the cover footprint is drawn before destruction");
    await setFeatures(true);
    assert.equal(await pixel(...probe), featuresOn, "the Features toggle restores the cover");
    assert.match(await text("#feature-status"), /1 neutral feature present/);
    assert.match(await text(".map-legend"), /Neutral native feature/);
    check("referee view draws the native cover footprint and the Features toggle hides/restores it");

    const center = await worldToClient(cover.position.x, cover.position.z - 12);
    await click(center.x, center.y);
    const detail = await text("#selection-detail");
    assert.match(detail, /synthetic-cover/i);
    assert.match(detail, new RegExp(`Neutral feature ${cover.id}`));
    assert.match(detail, /MiniBAR proxy hit point, not native BAR feature health/);
    assert.match(detail, /not the BAR model/);
    assert.ok((await text("#selection-detail .detail-subtitle")).startsWith("Neutral feature"));
    await shot("referee-feature-selected");
    await run("document.getElementById('selection-detail').scrollIntoView({ block: 'center' })");
    await shot("referee-feature-detail");
    const unit = data.frames[0].referee.units[0];
    await run(`ACHInspector.select({kind:"unit", id:${JSON.stringify(unit.id)}})`);
    assert.match(await text("#selection-detail"), new RegExp(`Unit ${unit.id}`));
    assert.doesNotMatch(await text("#selection-detail"), /Neutral feature/);
    check("feature selection is distinct from player-unit selection and shows exact ids and proxy-health disclosure");

    await run("ACHInspector.select({kind:\"feature\", id:\"" + cover.id + "\"})");
    await seek(removal);
    assert.equal(await run("ACHInspector.state().features.present.length"), 0);
    assert.match(await text("#selection-detail"), /Select a map marker/, "a destroyed feature cannot stay selected");
    await shot("referee-after-destruction");
    const after = await pixel(...probe);
    await setFeatures(false);
    assert.equal(after, await pixel(...probe), "nothing is drawn at the cover footprint after destruction");
    await setFeatures(true);
    const status = await text("#feature-status");
    assert.match(status, /synthetic-cover/i);
    assert.match(status, new RegExp(`destroyed \\(native event\\) at tick ${removal}`));
    await seek(removal - 1);
    assert.equal(await pixel(...probe), featuresOn, "scrubbing backward restores the cover");
    check(`cover disappears exactly at native tick ${removal} and returns when scrubbing back`);

    for (const view of ["side0", "side1"]) {
      await run(`ACHInspector.setView("${view}")`);
      await seek(removal - 1);
      assert.equal(await run("ACHInspector.state().features"), null);
      assert.equal(await run("document.getElementById('show-features').disabled"), true);
      assert.match(await text("#feature-status"), /referee-only/);
      const actorPixel = await pixel(...probe);
      assert.notEqual(actorPixel, featuresOn, "no cover is drawn in an actor view");
      const html = await run("document.body.innerText");
      assert.ok(!html.includes("synthetic-cover"), "actor page text names no native feature");
      assert.equal(await run(`JSON.stringify(ACHInspector.state()).includes("synthetic-cover")`), false);
      if (view === "side0") await shot("actor-side0-no-features");
    }
    check("actor views receive no feature state, draw nothing, disable the toggle and disclose the referee-only boundary");

    const old = await load(options["old-replay"]);
    assert.equal(old.neutral_features, undefined);
    await run("ACHInspector.setView('referee')");
    await seek(removal - 1);
    assert.equal(await run("ACHInspector.state().features.recorded"), false);
    assert.match(await text("#feature-status"), /not recorded in this replay/);
    assert.equal(await run("document.getElementById('show-features').disabled"), true);
    await shot("old-payload-not-recorded");
    check("an older recording discloses 'not recorded' instead of an empty map");

    assert.deepEqual(errors, [], errors.join("; "));
    check("no page errors or network requests");
    socket.close();
  } finally {
    chrome.kill();
    await sleep(300);
    const relativeProfile = path.relative(fs.realpathSync(os.tmpdir()), fs.realpathSync(profile));
    assert.ok(relativeProfile && !path.isAbsolute(relativeProfile) && !relativeProfile.startsWith(`..${path.sep}`) &&
      relativeProfile !== ".." && path.basename(relativeProfile).startsWith("ach-925-chrome-") && !fs.lstatSync(profile).isSymbolicLink(),
    "cleanup stays inside the generated temporary browser directory");
    fs.rmSync(profile, { recursive: true, force: true });
  }
  console.log(`${checks.length} browser checks passed`);
}
main().catch(error => { console.error(error.error || error); process.exit(1); });
