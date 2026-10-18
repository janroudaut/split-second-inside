// Page side of the sound (docs/42 section 5.5): owns the AudioContext, receives the feeds the worker broadcasts, starts on a user gesture.
import init, { audio_start, audio_feed, audio_bank, audio_stats, audio_demo_feed } from "./pkg/ss_web.js";

await init();
const ch = new BroadcastChannel("ss-audio");
ch.onmessage = (e) => (e.data instanceof Uint8Array ? audio_bank(e.data) : audio_feed(e.data));
const start = () => { try { return audio_start(); } catch (e) { return String(e); } };
for (const ev of ["pointerdown", "keydown"]) addEventListener(ev, start, { once: true, capture: true });
let timer = 0;
window.ssAudio = {
  start,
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
