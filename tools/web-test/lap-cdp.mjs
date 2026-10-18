// Drives lap.html in a Chrome started with --remote-debugging-port (docs/45): fills the file input with the four archives,
// waits for the level, holds the throttle, samples the stats, screenshots the canvas and prints one TSV row.
// Usage: node lap-cdp.mjs --page 'http://127.0.0.1:8765/lap.html?bc=1&rate=match' --game 'C:\...\Split Second' --out DIR [--level downtown]
//        [--seconds 20] [--shots 3] [--port 9333] [--label text] [--tsv file] [--fakepad 1] [--touch 1]
import { writeFileSync, appendFileSync, existsSync, mkdirSync, readFileSync } from "node:fs";
import { execSync } from "node:child_process";

const a = Object.fromEntries(process.argv.slice(2).reduce((r, v, i, all) => (v.startsWith("--") ? [...r, [v.slice(2), all[i + 1]]] : r), []));
const port = a.port || 9333, level = a.level || "downtown", seconds = +(a.seconds || 20), shots = +(a.shots || 3), out = a.out || ".";
mkdirSync(out, { recursive: true });
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

const gpuInfo = await (async () => {
  const b = new WebSocket((await (await fetch(`http://127.0.0.1:${port}/json/version`)).json()).webSocketDebuggerUrl);
  await new Promise((r) => (b.onopen = r));
  return new Promise((r) => { b.onmessage = ({ data }) => { const d = JSON.parse(data).result?.gpu?.devices?.[0]; b.close(); r(d ? `${d.deviceString}` : ""); }; b.send(JSON.stringify({ id: 1, method: "SystemInfo.getInfo" })); });
})();
const tab = await (await fetch(`http://127.0.0.1:${port}/json/new?${encodeURIComponent(a.page)}`, { method: "PUT" })).json();
const ws = new WebSocket(tab.webSocketDebuggerUrl);
await new Promise((r) => (ws.onopen = r));
let id = 0; const pending = new Map(); const console_ = [];
ws.onmessage = ({ data }) => {
  const m = JSON.parse(data);
  if (m.id && pending.has(m.id)) { const [ok, bad] = pending.get(m.id); pending.delete(m.id); m.error ? bad(new Error(JSON.stringify(m.error))) : ok(m.result); return; }
  const who = m.sessionId ? "worker" : "page";
  if (m.method === "Runtime.consoleAPICalled" && ["error", "warning", "assert"].includes(m.params.type))
    console_.push(`${who} ${m.params.type}: ${m.params.args.map((x) => x.value ?? x.description ?? "").join(" ").slice(0, 400)}`);
  if (m.method === "Runtime.exceptionThrown") console_.push(`${who} exception: ${(m.params.exceptionDetails.exception?.description || m.params.exceptionDetails.text).slice(0, 400)}`);
  if (m.method === "Log.entryAdded" && ["error", "warning"].includes(m.params.entry.level)) console_.push(`${who} log ${m.params.entry.level}: ${m.params.entry.text.slice(0, 400)}`);
  if (m.method === "Target.attachedToTarget") { const s = m.params.sessionId; for (const d of ["Runtime.enable", "Log.enable"]) send(d, {}, s).catch(() => {}); send("Runtime.runIfWaitingForDebugger", {}, s).catch(() => {}); }
};
const send = (method, params = {}, sessionId) => new Promise((ok, bad) => { const i = ++id; pending.set(i, [ok, bad]); ws.send(JSON.stringify({ id: i, method, params, ...(sessionId ? { sessionId } : {}) })); });
const evalJs = async (expr) => (await send("Runtime.evaluate", { expression: expr, returnByValue: true, awaitPromise: true })).result.value;

for (const d of ["Page.enable", "Runtime.enable", "Log.enable", "DOM.enable"]) await send(d);
if (a.fakepad) await send("Page.addScriptToEvaluateOnNewDocument", { source: readFileSync(new URL("./fakepad.js", import.meta.url), "utf8") }), await send("Page.reload");
await send("Target.setAutoAttach", { autoAttach: true, waitForDebuggerOnStart: true, flatten: true });
await send("Page.bringToFront");
await sleep(1500);

const root = (await send("DOM.getDocument")).root.nodeId;
const node = (await send("DOM.querySelector", { nodeId: root, selector: "#files" })).nodeId;
const g = a.game.replace(/[\\/]+$/, "");
const files = [`${g}\\data\\resident.ark`, `${g}\\data\\environments\\levels\\${level}.ark`, `${g}\\data\\environments\\levels\\${level}\\sectors\\${level}.static.ark`, `${g}\\data\\environments\\levels\\${level}\\sectors\\${level}.stream.ark`];
await evalJs(`document.getElementById("level").value = ${JSON.stringify(level)}`);
const t0 = Date.now();
await send("DOM.setFileInputFiles", { nodeId: node, files });

