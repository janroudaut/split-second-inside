// E3 audio run (docs/42 section 5.5b): race in the headless Chrome, sound started by a click, the mixed output captured in the page
// and posted to the local server's dump folder, held throttle with a lift-off in the middle; prints the audio stats as JSON.
// Usage: node e3-audio.mjs --base http://127.0.0.1:8765/lap.html --out DIR --label name [--q "&flying=1"] [--seconds 25]
import { writeFileSync } from "node:fs";
import { open, sleep, resident, level, args } from "./cdp.mjs";
const a = args(); const out = a.out, secs = +(a.seconds || 25), lv = a.level || "downtown";
const p = await open(`${a.base}?level=${lv}&rate=match${a.q || ""}`, { out });
await p.pick([resident(), ...level(lv)]);
const st = await p.until(`window.lap.state === "running" || window.lap.state === "failed"`, 400000);
console.log("state", await p.ev("window.lap.state"));
await sleep(500);
const box = await p.ev(`(() => { const b = document.getElementById('audio').getBoundingClientRect(); return [b.x + b.width / 2, b.y + b.height / 2]; })()`);
await p.click(box[0], box[1]);
await sleep(1500);
console.log("audio start:", JSON.stringify(await p.ev("window.ssAudio.stats()")).slice(0, 300));
await p.ev("window.ssAudio.capture(true)");
const up = [38, "ArrowUp", "ArrowUp"];
await p.down(up[1], up[1], up[0]);
const samples = [];
for (let s = 0; s < secs; s++) {
  await sleep(1000);
  if (s === Math.floor(secs * 0.55)) await p.up(up[1], up[1], up[0]);
  if (s === Math.floor(secs * 0.7)) await p.down(up[1], up[1], up[0]);
  if (s % 5 === 4) { const f = await p.shot(`${a.label}_${s + 1}s`); samples.push(f); }
}
await p.ev("window.ssAudio.capture(false)");
if (a.probe) await p.ev(`window.ssAudio.upload_probe(${JSON.stringify(a.label + "_probe")}, [0, 0.2, 0.4, 0.6, 0.8, 1])`);
const stats = await p.ev("window.ssAudio.stats()");
const up_ = await p.ev(`window.ssAudio.upload(${JSON.stringify(a.label)})`);
const live = await p.ev("window.lap.live");
writeFileSync(`${out}/${a.label}.json`, JSON.stringify({ stats, upload: up_, live, logs: await p.ev("window.lap.logs"), errors: p.errors }, null, 1));
console.log(JSON.stringify({ stats, upload: up_, live, errors: p.errors }, null, 1).slice(0, 3000));
await p.close();
