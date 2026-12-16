// Draws frames of demo.html, and icon.svg, in headless Chrome.
// Usage: node render.mjs OUTPUT_FOLDER FPS
import { spawn } from "node:child_process";
import { mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";

const [out, fps] = [process.argv[2], Number(process.argv[3])];
const chrome =
  process.env.CHROME ?? "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome";
const profile = mkdtempSync(join(tmpdir(), "undertone-"));
const browser = spawn(chrome, [
  "--headless=new",
  "--remote-debugging-port=0",
  `--user-data-dir=${profile}`,
  "--no-first-run",
  "--hide-scrollbars",
  "about:blank",
]);

const port = await new Promise((resolve, reject) => {
  browser.on("exit", () => reject(new Error("Chrome closed early")));
  browser.stderr.on("data", (d) => {
    const found = String(d).match(/ws:\/\/[^:]+:(\d+)/);
    if (found) resolve(found[1]);
  });
});
const tabs = await (await fetch(`http://127.0.0.1:${port}/json`)).json();
const socket = new WebSocket(tabs.find((t) => t.type === "page").webSocketDebuggerUrl);
await new Promise((resolve) => (socket.onopen = resolve));

let id = 0;
const waiting = new Map();
const events = new Map();
socket.onmessage = ({ data }) => {
  const m = JSON.parse(data);
  if (m.id) waiting.get(m.id)(m);
  else events.get(m.method)?.();
};
const send = (method, params = {}) =>
  new Promise((resolve, reject) => {
    waiting.set(++id, (m) => (m.error ? reject(new Error(m.error.message)) : resolve(m.result)));
    socket.send(JSON.stringify({ id, method, params }));
  });
const run = async (expression) => {
  const r = await send("Runtime.evaluate", { expression, returnByValue: true, awaitPromise: true });
  if (r.exceptionDetails) throw new Error(r.exceptionDetails.exception?.description);
  return r.result.value;
};
const open = async (url, width, height) => {
  await send("Emulation.setDeviceMetricsOverride", {
    width, height, deviceScaleFactor: 1, mobile: false,
  });
  const loaded = new Promise((resolve) => events.set("Page.loadEventFired", resolve));
  await send("Page.navigate", { url });
  await loaded;
};
const shoot = async (file) => {
  const { data } = await send("Page.captureScreenshot", { format: "png" });
  writeFileSync(join(out, file), Buffer.from(data, "base64"));
};

try {
  await send("Page.enable");
  await open(new URL("demo.html?capture", import.meta.url).href, 1200, 675);
  await run("document.fonts.ready.then(() => true)");
  const frames = Math.round((await run("window.DURATION")) * fps);
  for (let i = 0; i < frames; i++) {
    await run(`window.renderAt(${i / fps}); true`);
    await shoot(`frame-${String(i).padStart(4, "0")}.png`);
  }
  await open(new URL("icon.svg", import.meta.url).href, 1024, 1024);
  await send("Emulation.setDefaultBackgroundColorOverride", { color: { r: 0, g: 0, b: 0, a: 0 } });
  await shoot("icon.png");
  console.log(`${frames} frames`);
} finally {
  socket.close();
  browser.removeAllListeners("exit");
  await new Promise((resolve) => {
    browser.on("exit", resolve);
    browser.kill();
  });
  rmSync(profile, { recursive: true, force: true, maxRetries: 5 });
}
