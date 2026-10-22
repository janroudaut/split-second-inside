// Crawls every page of the docs in a headless Chromium and checks that each in-site link (#/page?id=slug) lands on an existing page and heading.
// Usage: node tools/preview/crawl_anchors.mjs <docs url, e.g. http://127.0.0.1:8792/docs/> [playwright-core dir]; exit 1 if a link is bad.
import { createRequire } from "node:module";
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const base = process.argv[2] || "http://127.0.0.1:8792/docs/";
const require = createRequire((process.argv[3] || process.env.HOME + "/.claude/skills/ui-verify/scripts") + "/");
const { chromium } = require("playwright-core");
const root = path.join(path.dirname(fileURLToPath(import.meta.url)), "../../out/preview/docs");
const SKIP = /^(_|index|topics|entities|trivia|highlights|play|roadmap|blog|guide|README|mistakes|post)/;
const walk = (d, pre) => fs.readdirSync(d, { withFileTypes: true }).flatMap(e => e.isDirectory() ? (e.name === "viewer" || e.name === "diagrams" ? [] : walk(d + "/" + e.name, pre + e.name + "/")) : /\.md$/.test(e.name) && !SKIP.test(pre + e.name) ? [pre + e.name.replace(/\.md$/, "")] : []);
const files = ["blog", "post-2-data", "post-3-method", "post-4-visualization", "guide", "README", "topics", "play", "trivia", "highlights", "mistakes", "entities", "roadmap", ...walk(root, "")].filter(f => fs.existsSync(`${root}/${f}.md`));
const b = await chromium.launch({ executablePath: process.env.CHROMIUM_PATH || "/usr/bin/chromium", headless: true });
const p = await (await b.newContext({ viewport: { width: 1300, height: 900 } })).newPage();
const ids = {}, links = [];
for (const f of files) {
  for (let attempt = 0; attempt < 3 && !ids[f]; attempt++) {
    await p.goto(base + "#/" + f);
    await p.waitForSelector(".markdown-section h1, .markdown-section h2", { timeout: 20000 }).catch(() => {});
    await p.waitForFunction(() => document.querySelector(".markdown-section [id]") || document.querySelector(".markdown-section h1"), null, { timeout: 5000 }).catch(() => {});
    await p.waitForTimeout(600);
    const r = await p.evaluate(() => ({ ids: [...document.querySelectorAll(".markdown-section [id]")].map(e => e.id), links: [...document.querySelectorAll(".markdown-section a[href^='#/']")].map(a => a.getAttribute("href")) }));
    if (r.ids.length || attempt === 2) { ids[f] = new Set(r.ids); for (const h of r.links) links.push([f, h]); }
  }
}
let bad = 0, total = 0, noid = 0;
const out = [];
for (const [from, h] of links) {
  const m = /^#\/([^?]*)(?:\?id=(.*))?$/.exec(decodeURIComponent(h));
  if (!m) continue;
  const page = m[1] || "README", id = m[2];
  total++;
  if (!id) { noid++; if (!(page in ids) && !fs.existsSync(`${root}/${page}.md`)) { bad++; out.push(`PAGE ${from} -> ${h}`); } continue; }
  if (!ids[page]) { bad++; out.push(`UNLOADED ${from} -> ${h}`); continue; }
  if (!ids[page].has(id)) { bad++; out.push(`ANCHOR ${from} -> ${h}`); }
}
console.log(`pages: ${files.length}; links with ?id or page: ${total} (without id: ${noid}); bad: ${bad}`);
console.log(out.slice(0, 60).join("\n"));
await b.close();
process.exit(bad ? 1 : 0);
