// Takes the README's pictures from the interface with pretend servers: node dev/shots.mjs
import http from "node:http"; import fs from "node:fs"; import path from "node:path"; import os from "node:os"; import { spawn } from "node:child_process"; import { fileURLToPath } from "node:url";
const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), ".."), out = path.join(root, "docs/images"), wait = (t) => new Promise((r) => setTimeout(r, t));
const TYPES = { ".html": "text/html", ".js": "text/javascript", ".css": "text/css", ".webp": "image/webp", ".png": "image/png", ".woff2": "font/woff2" };
const phone = { me: { owner: true }, host: "Aarav", servers: [["Copper Bay", "Paper", "running", "coast", ["Marlowe", "pixel_ada", "Juniper"], 1830, 11], ["Sakura Realms", "Bedrock", "running", "cherry", [], 420, 2], ["Lantern Hill", "Vanilla", "stopped", "night", [], null, null]].map(([name, kind, phase, cover, players, memory, cpu]) => ({ id: name, name, kind, version: "26.4.1", java: kind !== "Bedrock", phase, cover, players, maxPlayers: 20, memory, cpu, agreed: true, guests: true, can: ["start", "stop", "players", "console", "commands"], link: phase === "running" ? "https://x" : "" })) };
const log = ["[11:02:20 INFO]: Done (5.912s)! For help, type \"help\"", "[11:04:51 INFO]: Marlowe joined the game", "[11:05:40 INFO]: <Marlowe> who left the gate open again", "[11:06:12 INFO]: pixel_ada joined the game", "[11:07:03 INFO]: Juniper joined the game"];
const banner = `<!doctype html><style>@font-face{font-family:H;src:url(/fonts/latin.woff2);font-weight:100 900}body{margin:0;width:1280px;height:420px;overflow:hidden;position:relative;font-family:H;color:#f4f2ee}img.b{position:absolute;inset:0;width:100%;height:100%;object-fit:cover;object-position:50% 58%}i{position:absolute;inset:0;background:linear-gradient(90deg,rgb(13 14 15/.93) 8%,rgb(13 14 15/.62) 44%,transparent 78%)}div{position:absolute;left:72px;top:50%;transform:translateY(-50%);display:grid;grid-template-columns:auto 1fr;gap:4px 26px;align-items:center}div img{width:128px}h1{margin:0;font-size:92px;letter-spacing:-.04em;line-height:1}p{grid-column:1/3;margin:16px 0 0;font-size:29px;font-weight:500;max-width:19em;line-height:1.3}</style><img class=b src=/art/meadow.webp><i></i><div><img src=/art/logo.webp><h1>Kiln</h1><p>Host Minecraft servers on your own PC. 31 server types, one small app.</p></div>`;
const srv = http.createServer((q, r) => {
  const p = decodeURIComponent(q.url.split("?")[0]), send = (type, b) => { r.writeHead(200, { "Content-Type": type }); r.end(b); };
  if (p === "/banner") return send("text/html", banner);
  if (p === "/phone") return send("text/html", fs.readFileSync(path.join(root, "src-tauri/phone/index.html")));
  if (p.startsWith("/phone.")) return send(TYPES[path.extname(p)], fs.readFileSync(path.join(root, "src-tauri/phone", p)));
  if (p === "/friend") return send("text/html", fs.readFileSync(path.join(root, "src-tauri/phone/friend.html")));
  if (p === "/friend.js") return send("text/javascript", fs.readFileSync(path.join(root, "src-tauri/phone/friend.js")));
  if (p === "/icon.png") return send("image/png", fs.readFileSync(path.join(root, "src-tauri/icons/128x128.png")));
  if (p === "/api/need") return send("application/json", JSON.stringify({ id: "0", name: "Cobble Club", host: "Aarav", game: "1.21.1", loader: "fabric", mods: Array(34).fill(""), pack_name: "", by_hand: [] }));
  if (p === "/api/hello") return send("application/json", JSON.stringify({ google: true, host: "Aarav" }));
  if (p === "/api/google/start") return send("application/json", JSON.stringify({ ticket: "t", code: "WDJB-MJHT", every: 5 }));
  if (p === "/api/google/poll") return send("application/json", JSON.stringify({ wait: true }));
  if (p === "/api/state" && /player/.test(q.headers.authorization)) return send("application/json", JSON.stringify({ me: { name: "pixel_ada", role: "player" }, host: "Aarav", servers: phone.servers.slice(0, 1).map((s) => ({ ...s, can: ["start"] })) }));
  if (p === "/api/state") return send("application/json", JSON.stringify(phone));
  if (p.startsWith("/api/log")) return send("application/json", JSON.stringify({ run: 1, next: 5, lines: q.url.endsWith("=0") ? log : [] }));
  if (/^\/art\/[a-z]+$/.test(p)) return send("image/webp", fs.readFileSync(path.join(root, "ui", p + "-s.webp")));
  const f = p === "/mock.js" ? path.join(root, "dev/mock.js") : path.join(root, "ui", p === "/" ? "index.html" : p);
  if (!f.startsWith(root) || !fs.existsSync(f)) { r.writeHead(404); return r.end(); }
  send(TYPES[path.extname(f)] || "text/plain", p === "/" ? fs.readFileSync(f, "utf8").replace("<head>", '<head><script src="/mock.js"></script>') : fs.readFileSync(f));
}).listen(4199, "127.0.0.1");
const edge = ["C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe", "C:/Program Files/Microsoft/Edge/Application/msedge.exe"].find(fs.existsSync), prof = fs.mkdtempSync(path.join(process.env.TEMP || os.tmpdir(), "kiln-shots-"));
const app = spawn(edge, ["--headless=new", "--remote-debugging-port=9334", "--user-data-dir=" + prof, "--no-first-run", "--hide-scrollbars", "about:blank"], { stdio: "ignore" });
let tab; for (let i = 0; i < 60 && !tab; i++) { await wait(250); tab = await fetch("http://127.0.0.1:9334/json").then((r) => r.json()).then((l) => l.find((x) => x.type === "page")).catch(() => null); }
const ws = new WebSocket(tab.webSocketDebuggerUrl), wants = {}; let n = 0; await new Promise((r) => (ws.onopen = r)); ws.onmessage = (m) => { const d = JSON.parse(m.data); wants[d.id]?.(d); };
const cdp = (method, params = {}) => new Promise((r) => { wants[++n] = r; ws.send(JSON.stringify({ id: n, method, params })); });
const js = async (e) => { const r = await cdp("Runtime.evaluate", { expression: `(async()=>{${e}})()`, awaitPromise: true }); if (r.result.exceptionDetails) throw new Error(r.result.exceptionDetails.exception.description); };
const at = async (url, width, height, scale = 1.5) => { await cdp("Emulation.setDeviceMetricsOverride", { width, height, deviceScaleFactor: scale, mobile: false }); await cdp("Page.navigate", { url: "http://127.0.0.1:4199" + url }); await wait(1500); };
const shot = async (name) => { await wait(500); fs.writeFileSync(path.join(out, name + ".webp"), Buffer.from((await cdp("Page.captureScreenshot", { format: "webp", quality: 86 })).result.data, "base64")); console.log(name); };
const open = (s) => js(`[...document.querySelectorAll(".srv,.nav,#rail .btn")].find(b=>b.textContent.includes(${JSON.stringify(s)})).click()`), tabTo = (s) => js(`[...document.querySelectorAll("[role=tab]")].find(b=>b.textContent===${JSON.stringify(s)}).click()`);
try {
  fs.mkdirSync(out, { recursive: true });
  await at("/banner", 1280, 420); await shot("banner");
  await at("/?shots", 1240, 800); await shot("servers");
  await open("Copper Bay"); await wait(14000); await shot("console");
  await tabTo("Players"); await wait(900); await js('document.querySelector(".open1 .name").click()'); await wait(1300); await js('document.querySelector("#main").scrollTop=210'); await shot("player");
  await js('document.querySelector(".who1 .btn").click()'); await wait(1300); await shot("give"); await js('[...document.querySelectorAll("#ask .btn")].find(b=>b.textContent==="Done").click()'); await wait(400);
  await tabTo("Settings"); await wait(500); await js('[...document.querySelectorAll(".btn")].find(b=>b.textContent.startsWith("Make a copy")).click()'); await wait(700); await shot("copy"); await js('[...document.querySelectorAll("#ask .btn")].find(b=>b.textContent==="Cancel").click()'); await wait(400);
  await tabTo("Network"); await shot("network"); await tabTo("Plugins"); await wait(1400); await shot("plugins"); await tabTo("Discord"); await shot("discord"); await open("Cinder Peak"); await wait(900); await shot("doctor");
  await open("Friends"); await shot("friends"); await open("Cloud backups"); await shot("cloud"); await open("New server"); await shot("create");
  await js('localStorage.look=JSON.stringify({theme:"light"})'); await at("/?shots", 1240, 800); await js("localStorage.clear()"); await shot("light");
  await at("/phone#x", 390, 780, 2); await shot("phone-servers"); await js('document.querySelector(".card").click()'); await wait(700); await shot("phone-console");
  await at("/friend#x", 390, 780, 2); await shot("invite");
  if (process.env.EXTRA) { await at("/phone", 390, 780, 1); await shot("../../../.build/tmp/sign"); await js('document.querySelector(".g").click()'); await shot("../../../.build/tmp/code"); await at("/phone?1#player", 390, 780, 1); await js('document.querySelector(".card").click()'); await wait(700); await shot("../../../.build/tmp/player"); }
} finally { app.kill(); srv.close(); await wait(800); fs.rmSync(prof, { recursive: true, force: true, maxRetries: 5 }); process.exit(0); }
