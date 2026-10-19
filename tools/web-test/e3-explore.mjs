import { open, sleep, resident, level, args } from "./cdp.mjs";
const a = args(); const out = a.out;
const p = await open(`${a.base}?menu=1&rate=match${a.q || ""}`, { out });
await p.pick([resident(), ...level("downtown"), ...level("docks")]);
console.log("menu:", await p.until(`window.lap.state === "menu" || window.lap.state === "failed"`, 300000), await p.ev("window.lap.state"));
await sleep(2000);
await p.shot("m0");
const steps = (a.keys || "").split(",").filter(Boolean);
let n = 1;
for (const k of steps) {
  const [code, vk] = { Enter: ["Enter", 13], Down: ["ArrowDown", 40], Up: ["ArrowUp", 38], Left: ["ArrowLeft", 37], Right: ["ArrowRight", 39], Esc: ["Escape", 27] }[k];
  await p.key(code, code, vk); await sleep(900); await p.shot(`m${n++}_${k}`);
}
await sleep(+(a.settle || 0)); await p.shot("final"); console.log("logs", JSON.stringify((await p.ev("window.lap.logs")).filter((l) => /fe3d|audio|menu/.test(l)).map((l) => l.slice(0, 200))), "errors", JSON.stringify(p.errors), JSON.stringify(await p.ev("window.lap.live")), "console", JSON.stringify(p.logs.slice(-8)));
console.log("profile", JSON.stringify((await p.ev(`localStorage.getItem("split-second-port-profile.ini")`) || "").slice(0, 400)));
if (!a.keep) await p.close();
