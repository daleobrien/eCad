#!/usr/bin/env node
// Records a video of eCad clearing a board's tracks and routing it again:
// the whole sheet, a zoom into the board, Delete All Tracks and Vias, Route.
//
//   make web                                  # once, and after changing eCad
//   node scripts/record_routing.mjs [DRAWING.ecad] [OUT.mp4]
//
// It drives the web version in a Chrome with no window, so it needs no
// permission to record the screen and leaves the mouse alone. The drawing is
// copied into that Chrome's own throwaway profile: the file isn't written to.
// Needs Google Chrome (or CHROME=path), ffmpeg and Node 22 or later.

import { spawn } from "node:child_process";
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { homedir, tmpdir } from "node:os";
import { basename, dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const ROOT = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const DRAWING = resolve(process.argv[2] ?? join(homedir(), "Documents/36Keys-2-layer.ecad"));
const OUT = resolve(process.argv[3] ?? join(ROOT, "build/routing.mp4"));
const WEB = join(ROOT, "build/web");
const CHROME = process.env.CHROME ?? "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome";
const [WIDTH, HEIGHT, SCALE] = [1600, 900, 2];
// Where things are in a window that size, for the 36Keys sheet. SHOTS=folder
// has a picture kept of each step, to put these right by.
const SPOTS = {
  route: [17, 129], // the Route activity
  properties: [1467, 25],
  toSheet: [-98, 34], // how far to scroll to have the whole sheet in view
  zoomAt: [1165, 196], // what stays put as the board comes to the middle, near enough
  zoomBy: 3.42,
  deleteAll: [830, 490], // in the question it asks, between two switches (see below)
  routeButton: [67, 546], // in Actions
  aside: [1540, 760], // off the board, while it routes
};
const STOP = process.env.STOP ?? "improve"; // Stop after: route, improve or combine
const QUIET = 4; // seconds with nothing new drawn that say routing is over
const HOLD = 3; // seconds the last picture stays
const LONGEST = 900; // seconds routing may take
const SHOTS = process.env.SHOTS; // a folder for a picture of each step

// A window that isn't there has no pointer to film, so the page draws one.
const CURSOR = `(() => {
  const pointer = document.createElement("div");
  pointer.style.cssText = "position:fixed;left:0;top:0;z-index:2147483647;pointer-events:none;filter:drop-shadow(0 1px 2px #0006)";
  pointer.innerHTML = '<svg width="22" height="30" viewBox="0 0 16 22"><path d="M1 1v16l4-3.8 2.6 6 2.6-1.1-2.6-6H13z" fill="#000" stroke="#fff" stroke-width="1.3"/></svg>';
  document.body.append(pointer);
  addEventListener("mousemove", (e) => { pointer.style.transform = "translate(" + e.clientX + "px," + e.clientY + "px)"; }, true);
})()`;

const sleep = (ms) => new Promise((done) => setTimeout(done, ms));
const work = mkdtempSync(join(tmpdir(), "ecad-record-"));
const children = [];

function start(command, args, options = {}) {
  const child = spawn(command, args, { stdio: "ignore", ...options });
  children.push(child);
  return child;
}

async function until(what, seconds, test) {
  const end = Date.now() + seconds * 1000;
  while (Date.now() < end) {
    const got = await test().catch(() => undefined);
    if (got) return got;
    await sleep(100);
  }
  throw new Error(`Gave up waiting for ${what}`);
}

// Chrome's debugging protocol, over its WebSocket.
async function connect(address) {
  const socket = new WebSocket(address);
  await new Promise((open, fail) => { socket.onopen = open; socket.onerror = fail; });
  let last = 0;
  const waiting = new Map();
  const heard = {};
  socket.onmessage = ({ data }) => {
    const { id, result, error, method, params } = JSON.parse(data);
    if (!id) return heard[method]?.(params);
    const { done, fail } = waiting.get(id);
    waiting.delete(id);
    error ? fail(new Error(error.message)) : done(result);
  };
  const send = (method, params = {}) => new Promise((done, fail) => {
    waiting.set(++last, { done, fail });
    socket.send(JSON.stringify({ id: last, method, params }));
  });
  return { send, on: (method, f) => { heard[method] = f; } };
}

async function main() {
  for (const needed of [DRAWING, join(WEB, "ecad.js"), CHROME]) {
    if (!existsSync(needed)) throw new Error(`${needed} isn't there${needed.startsWith(WEB) ? ": run `make web`" : ""}`);
  }
  mkdirSync(dirname(OUT), { recursive: true });

  const port = 8700 + Math.floor(Math.random() * 200);
  start("python3", [join(ROOT, "web/serve.py"), WEB, String(port)]);
  const site = `http://localhost:${port}`;
  await until("the server", 10, async () => (await fetch(`${site}/files.js`)).ok);
  start(CHROME, [
    "--headless=new", `--user-data-dir=${join(work, "profile")}`, "--remote-debugging-port=0",
    "--no-first-run", "--enable-unsafe-webgpu", "--hide-scrollbars",
    `--window-size=${WIDTH},${HEIGHT}`, `--force-device-scale-factor=${SCALE}`, "about:blank",
  ]);
  const debug = await until("Chrome", 20, async () =>
    readFileSync(join(work, "profile/DevToolsActivePort"), "utf8").split("\n")[0]);
  const [target] = await until("a tab", 10, async () =>
    (await (await fetch(`http://127.0.0.1:${debug}/json`)).json()).filter((t) => t.type === "page"));
  const { send, on } = await connect(target.webSocketDebuggerUrl);
  await send("Page.enable");
  await send("Runtime.enable");
  await send("Emulation.setDeviceMetricsOverride", { width: WIDTH, height: HEIGHT, deviceScaleFactor: SCALE, mobile: false });
  const run = async (expression) => {
    const { result, exceptionDetails } = await send("Runtime.evaluate", { expression, awaitPromise: true, returnByValue: true });
    if (exceptionDetails) throw new Error(exceptionDetails.exception?.description ?? exceptionDetails.text);
    return result.value;
  };
  on("Runtime.consoleAPICalled", ({ type, args }) => {
    if (type === "error") console.error("page:", args.map((a) => a.value ?? a.description).join(" "));
  });

  // Put the drawing, and what eCad should open, where the page keeps its files.
  const name = basename(DRAWING);
  await send("Page.navigate", { url: `${site}/files.js` });
  await until("the page's store", 10, () => run(`location.origin === "${site}"`));
  await run(`(async () => {
    const opening = indexedDB.open("ecad", 1);
    opening.onupgradeneeded = () => opening.result.createObjectStore("files");
    await new Promise((done, fail) => { opening.onsuccess = done; opening.onerror = fail; });
    const change = opening.result.transaction("files", "readwrite");
    const put = (path, bytes) => change.objectStore("files").put({ bytes, when: Date.now() }, path);
    put(${JSON.stringify(`/Drawings/${name}`)}, Uint8Array.fromBase64("${readFileSync(DRAWING).toString("base64")}"));
    put("/State/recent.txt", new TextEncoder().encode(${JSON.stringify(`/Drawings/${name}\n`)}));
    // Lay what's routed without asking, and stop where the video is to.
    put("/State/lay-when-done.txt", new TextEncoder().encode("on"));
    put("/State/route-button.txt", new TextEncoder().encode("open ${STOP} laid not-pins neater"));
    await new Promise((done, fail) => { change.oncomplete = done; change.onabort = fail; });
    opening.result.close();
  })()`);
  await send("Page.navigate", { url: `${site}/index.html` });
  await until("eCad to start", 60, () => run(`!!document.querySelector("canvas") && !document.getElementById("loading")`));
  await sleep(2500);

  const shot = async (called) => {
    if (!SHOTS) return;
    const { data } = await send("Page.captureScreenshot", { format: "png" });
    writeFileSync(join(SHOTS, `${called}.png`), Buffer.from(data, "base64"));
  };
  const mouse = (type, x, y, more = {}) => send("Input.dispatchMouseEvent", { type, x, y, ...more });
  let at = [968, 700];
  // Run `step(from 0 to 1, eased)` for `ms`, about 60 times a second.
  const ease = (t) => t * t * (3 - 2 * t);
  const over = async (ms, step) => {
    const began = performance.now();
    for (let t = 0; t < 1;) {
      t = Math.min(1, (performance.now() - began) / ms);
      const next = sleep(16);
      await step(ease(t));
      await next;
    }
  };
  const glide = async (to, ms = 700) => {
    const from = at;
    await over(ms, (t) => mouse("mouseMoved", ...from.map((v, i) => v + (to[i] - v) * t)));
    at = to;
  };
  const click = async (to, ms) => {
    await glide(to, ms);
    await sleep(250);
    await mouse("mousePressed", ...at, { button: "left", buttons: 1, clickCount: 1 });
    await sleep(90);
    await mouse("mouseReleased", ...at, { button: "left", clickCount: 1 });
  };
  // Scroll as far as (dx, dy) at the pointer; with ⌘ held, zoom.
  const scroll = async (dx, dy, ms, modifiers = 0) => {
    let done = 0;
    await over(ms, async (t) => {
      const part = t - done;
      done = t;
      await mouse("mouseWheel", ...at, { deltaX: -dx * part, deltaY: -dy * part, modifiers });
    });
  };
  const zoom = (times, ms) => scroll(0, 30 * Math.log(times) / Math.log(1.1), ms, 4);

  // Off camera: the Route panel open, Properties away, the whole sheet in view.
  await click(SPOTS.route, 50);
  await sleep(300);
  await click(SPOTS.properties, 50);
  await sleep(300);
  await glide([968, 700], 50);
  await scroll(...SPOTS.toSheet, 200);
  await run(CURSOR);
  await mouse("mouseMoved", ...at);
  await sleep(1500);
  await shot("1-sheet");

  // Every frame Chrome draws, with when it drew it.
  const frames = [];
  on("Page.screencastFrame", ({ data, metadata, sessionId }) => {
    send("Page.screencastFrameAck", { sessionId });
    const file = join(work, `${String(frames.length).padStart(6, "0")}.jpg`);
    writeFileSync(file, Buffer.from(data, "base64"));
    frames.push({ file, when: metadata.timestamp });
  });
  await send("Page.startScreencast", { format: "jpeg", quality: 95, maxWidth: WIDTH * SCALE, maxHeight: HEIGHT * SCALE });

  await sleep(2500);
  await glide(SPOTS.zoomAt, 1000);
  await sleep(300);
  await zoom(SPOTS.zoomBy, 2200);
  await sleep(1500);
  await shot("2-board");

  // ⌘K, Delete All Tracks and Vias.
  const key = async (key, code, number, more = {}) => {
    const what = { key, code, windowsVirtualKeyCode: number, nativeVirtualKeyCode: number, ...more };
    await send("Input.dispatchKeyEvent", { type: more.text ? "keyDown" : "rawKeyDown", ...what });
    await send("Input.dispatchKeyEvent", { type: "keyUp", ...what, text: undefined });
  };
  await key("k", "KeyK", 75, { modifiers: 4 });
  await sleep(700);
  for (const c of "delete all") {
    const letter = c === " " ? ["Space", 32] : [`Key${c.toUpperCase()}`, c.toUpperCase().charCodeAt(0)];
    await key(c, ...letter, { text: c });
    await sleep(90);
  }
  await sleep(1000);
  await shot("3-palette");
  await key("Enter", "Enter", 13, { text: "\r" });
  await sleep(1200);
  await shot("4-sure");
  // In a browser the press reaches the board under the question too, and the
  // release doesn't: a switch there would be picked up and follow the pointer.
  // So the button is over a gap between switches, and the mouse is let go again.
  await click(SPOTS.deleteAll, 900);
  await sleep(50);
  await mouse("mouseReleased", ...at, { button: "left", clickCount: 1 });
  await sleep(1200);
  await click(SPOTS.route, 800); // that press picked a pour, which opened Pours
  await sleep(1200);
  await shot("5-cleared");

  // Route, until nothing on the page has changed for a while.
  await click(SPOTS.routeButton, 900);
  const began = Date.now() / 1000;
  await sleep(500);
  await glide(SPOTS.aside, 700);
  await sleep(1000);
  await shot("6-routing");
  await until("routing to end", LONGEST, async () => Date.now() / 1000 - frames.at(-1).when > QUIET);
  const ended = frames.at(-1).when;
  await shot("7-routed");
  await send("Page.stopScreencast");
  console.log(`Routed in ${(ended - began).toFixed(1)} s, ${frames.length} frames`);

  // Each frame for as long as it was on the page, at a steady rate.
  const lines = frames.map(({ file, when }, i) => {
    const next = frames[i + 1]?.when ?? when + HOLD;
    return `file '${file}'\nduration ${Math.max(0, next - when).toFixed(4)}`;
  });
  writeFileSync(join(work, "frames.txt"), `${lines.join("\n")}\nfile '${frames.at(-1).file}'\n`);
  const made = start("ffmpeg", [
    "-y", "-v", "error", "-f", "concat", "-safe", "0", "-i", join(work, "frames.txt"),
    "-vf", "fps=60,scale=2560:-2:flags=lanczos,format=yuv420p", "-c:v", "libx264", "-preset", "medium",
    "-crf", "18", "-threads", "4", "-movflags", "+faststart", OUT,
  ], { stdio: ["ignore", "ignore", "inherit"] });
  const code = await new Promise((done, fail) => { made.on("exit", done); made.on("error", fail); });
  if (code !== 0) throw new Error("ffmpeg couldn't make the video");
  console.log(`Wrote ${OUT}`);
}

try {
  await main();
} catch (error) {
  console.error(`record_routing: ${error.message}`);
  process.exitCode = 1;
} finally {
  for (const child of children) child.kill();
  await sleep(500);
  rmSync(work, { recursive: true, force: true, maxRetries: 5 });
  process.exit();
}
