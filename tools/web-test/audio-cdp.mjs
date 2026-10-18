// Drives audio.html (or lap.html) in a Chrome started with --remote-debugging-port and reports the WebAudio facts (docs/42 section 5.5):
// the context state without a gesture, after a real mouse click, the callback counters during a scripted feed.
// Usage: node audio-cdp.mjs --page 'http://127.0.0.1:8771/audio.html' [--port 9344] [--seconds 10] [--out file.json]
import { writeFileSync } from "node:fs";
const a = Object.fromEntries(process.argv.slice(2).reduce((r, v, i, all) => (v.startsWith("--") ? [...r, [v.slice(2), all[i + 1]]] : r), []));
const port = a.port || 9344, seconds = +(a.seconds || 10);
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const tab = await (await fetch(`http://127.0.0.1:${port}/json/new?${encodeURIComponent(a.page)}`, { method: "PUT" })).json();
const ws = new WebSocket(tab.webSocketDebuggerUrl);
await new Promise((r) => (ws.onopen = r));
let id = 0; const pending = new Map(); const logs = [];
ws.onmessage = ({ data }) => {
  const m = JSON.parse(data);
  if (m.id && pending.has(m.id)) { const [ok, bad] = pending.get(m.id); pending.delete(m.id); m.error ? bad(new Error(JSON.stringify(m.error))) : ok(m.result); return; }
  if (m.method === "Runtime.consoleAPICalled" && ["error", "warning"].includes(m.params.type)) logs.push(`${m.params.type}: ${m.params.args.map((x) => x.value ?? x.description ?? "").join(" ").slice(0, 300)}`);
  if (m.method === "Runtime.exceptionThrown") logs.push(`exception: ${(m.params.exceptionDetails.exception?.description || m.params.exceptionDetails.text).slice(0, 300)}`);
};
const send = (method, params = {}) => new Promise((ok, bad) => { const i = ++id; pending.set(i, [ok, bad]); ws.send(JSON.stringify({ id: i, method, params })); });
const ev = async (expr, userGesture = false) => (await send("Runtime.evaluate", { expression: expr, returnByValue: true, awaitPromise: true, userGesture })).result.value;
for (const d of ["Page.enable", "Runtime.enable"]) await send(d);
await send("Page.bringToFront");
for (let i = 0; i < 100 && !(await ev("window.ssAudio?.ready")); i++) await sleep(200);
const r = { page: a.page };
r.chrome = await ev("navigator.userAgent");
r.state_without_gesture = await ev("window.ssAudio.probe()");
r.stats_before = await ev("window.ssAudio.stats()");
r.start_without_gesture = await ev("window.ssAudio.start()");
await sleep(500);
r.stats_after_script_start = await ev("window.ssAudio.stats()");
const box = await ev("(() => { const b = document.getElementById('audio').getBoundingClientRect(); return [b.x + b.width / 2, b.y + b.height / 2]; })()");
for (const type of ["mousePressed", "mouseReleased"]) await send("Input.dispatchMouseEvent", { type, x: box[0], y: box[1], button: "left", clickCount: 1 });
await sleep(500);
r.stats_after_click = await ev("window.ssAudio.stats()");
if (a.page.includes("audio.html")) await ev(`window.ssAudio.demo(${seconds})`);
const t0 = Date.now();
r.samples = [];
for (let s = 0; s < seconds; s++) { await sleep(1000); const st = await ev("window.ssAudio.stats()"); r.samples.push({ t: (Date.now() - t0) / 1000, ...st }); }
const first = r.samples[0], last = r.samples.at(-1), dt = last.t - first.t;
r.callbacks_per_s = (last.callbacks - first.callbacks) / dt;
r.frames_ratio = (last.frames - first.frames) / dt / last.sample_rate;
r.expected_callbacks_per_s = last.sample_rate / last.block;
r.logs = logs;
if (a.out) writeFileSync(a.out, JSON.stringify(r, null, 1));
console.log(JSON.stringify({ ...r, samples: undefined }, null, 1));
await fetch(`http://127.0.0.1:${port}/json/close/${tab.id}`);
ws.close();
