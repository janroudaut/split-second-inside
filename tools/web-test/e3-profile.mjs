// E3 profile run (docs/49 section 5b, docs/45 section 11): season event raced to the finish by the AI driver, profile in localStorage,
// page reload, profile kept; --nostorage 1 blocks localStorage (every access throws) and checks the menu and the race still run.
// Usage: node e3-profile.mjs --base http://127.0.0.1:8765/lap.html --out DIR --label name [--nostorage 1] [--q "&laps=1&ai=3&drive=1"]
import { writeFileSync } from "node:fs";
import { open, sleep, resident, level, args } from "./cdp.mjs";
const a = args(); const out = a.out, label = a.label || "profile";
const blocked = a.nostorage === "1";
const init = blocked ? `Object.defineProperty(window, "localStorage", { get() { throw new DOMException("blocked", "SecurityError"); } });` : undefined;
const url = `${a.base}?menu=1&rate=match${a.q ?? "&laps=1&ai=3&drive=1"}`;
const files = [resident(), ...level("downtown")];
const prof = (p) => p.ev(`(() => { try { return localStorage.getItem("split-second-port-profile.ini"); } catch (e) { return "THROWS " + e.name; } })()`);
const result = { label, blocked };
let p = await open(url, { out, init });
await p.pick(files);
await p.until(`window.lap.state === "menu" || window.lap.state === "failed"`, 300000);
await sleep(1500);
result.profile_at_menu = await prof(p);
for (const [code, vk] of [["Enter", 13], ["Enter", 13], ["Enter", 13], ["ArrowDown", 40], ["Enter", 13], ["Enter", 13]]) await p.key(code, code, vk); // title, season, episode, event 2, vehicle, car
await p.until(`window.lap.state === "running" || window.lap.state === "failed"`, 300000);
result.state = await p.ev("window.lap.state");
await sleep(8000);
await p.shot(`${label}_race`);
const t0 = Date.now();
const fin = await p.until(`window.lap.logs.some((l) => l.includes("career: event"))`, +(a.wait || 420000), 2000);
result.finish_s = (Date.now() - t0) / 1000;
result.finish_log = (await p.ev("window.lap.logs")).filter((l) => l.includes("career") || l.includes("profile"));
await sleep(1500);
await p.shot(`${label}_finish`);
result.live = await p.ev("window.lap.live");
result.profile_after = await prof(p);
result.errors = p.errors.slice();
await p.close();
if (!blocked) {
  // reload: a new tab on the same origin and profile, menu again, the stored text must be the one written after the race
  p = await open(url, { out });
  await p.pick(files);
  await p.until(`window.lap.state === "menu" || window.lap.state === "failed"`, 300000);
  await sleep(1500);
  result.profile_reloaded = await prof(p);
  result.same_after_reload = result.profile_reloaded === result.profile_after;
  for (const [code, vk] of [["Enter", 13], ["Enter", 13]]) await p.key(code, code, vk);
  await p.shot(`${label}_reloaded_episodes`);
  result.errors.push(...p.errors);
  await p.close();
}
writeFileSync(`${out}/${label}.json`, JSON.stringify(result, null, 1));
console.log(JSON.stringify(result, null, 1).slice(0, 6000));
