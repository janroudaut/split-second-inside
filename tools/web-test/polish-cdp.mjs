// Drives lap.html?menu=1 in a Chrome with --remote-debugging-port (docs/45 section 10): canvas size against the window and
// devicePixelRatio, the size= override, the menu (levels offered, walk to a race), the settings screen (localStorage text) and the touch options.
// Usage: node polish-cdp.mjs --base http://127.0.0.1:8777/lap.html --game 'C:\...\Split Second' --out DIR [--tsv file] [--port 9333]
import { writeFileSync, appendFileSync, existsSync, mkdirSync } from "node:fs";

const a = Object.fromEntries(process.argv.slice(2).reduce((r, v, i, all) => (v.startsWith("--") ? [...r, [v.slice(2), all[i + 1]]] : r), []));
const port = a.port || 9333, out = a.out || ".";
mkdirSync(out, { recursive: true });
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const g = a.game.replace(/[\\/]+$/, "");
const lv = (l) => [`${g}\\data\\environments\\levels\\${l}.ark`, `${g}\\data\\environments\\levels\\${l}\\sectors\\${l}.static.ark`, `${g}\\data\\environments\\levels\\${l}\\sectors\\${l}.stream.ark`];
const FILES = [`${g}\\data\\resident.ark`, ...lv("docks"), ...lv("downtown")];

async function open(url) {
  const tab = await (await fetch(`http://127.0.0.1:${port}/json/new?${encodeURIComponent(url)}`, { method: "PUT" })).json();
  const ws = new WebSocket(tab.webSocketDebuggerUrl);
  await new Promise((r) => (ws.onopen = r));
  let id = 0; const pending = new Map(); const errors = [];
  ws.onmessage = ({ data }) => {
    const m = JSON.parse(data);
    if (m.id && pending.has(m.id)) { const [ok, bad] = pending.get(m.id); pending.delete(m.id); m.error ? bad(new Error(JSON.stringify(m.error))) : ok(m.result); return; }
    const who = m.sessionId ? "worker" : "page";
    if (m.method === "Runtime.consoleAPICalled" && ["error", "assert"].includes(m.params.type)) errors.push(`${who} ${m.params.type}: ${m.params.args.map((x) => x.value ?? x.description ?? "").join(" ").slice(0, 300)}`);
    if (m.method === "Runtime.exceptionThrown") errors.push(`${who} exception: ${(m.params.exceptionDetails.exception?.description || m.params.exceptionDetails.text).slice(0, 300)}`);
    if (m.method === "Log.entryAdded" && m.params.entry.level === "error") errors.push(`${who} log: ${m.params.entry.text.slice(0, 300)}`);
    if (m.method === "Target.attachedToTarget") { const s = m.params.sessionId; for (const d of ["Runtime.enable", "Log.enable"]) send(d, {}, s).catch(() => {}); send("Runtime.runIfWaitingForDebugger", {}, s).catch(() => {}); }
  };
  const send = (method, params = {}, sessionId) => new Promise((ok, bad) => { const i = ++id; pending.set(i, [ok, bad]); ws.send(JSON.stringify({ id: i, method, params, ...(sessionId ? { sessionId } : {}) })); });
  const ev = async (expr) => (await send("Runtime.evaluate", { expression: expr, returnByValue: true, awaitPromise: true })).result.value;
  for (const d of ["Page.enable", "Runtime.enable", "Log.enable", "DOM.enable"]) await send(d);
  await send("Target.setAutoAttach", { autoAttach: true, waitForDebuggerOnStart: true, flatten: true });
  await send("Page.bringToFront");
  await sleep(1200);
  const key = async (code, k = code, vk = 0) => { await send("Input.dispatchKeyEvent", { type: "rawKeyDown", key: k, code, windowsVirtualKeyCode: vk }); await sleep(60); await send("Input.dispatchKeyEvent", { type: "keyUp", key: k, code, windowsVirtualKeyCode: vk }); await sleep(250); };
  const shot = async (name) => { const f = `${out}/${name}.png`; writeFileSync(f, Buffer.from((await send("Page.captureScreenshot", { format: "png" })).data, "base64")); return f; };
  const pick = async (files) => { const root = (await send("DOM.getDocument")).root.nodeId; const node = (await send("DOM.querySelector", { nodeId: root, selector: "#files" })).nodeId; await send("DOM.setFileInputFiles", { nodeId: node, files }); };
  const until = async (expr, ms = 600000) => { const t = Date.now(); while (Date.now() - t < ms) { const v = await ev(expr); if (v) return v; await sleep(300); } return null; };
  return { send, ev, key, shot, pick, until, errors, tab };
}

// What the canvas should be: the CSS box of the canvas times devicePixelRatio, capped at 4096.
const expectJs = `(() => { const r = document.getElementById("c").getBoundingClientRect(), d = devicePixelRatio; return [Math.min(4096, Math.round(r.width * d)), Math.min(4096, Math.round(r.height * d))]; })()`;
const rows = [];
async function row(p, label, expect) {
  const e = expect || (await p.ev(expectJs));
  // The worker reports the size it applied once a second.
  const ok = await p.until(`(window.lap.live && window.lap.live.canvas && Math.abs(window.lap.live.canvas[0] - ${e[0]}) <= 1 && Math.abs(window.lap.live.canvas[1] - ${e[1]}) <= 1)`, 8000);
  const live = await p.ev("window.lap.live");
  const m = await p.ev("[innerWidth, innerHeight, devicePixelRatio]");
  const r = { label, canvas_w: live?.canvas?.[0], canvas_h: live?.canvas?.[1], expect_w: e[0], expect_h: e[1], inner_w: m[0], inner_h: m[1], dpr: m[2], phase: live?.phase, settled: !!ok };
  rows.push(r); console.log(JSON.stringify(r));
  return r;
}

