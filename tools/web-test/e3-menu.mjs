// E3 menu run (docs/45 section 11): the 3D front-end backdrop (B5) layer by layer, and the menu key sounds through the page's event bank.
// Usage: node e3-menu.mjs --base http://127.0.0.1:8765/lap.html --out DIR --label name
import { writeFileSync } from "node:fs";
import { execSync } from "node:child_process";
import { open, sleep, resident, level, args } from "./cdp.mjs";
const a = args(); const out = a.out, label = a.label || "menu";
const p = await open(`${a.base}?menu=1&rate=match${a.q || ""}`, { out });
const mem = () => +execSync(`powershell.exe -NoProfile -Command "(Get-Process chrome | Measure-Object WorkingSet64 -Sum).Sum / 1MB"`).toString().replace(",", ".");
const t0 = Date.now();
await p.pick([resident(), ...level("downtown")]);
await p.until(`window.lap.state === "menu" || window.lap.state === "failed"`, 300000);
const result = { label, menu_wall_s: (Date.now() - t0) / 1000 };
const box = await p.ev(`(() => { const b = document.getElementById('audio').getBoundingClientRect(); return [b.x + b.width / 2, b.y + b.height / 2]; })()`);
await p.click(box[0], box[1]);
const layers = () => p.ev(`window.lap.logs.filter((l) => l.includes("fe3d: layer"))`);
const waitLayer = async (n) => { await p.until(`window.lap.logs.filter((l) => l.includes("fe3d: layer")).length >= ${n}`, 240000, 1000); };
const keys = { Enter: ["Enter", 13], Down: ["ArrowDown", 40], Esc: ["Escape", 27], Right: ["ArrowRight", 39] };
const press = async (k) => { const [c, v] = keys[k]; await p.key(c, c, v); };
// title (loads FE_title_screen), main menu, season, episode, event, vehicle
await waitLayer(1); await p.shot(`${label}_title`);
await press("Enter"); await waitLayer(2); await p.shot(`${label}_main`);
for (let i = 0; i < 3; i++) { await press("Right"); await sleep(600); }
await press("Enter"); await sleep(1500); await p.shot(`${label}_season`);
await press("Enter"); await sleep(1500); await press("Enter"); await sleep(1500);
await press("Down"); await press("Enter"); await sleep(1500); // vehicle screen
await waitLayer(3).catch(() => {}); await sleep(2000); await p.shot(`${label}_vehicle`);
result.layers = await layers();
result.chrome_ws_mb = mem();
result.audio = await p.ev("window.ssAudio.stats()");
result.live = await p.ev("window.lap.live");
result.errors = p.errors;
writeFileSync(`${out}/${label}.json`, JSON.stringify(result, null, 1));
console.log(JSON.stringify(result, null, 1).slice(0, 4000));
await p.close();