let state = "";
while (Date.now() - t0 < 600000) { state = await evalJs("window.lap.state"); if (state === "running" || state === "failed") break; await sleep(500); }
const loadWall = (Date.now() - t0) / 1000;
const result = { state, loadWall, stats: await evalJs("window.lap.stats"), logs: await evalJs("window.lap.logs") };
if (state === "running") {
  const keys = !a.fakepad && !a.touch;
  if (a.touch || a.fakepad) await sleep(5000); // past the 3 s countdown
  if (a.fakepad) await evalJs("window.__rt = 1");
  if (a.touch) {
    const [vw, vh] = await evalJs("[innerWidth, innerHeight]"), u = Math.min(vh, vw / (16 / 9));
    await send("Input.dispatchTouchEvent", { type: "touchStart", touchPoints: [{ x: vw - 0.1 * u, y: vh - 0.2 * u, id: 1 }] });
  }
  if (a.audio) { // docs/42 section 5.5: a real click starts the sound; the stats are read at the end
    const box = await evalJs("(() => { const b = document.getElementById('audio').getBoundingClientRect(); return [b.x + b.width / 2, b.y + b.height / 2]; })()");
    for (const type of ["mousePressed", "mouseReleased"]) await send("Input.dispatchMouseEvent", { type, x: box[0], y: box[1], button: "left", clickCount: 1 });
  }
  const key = (type, key, code) => send("Input.dispatchKeyEvent", { type, key, code, windowsVirtualKeyCode: 38 });
  if (keys) await key("rawKeyDown", "ArrowUp", "ArrowUp");
  const samples = [];
  for (let s = 0; s < seconds; s++) {
    await sleep(1000);
    if (keys && s === 4) await key("keyUp", "ArrowUp", "ArrowUp");
    if (keys && s === 6) await key("rawKeyDown", "ArrowUp", "ArrowUp");
    await send("Page.bringToFront");
    if (shots > 0 && s % Math.max(1, Math.floor(seconds / shots)) === Math.max(1, Math.floor(seconds / shots)) - 1) {
      const png = (await send("Page.captureScreenshot", { format: "png" })).data;
      const f = `${out}/${a.label || "shot"}_${String(s + 1).padStart(2, "0")}s.png`; writeFileSync(f, Buffer.from(png, "base64")); samples.push(f);
    }
  }
  result.chromeWsMb = +execSync(`powershell.exe -NoProfile -Command "(Get-Process chrome | Measure-Object WorkingSet64 -Sum).Sum / 1MB"`).toString().replace(",", ".");
  if (a.audio) result.audio = await evalJs("window.ssAudio.stats()");
  result.live = await evalJs("window.lap.live"); result.heap = await evalJs("window.lap.heap"); result.shots = samples;
}
result.console = console_;
writeFileSync(`${out}/${a.label || "run"}.json`, JSON.stringify(result, null, 1));
const s = result.stats || {}, l = result.live || {};
const row = [a.label || "", gpuInfo.replace(/\s+/g, " "), s.bc, s.plan, s.refresh_mhz, (result.loadWall).toFixed(1), s.tables_ms, s.gpu_ms, s.sim_ms, s.visual_ms, s.models, s.draws, s.pipelines, s.build_errors, s.textures_requested, s.textures_uploaded, s.read_mb, s.reads, s.read_ms, l.fps, l.gap_p95_ms, l.gap_max_ms, l.cpu_mean_ms, l.cpu_max_ms, l.wasm_mb, Math.round(result.chromeWsMb || 0), l.peak_mph, console_.filter((c) => !/ warning/.test(c)).length].join("\t");
if (a.tsv) { if (!existsSync(a.tsv)) appendFileSync(a.tsv, "label\tadapter\tbc\tplan\trefresh_mhz\tload_wall_s\ttables_ms\tgpu_ms\tsim_ms\tvisual_ms\tmodels\tdraws\tpipelines\tbuild_errors\ttextures_requested\ttextures_uploaded\tread_mb\treads\tread_ms\tfps\tgap_p95_ms\tgap_max_ms\tcpu_mean_ms\tcpu_max_ms\twasm_mb\tchrome_ws_mb\tpeak_mph\tconsole_errors\n"); appendFileSync(a.tsv, row + "\n"); }
console.log(JSON.stringify(result, null, 1).slice(0, 6000));
if (!a.keep) await fetch(`http://127.0.0.1:${port}/json/close/${tab.id}`);
ws.close();
