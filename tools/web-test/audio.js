// Page side of the sound (docs/42 section 5.5): owns the AudioContext, receives the feeds the worker broadcasts, starts on a user gesture.
import init, { audio_pause, audio_limiter, audio_start, audio_feed, audio_msg, audio_stats, audio_demo_feed, audio_capture, audio_capture_take, audio_probe } from "./pkg/ss_web.js";

await init();
if (new URLSearchParams(location.search).get("audio-limiter") === "1") audio_limiter(true);
const ch = new BroadcastChannel("ss-audio");
ch.onmessage = (e) => (e.data instanceof Float32Array ? audio_feed(e.data) : audio_msg(e.data));
const start = () => { try { const r = audio_start(); ch.postMessage({ hello: 1 }); return r; } catch (e) { return String(e); } };
for (const ev of ["pointerdown", "keydown"]) addEventListener(ev, start, { once: true, capture: true });
let timer = 0;
window.ssAudio = {
  start,
  pause: (on) => audio_pause(on),
  probe: (rpm, load, seconds) => audio_probe(rpm, load, seconds),
  upload_probe: async (name, rpms) => { for (const r of rpms) await fetch(`/dump?name=${name}_${r}.f32`, { method: "POST", body: audio_probe(r, 1, 4) }); },
  capture: (on) => audio_capture(on),
  /** POSTs the captured samples and marks (raw little-endian f32) to the local server's dump folder. */
  upload: async (name) => { const [s, m] = audio_capture_take(); for (const [n, a] of [["samples", s], ["marks", m]]) await fetch(`/dump?name=${name}.${n}.f32`, { method: "POST", body: a }); return [s.length, m.length]; },
  stats: () => JSON.parse(audio_stats()),
  /** Autoplay policy: the state a context gets without a gesture. */
  probe: () => { const c = new AudioContext(); const s = c.state; c.close(); return s; },
  /** Feeds a scripted drive (no level) at 60 Hz for `seconds`. */
  demo: (seconds = 10) => { clearInterval(timer); const t0 = performance.now(); let k = 0; timer = setInterval(() => { const t = (performance.now() - t0) / 1e3; while (k / 60 < t) audio_feed(audio_demo_feed(k++ / 60)); if (t > seconds) clearInterval(timer); }, 16); },
};
const b = document.getElementById("audio") ?? Object.assign(document.createElement("button"), { id: "audio", textContent: "Start sound" });
b.onclick = () => { b.textContent = start(); };
if (!b.isConnected) document.body.prepend(b);
window.ssAudio.ready = true;
