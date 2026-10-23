// H43 (docs/45 section 16): the whole season loop in the browser. Menu keys to a season race, pre-race Continue, a race the AI drives until
// the finish, the race-end strip, the results, Continue to the event list, a second race, RETRY EVENT (a third race), pause and resume.
// Usage: node h43-flow.mjs --base http://127.0.0.1:8843/lap.html --out DIR [--lang 1] [--port 9334] [--game 'C:\...\Split Second'] [--label name]
import { writeFileSync, statSync } from "node:fs";
import { open, sleep, resident, level, args, GAME } from "./cdp.mjs";
const a = args(), out = a.out, label = a.label || "h43", lang = a.lang || "1";
const p = await open(`${a.base}?menu=1&rate=match&laps=1&ai=7&drive=1&fast=1&lang=${lang}`, { out, port: +(a.port || 9334) });
await p.ev("localStorage.clear()");
await p.pick([resident(a.game || GAME), ...level("downtown", a.game || GAME)]);
await p.until(`window.lap.state === "menu" || window.lap.state === "failed"`, 300000);
const K = { Enter: ["Enter", 13], Down: ["ArrowDown", 40], Up: ["ArrowUp", 38] };
const press = async (k, wait = 2500) => { const [c, v] = K[k]; await p.key(c, c, v); await sleep(wait); };
const result = { label, lang, races: [], shot_retries: 0 };
// A frame grabbed while the compositor has nothing new comes back black: grab again until the PNG holds a picture.
const shot = async (name) => { for (let i = 0; i < 8; i++) { const f = await p.shot(name); if (statSync(f).size > 20000) return f; result.shot_retries++; await sleep(700); } return `${out}/${name}.png`; };
const stats = () => p.ev("window.lap.live");
const profile = () => p.ev(`localStorage.getItem("split-second-port-profile.ini")`);

async function race(n, tag) {
  await p.until(`window.lap.state === "running"`, 300000);
  await sleep(20000);
  const live = await stats();
  await shot(`${label}_${tag}_hud`);
  const r = { n, tag, picture: live.picture, fps: live.fps, cpu_mean_ms: live.cpu_mean_ms, gap_p95_ms: live.gap_p95_ms, canvas: live.canvas };
  const t0 = Date.now();
  await p.until(`window.lap.state === "menu"`, 900000, 1000);
  r.race_wall_s = (Date.now() - t0) / 1000 + 20;
  r.log = (await p.ev(`window.lap.logs.filter((l) => l.includes("career:")).slice(-1)[0]`));
  result.races.push(r);
  console.log(JSON.stringify(r));
}
const strip = async (tag, replay) => {
  await sleep(2500); await shot(`${label}_${tag}_strip_in`);
  await press("Enter", 600); await shot(`${label}_${tag}_strip_early`); // before TransInFinished: refused
  await sleep(8000); await shot(`${label}_${tag}_strip_ready`);
  await press("Enter", 3000); await shot(`${label}_${tag}_results`);
  if (replay) await press("Down", 500);
  await shot(`${label}_${tag}_results_sel`);
  await press("Enter", 3500); await shot(`${label}_${tag}_after`);
};

// event list: second row of the season is the first downtown race
for (const k of ["Enter", "Enter", "Enter"]) await press(k, 3000);
await press("Down", 500); await press("Enter", 3000); await press("Enter", 3000); // vehicle, pre-race
await shot(`${label}_prerace`);
await press("Enter", 500);
await race(1, "r1");
await strip("r1", false);                      // Continue: back to the event list
result.stage_after_continue = (await stats()).stage;
await press("Enter", 3000); await press("Enter", 3000); // the cursor stays on the event: same race again from the list: vehicle, pre-race
await shot(`${label}_r2_prerace`);
await press("Enter", 500);
await race(2, "r2");
await strip("r2", true);                       // RETRY EVENT: straight into the race
result.profile_after_2 = await profile();
await p.until(`window.lap.state === "running"`, 300000);
await sleep(8000);
await shot(`${label}_r3_hud`);
result.r3_stats = await stats();
await p.key("Escape", "Escape", 27); await sleep(1500); await shot(`${label}_r3_paused`);
const f1 = (await stats()).frames; await sleep(2000); const f2 = (await stats()).frames;
result.paused_frames_delta = f2 - f1;
await p.key("Escape", "Escape", 27); await sleep(3000); await shot(`${label}_r3_resumed`);
result.resumed_frames_delta = (await stats()).frames - f2;
result.errors = p.errors;
writeFileSync(`${out}/${label}.json`, JSON.stringify(result, null, 1));
console.log(JSON.stringify(result, null, 1).slice(0, 5000));
await p.close();
