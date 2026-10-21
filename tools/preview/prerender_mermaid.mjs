// Renders mermaid sources to SVG in headless Chromium (light and dark), for build_hub.py: node prerender_mermaid.mjs <in.json> <out-dir> <mermaid.min.js>
import { createRequire } from "node:module";
import fs from "node:fs";
import path from "node:path";
const require = createRequire("/home/jroudaut/.claude/skills/ui-verify/scripts/");
const { chromium } = require("playwright-core");
const [inp, outDir, lib] = process.argv.slice(2);
const items = JSON.parse(fs.readFileSync(inp, "utf8"));
fs.mkdirSync(outDir, { recursive: true });
const b = await chromium.launch({ executablePath: process.env.CHROMIUM_PATH || "/usr/bin/chromium", headless: true });
const p = await (await b.newContext({ viewport: { width: 1200, height: 800 } })).newPage();
await p.setContent("<!doctype html><html><body></body></html>");
await p.addScriptTag({ path: lib });
let ok = 0, bad = 0;
for (const [hash, src] of Object.entries(items)) {
  for (const theme of ["default", "dark"]) {
    const file = path.join(outDir, `${hash}-${theme === "dark" ? "d" : "l"}.svg`);
    if (fs.existsSync(file)) continue;
    const r = await p.evaluate(async ([hash, src, theme]) => {
      try {
        const dark = theme === "dark";
        const pie = dark ? ["#5b7fd6", "#d28a52", "#5aa88c", "#b46fb0", "#c9b24d", "#6aaed6", "#c8636b", "#8e9aaf", "#7fb069", "#a889d8", "#d9a066", "#4f9fa8"] : ["#6f93e6", "#f0a35e", "#64b89a", "#c27fc0", "#e0c65a", "#78b8e0", "#e07a82", "#9aa5b8", "#8cc474", "#b497e6", "#eab27a", "#5fb0b8"];
        mermaid.initialize({ startOnLoad: false, theme: "base", securityLevel: "loose", flowchart: { htmlLabels: false }, themeVariables: {
          fontFamily: "system-ui, -apple-system, 'Segoe UI', sans-serif", background: "transparent",
          primaryColor: dark ? "#1f2a44" : "#eaf0fd", primaryBorderColor: dark ? "#7da2ff" : "#2a5bd7", primaryTextColor: dark ? "#d9dce2" : "#232733",
          secondaryColor: dark ? "#2a2f3a" : "#f1f3f6", tertiaryColor: dark ? "#1a1d23" : "#f6f7f9", lineColor: dark ? "#9aa1ae" : "#5d6370", textColor: dark ? "#d9dce2" : "#232733",
          clusterBkg: dark ? "#1a1d23" : "#f6f7f9", clusterBorder: dark ? "#3a404b" : "#cfd4dc", edgeLabelBackground: dark ? "#14161a" : "#ffffff",
          noteBkgColor: dark ? "#2d2a1a" : "#fff7e0", noteBorderColor: dark ? "#8a7a3a" : "#d9c36a", noteTextColor: dark ? "#d9dce2" : "#232733",
          pieStrokeColor: dark ? "#14161a" : "#ffffff", pieOuterStrokeColor: "transparent", pieTitleTextColor: dark ? "#d9dce2" : "#232733", pieSectionTextColor: "#14161a", pieLegendTextColor: dark ? "#d9dce2" : "#232733",
          ...Object.fromEntries(pie.map((c, i) => ["pie" + (i + 1), c])) } });
        const { svg } = await mermaid.render("m" + hash + (dark ? "d" : "l"), src);
        if (!/aria-roledescription="pie"/.test(svg)) return { svg };
        const holder = document.body.appendChild(Object.assign(document.createElement("div"), { innerHTML: svg })), el = holder.querySelector("svg"), bb = el.getBBox(), vb = el.viewBox.baseVal;
        const x0 = Math.min(vb.x, bb.x - 8), x1 = Math.max(vb.x + vb.width, bb.x + bb.width + 8);
        el.setAttribute("viewBox", `${x0} ${vb.y} ${x1 - x0} ${vb.height}`); el.removeAttribute("style"); el.setAttribute("width", "100%");
        const out = holder.innerHTML; holder.remove(); return { svg: out };
      } catch (e) { return { error: String(e && e.message || e).slice(0, 200) }; }
    }, [hash, src, theme]);
    if (r.svg) { fs.writeFileSync(file, r.svg); ok++; } else { fs.writeFileSync(file + ".err", r.error || "error"); bad++; }
  }
}
console.log(`mermaid: ${ok} rendered, ${bad} failed`);
await b.close();