const base = a.base;
const result = { errors: [] };
// size= override first, alone: a second tab cannot get a WebGPU adapter while the first one is rendering
let q = await open(`${base}?menu=1&rate=match&size=640x360`);
await q.pick(FILES);
await q.until(`window.lap.state === "menu" || window.lap.state === "failed"`);
await sleep(2500);
await row(q, "override", [640, 360]);
result.errors.push(...q.errors);
await fetch(`http://127.0.0.1:${port}/json/close/${q.tab.id}`);
await sleep(1500);

const p = await open(`${base}?menu=1&rate=match&touch=1`);
await p.pick(FILES);
if (!(await p.until(`window.lap.state === "menu" || window.lap.state === "failed"`))) throw new Error("menu never came up");
console.log("state", await p.ev("window.lap.state"), "menu", JSON.stringify(await p.ev("window.lap.menu")), "logs", JSON.stringify((await p.ev("window.lap.logs")).slice(-4)));
await sleep(2500);
await row(p, "fit");
await p.shot("menu_title");

// window resize through the browser's own window bounds
const win = await p.send("Browser.getWindowForTarget", { targetId: p.tab.id });
await p.send("Browser.setWindowBounds", { windowId: win.windowId, bounds: { windowState: "normal", width: 820, height: 560 } });
await sleep(1500);
await row(p, "resize");
await p.shot("menu_resized");

// devicePixelRatio 2 (and a different viewport) through device metrics emulation
await p.send("Emulation.setDeviceMetricsOverride", { width: 900, height: 600, deviceScaleFactor: 2, mobile: false });
await sleep(1500);
await row(p, "dpr2");
await p.shot("menu_dpr2");
await p.send("Emulation.clearDeviceMetricsOverride");
await sleep(1000);

// walk: title -> main menu -> options (settings screen) -> change a row -> back; the stored text lives in localStorage
await p.key("Enter", "Enter", 13);
await sleep(1500);
await p.shot("menu_main");
await p.key("ArrowDown", "ArrowDown", 40);
await p.key("Enter", "Enter", 13);
await sleep(800);
await p.shot("menu_settings");
for (let i = 0; i < 7; i++) await p.key("ArrowDown", "ArrowDown", 40); // down to "Touch left-handed"
await p.key("ArrowRight", "ArrowRight", 39);
await sleep(500);
await p.shot("menu_settings_changed");
await p.key("Escape", "Escape", 27);
await sleep(800);
const stored = await p.ev(`localStorage.getItem("split-second-port.ini")`);
console.log("localStorage:", JSON.stringify(stored));
console.log("profile (docs/49):", JSON.stringify(await p.ev(`localStorage.getItem("split-second-port-profile.ini")`)));
await p.key("ArrowUp", "ArrowUp", 38);
await p.key("Enter", "Enter", 13); // quick play
await sleep(800);
await p.shot("menu_mode");
await p.key("Enter", "Enter", 13); // mode
await sleep(800);
await p.shot("menu_tracks");
// touch options: left-handed was saved, so the overlay is mirrored: the right-hand face-button spot is empty, the left-hand one is button A
const [vw, vh] = await p.ev("[innerWidth, innerHeight]"), u = Math.min(vh, vw / (16 / 9));
const touchAt = async (x, y) => { await p.send("Input.dispatchTouchEvent", { type: "touchStart", touchPoints: [{ x, y, id: 1 }] }); await sleep(300); const st = await p.ev(`import("./pkg/ss_web.js").then((m) => m.touch_state())`); await p.send("Input.dispatchTouchEvent", { type: "touchEnd", touchPoints: [] }); await sleep(300); return st; };
result.touch_right = await touchAt(vw - 0.71 * u, vh - 0.18 * u);
result.touch_left = await touchAt(0.71 * u, vh - 0.18 * u);
result.vibrate = await p.ev(`"vibrate" in navigator`);
console.log("touch right spot:", result.touch_right, "| left spot:", result.touch_left, "| navigator.vibrate:", result.vibrate);
await sleep(800);
await p.shot("menu_after_touch");
await p.key("ArrowDown", "ArrowDown", 40);
await p.key("Enter", "Enter", 13); // second level offered
await sleep(800);
await p.shot("menu_cars");
await p.key("Enter", "Enter", 13); // first car
const started = await p.until(`window.lap.state === "running" || window.lap.state === "failed"`);
console.log("race:", await p.ev("window.lap.state"), JSON.stringify((await p.ev("window.lap.logs")).slice(-6)));
await sleep(3000);
await row(p, "race");
await p.shot("race");
result.stored = stored; result.errors.push(...p.errors); result.started = started;

console.log(JSON.stringify(result, null, 1).slice(0, 3000));
if (a.tsv) {
  const head = "label\tcanvas_w\tcanvas_h\texpect_w\texpect_h\tinner_w\tinner_h\tdpr\tphase\tconsole_errors\n";
  if (!existsSync(a.tsv)) appendFileSync(a.tsv, head);
  for (const r of rows) appendFileSync(a.tsv, [r.label, r.canvas_w, r.canvas_h, r.expect_w, r.expect_h, r.inner_w, r.inner_h, r.dpr, r.phase, result.errors.length].join("\t") + "\n");
}
process.exit(0);
