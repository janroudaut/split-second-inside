// Shared DevTools-protocol helpers for the E3 scenarios (docs/45 section 11): one tab, worker sessions attached, console errors collected.
import { writeFileSync, mkdirSync } from "node:fs";

export const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
export const GAME = "C:\\Program Files (x86)\\Disney Interactive Studios\\Split Second";
export const level = (l, g = GAME) => [`${g}\\data\\environments\\levels\\${l}.ark`, `${g}\\data\\environments\\levels\\${l}\\sectors\\${l}.static.ark`, `${g}\\data\\environments\\levels\\${l}\\sectors\\${l}.stream.ark`];
export const resident = (g = GAME) => `${g}\\data\\resident.ark`;
export const args = () => Object.fromEntries(process.argv.slice(2).reduce((r, v, i, all) => (v.startsWith("--") ? [...r, [v.slice(2), all[i + 1]]] : r), []));

/** Opens `url` in a new tab of the Chrome on `port`; `init` is a script evaluated before any page script (fake storage, fake pad). */
export async function open(url, { port = 9333, out = ".", init } = {}) {
  mkdirSync(out, { recursive: true });
  const tab = await (await fetch(`http://127.0.0.1:${port}/json/new?${encodeURIComponent("about:blank")}`, { method: "PUT" })).json();
  const ws = new WebSocket(tab.webSocketDebuggerUrl);
  await new Promise((r) => (ws.onopen = r));
  ws.onclose = () => console.error("cdp: websocket closed");
  let id = 0; const pending = new Map(); const errors = []; const logs = [];
  ws.onmessage = ({ data }) => {
    const m = JSON.parse(data);
    if (m.id && pending.has(m.id)) { const [ok, bad] = pending.get(m.id); pending.delete(m.id); m.error ? bad(new Error(JSON.stringify(m.error))) : ok(m.result); return; }
    const who = m.sessionId ? "worker" : "page";
    if (m.method === "Runtime.consoleAPICalled") {
      const text = m.params.args.map((x) => x.value ?? x.description ?? "").join(" ").slice(0, 400);
      if (["error", "assert"].includes(m.params.type)) errors.push(`${who} ${m.params.type}: ${text}`);
      else logs.push(`${who} ${m.params.type}: ${text}`);
    }
    if (m.method === "Runtime.exceptionThrown") errors.push(`${who} exception: ${(m.params.exceptionDetails.exception?.description || m.params.exceptionDetails.text).slice(0, 400)}`);
    if (m.method === "Log.entryAdded" && m.params.entry.level === "error") errors.push(`${who} log: ${m.params.entry.text.slice(0, 300)}`);
    if (m.method === "Target.attachedToTarget") { const s = m.params.sessionId; for (const d of ["Runtime.enable", "Log.enable"]) send(d, {}, s).catch(() => {}); send("Runtime.runIfWaitingForDebugger", {}, s).catch(() => {}); }
  };
  const send = (method, params = {}, sessionId) => new Promise((ok, bad) => { const i = ++id; pending.set(i, [ok, bad]); ws.send(JSON.stringify({ id: i, method, params, ...(sessionId ? { sessionId } : {}) })); });
  const ev = async (expr) => { const r = await send("Runtime.evaluate", { expression: expr, returnByValue: true, awaitPromise: true }); if (r.exceptionDetails) throw new Error(r.exceptionDetails.exception?.description || r.exceptionDetails.text); return r.result.value; };
  for (const d of ["Page.enable", "Runtime.enable", "Log.enable", "DOM.enable"]) await send(d);
  if (init) await send("Page.addScriptToEvaluateOnNewDocument", { source: init });
  await send("Target.setAutoAttach", { autoAttach: true, waitForDebuggerOnStart: true, flatten: true });
  await send("Page.navigate", { url });
  await send("Page.bringToFront");
  await sleep(1500);
  const key = async (code, k = code, vk = 0) => { await send("Input.dispatchKeyEvent", { type: "rawKeyDown", key: k, code, windowsVirtualKeyCode: vk }); await sleep(60); await send("Input.dispatchKeyEvent", { type: "keyUp", key: k, code, windowsVirtualKeyCode: vk }); await sleep(250); };
  const down = (code, k, vk) => send("Input.dispatchKeyEvent", { type: "rawKeyDown", key: k, code, windowsVirtualKeyCode: vk });
  const up = (code, k, vk) => send("Input.dispatchKeyEvent", { type: "keyUp", key: k, code, windowsVirtualKeyCode: vk });
  const shot = async (name) => { const f = `${out}/${name}.png`; writeFileSync(f, Buffer.from((await send("Page.captureScreenshot", { format: "png" })).data, "base64")); return f; };
  const pick = async (files) => { const root = (await send("DOM.getDocument")).root.nodeId; const node = (await send("DOM.querySelector", { nodeId: root, selector: "#files" })).nodeId; await send("DOM.setFileInputFiles", { nodeId: node, files }); };
  const until = async (expr, ms = 600000, step = 300) => { const t = Date.now(); while (Date.now() - t < ms) { const v = await ev(expr); if (v) return v; await sleep(step); } return null; };
  const click = async (x, y) => { for (const type of ["mousePressed", "mouseReleased"]) await send("Input.dispatchMouseEvent", { type, x, y, button: "left", clickCount: 1 }); };
  const close = async () => { try { ws.close(); await fetch(`http://127.0.0.1:${port}/json/close/${tab.id}`); } catch {} };
  return { send, ev, key, down, up, shot, pick, until, click, close, errors, logs, tab };
}
