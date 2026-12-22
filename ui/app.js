import { $, ask, busy, call, copy, fill, flip, frame, gb, h, icon, listen, oops, plural, sheet, size, toast } from "./kit.js";
import { drawMake, onProgress } from "./make.js";
import { drawDoctor } from "./doctor.js";
import { drawPeople, loadPeople, peopleWaiting, readyMods } from "./people.js";
import { drawPhone, loadUpdate, showUpdate, updateCard, updateWaiting } from "./extras.js";
import { TABS, addLines, drawTab, onServer } from "./tabs.js";

export const S = { servers: [], kinds: {}, about: {}, page: "home", open: null, tab: "console", graph: {} };
export const now = () => S.servers.find((s) => s.id === S.open);
export const isUp = (s) => ["starting", "running", "stopping", "left"].includes(s.phase);
export const kindOf = (s) => S.kinds[s.kind] || { name: s.kind, addons: [] };
const WORDS = { stopped: "Off", starting: "Starting", running: "Running", stopping: "Saving and stopping", crashed: "Crashed", left: "Still running from last time" };

// ---- pictures ------------------------------------------------------------

export const COVERS = ["meadow", "peaks", "mesa", "cherry", "night", "coast", "ember", "end"];
const own = {};
/** A server's picture: one of Kiln's, or the user's own, which arrives a moment later. */
export function cover(s, small, props) {
  const el = h("img", { alt: "", draggable: false, ...props }), pick = COVERS.includes(s.cover) ? s.cover : COVERS[[...s.id].reduce((a, c) => a + c.charCodeAt(0), 0) % 8];
  if (s.cover === "own") (own[s.id] ||= call("cover", { id: s.id })).then((d) => (el.src = d), () => (el.src = `art/${pick}.webp`));
  else el.src = `art/${pick}${small ? "-s" : ""}.webp`;
  return el;
}
export const forgetCover = (id) => delete own[id];

// ---- side ------------------------------------------------------------------

const state = (s) => h("span", { className: "state " + s.phase }, h("i", { className: "dot" }), s.phase === "running" && s.players.length ? `${plural(s.players.length, "player")} on` : WORDS[s.phase]);

export function drawRail() {
  const nav = (page, ic, text) => h("button", { className: "nav", "aria-current": String(S.page === page), onclick: () => go(page) }, icon(ic), text);
  const top = $("#rail ul")?.scrollTop;
  fill($("#rail"),
    h("button", { className: "btn hot", onclick: () => go("make") }, icon("plus"), "New server"),
    nav("home", "home", "All servers"), nav("join", "link", "Join with a link"), nav("people", "people", peopleWaiting() ? `Friends (${peopleWaiting()} waiting)` : "Friends"), nav("phone", "phone", "Phone control"),
    h("h2", {}, "Your servers"),
    h("ul", {}, S.servers.length ? S.servers.map((s) => h("li", {}, h("button", { className: `srv ${s.phase} ${isUp(s) ? "" : "off"}`, "aria-current": String(S.page === "server" && s.id === S.open), onclick: () => go("server", s.id) },
      cover(s, true, { className: "thumb" }), h("span", { className: "grow" }, h("b", { className: "cut" }, s.name), h("small", {}, h("i", { className: "dot" }), s.phase === "running" && s.players.length ? `${plural(s.players.length, "player")} on` : WORDS[s.phase]))))) : h("li", { className: "small soft", style: { padding: "4px 10px" } }, "Nothing here yet.")),
    updateWaiting() && h("button", { className: "nav news", onclick: showUpdate }, icon("down"), h("span", { className: "grow cut" }, S.update.state === "downloading" ? `Updating, ${S.update.percent}%` : `Update to ${S.update.version}`)),
    nav("settings", "gear", "Kiln settings"));
  if (top) $("#rail ul").scrollTop = top;
}

/** Set by a page that holds unsaved work; asks before leaving it. */
export const guard = { check: null };
export async function go(page, id) {
  if (guard.check && !(await guard.check())) return;
  guard.check = null;
  if (id && id !== S.open) S.tab = "console";
  S.page = page; S.open = id || null;
  drawRail(); drawMain();
}
export function drawMain() {
  clearInterval(S.timer);
  if (S.page === "server" && !now()) S.page = "home";
  $("#main").scrollTop = 0;
  ({ home: drawHome, make: drawMake, join: drawJoin, phone: drawPhone, people: drawPeople, settings: drawSettings, server: drawServer })[S.page]();
}

// ---- starting and stopping ----------------------------------------------------

/** The user reads and ticks this; Kiln never does it for them. */
export const agreeBox = (onset, checked) => h("label", { className: "agree" }, h("input", { type: "checkbox", checked, onchange: (e) => onset(e.target.checked) }), h("span", {}, "I have read and agree to the ", h("button", { type: "button", className: "link", onclick: (e) => { e.preventDefault(); call("open_link", { which: "eula" }).catch(oops); } }, "Minecraft EULA")));

export async function start(s, btn) {
  if (!s.agreed) {
    const yes = await sheet("Before the first start", (end) => {
      const b = h("button", { className: "btn hot", disabled: true, onclick: () => end(true) }, "Agree and start");
      return [h("p", {}, "Mojang asks everyone who runs a Minecraft server to agree to its licence."), agreeBox((on) => (b.disabled = !on)), h("div", { className: "ends" }, h("button", { className: "btn", onclick: () => end() }, "Not now"), b)];
    });
    if (!yes) return;
    if ((await busy(btn, null, () => call("agree", { id: s.id }))) === undefined) return;
  }
  await busy(btn, null, () => call("start", { id: s.id }));
}
export function powerButton(s, slim) {
  const size = slim ? " slim" : " big";
  if (s.phase === "running" || s.phase === "left") return h("button", { className: "btn" + size, onclick: (e) => busy(e.currentTarget, null, () => call("stop", { id: s.id })) }, icon("stop"), "Stop");
  if (isUp(s)) return h("button", { className: "btn" + size, disabled: true }, s.phase === "starting" ? "Starting…" : "Saving…");
  return h("button", { className: "btn hot" + size, onclick: (e) => start(s, e.currentTarget) }, icon("play"), "Start");
}

// ---- all servers -------------------------------------------------------------

function drawHome() {
  if (!S.servers.length) return fill($("#main"), h("section", { className: "welcome" }, h("img", { src: "art/night.webp", alt: "" }), h("h1", {}, "Your own Minecraft server, on this PC"),
    h("p", {}, "Pick what to run and give it a name. Kiln downloads everything it needs, including the right Java."), h("div", { className: "row" }, h("button", { className: "btn hot big", onclick: () => go("make") }, icon("plus"), "Create a server"), h("button", { className: "btn big", onclick: () => go("join") }, icon("link"), "Join with a link"))));
  const up = S.servers.filter(isUp).length;
  fill($("#main"), h("div", { className: "page" },
    h("div", { className: "head" }, h("div", {}, h("h1", {}, "All servers"), h("p", {}, `${up ? `${up} of ${S.servers.length} running.` : "All off."} ${up ? "They keep running in the tray when you close this window." : ""}`))),
    h("div", { className: "shelf" }, S.servers.map((s) => h("article", { className: "tile" },
      h("button", { className: "face", "aria-label": `Open ${s.name}`, onclick: () => go("server", s.id) }, cover(s, true, { className: "pict" + (isUp(s) ? "" : " off") }), h("div", { className: "under" }, h("b", { className: "cut" }, s.name), h("span", { className: "small soft cut" }, `${kindOf(s).name} ${s.version === "latest" || s.version === "custom" ? "" : s.version}`), state(s))),
      powerButton(s, true))))));
}

// ---- one server --------------------------------------------------------------

export const ui = {};
function drawServer() {
  const s = now(), tabs = TABS(s);
  if (!tabs.some((t) => t[0] === S.tab)) S.tab = "console";
  ui.pict = cover(s, false, { className: isUp(s) ? "" : "off" });
  ui.sign = h("div", { className: "row", style: { flex: 1, "justify-content": "space-between", "align-items": "end" } });
  ui.hero = h("section", { className: "hero" }, ui.pict, ui.sign);
  ui.body = h("div", { role: "tabpanel", style: { "min-height": 0 } }); ui.doc = h("div", { role: "status", hidden: true });
  const pick = async (b, k) => {
    if (guard.check && !(await guard.check())) return;
    guard.check = null; S.tab = k;
    for (const x of bar.children) { x.setAttribute("aria-selected", String(x === b)); x.tabIndex = x === b ? 0 : -1; }
    b.scrollIntoView({ inline: "nearest", block: "nearest" });
    show();
  };
  const bar = h("div", { className: "tabs", role: "tablist", onkeydown: (e) => {
    const step = { ArrowRight: 1, ArrowLeft: -1 }[e.key];
    if (!step) return;
    const all = [...bar.children], next = all[(all.indexOf(document.activeElement) + step + all.length) % all.length];
    next.focus(); next.click();
  } }, tabs.map(([k, t]) => h("button", { role: "tab", "aria-selected": String(k === S.tab), tabIndex: k === S.tab ? 0 : -1, onclick: (e) => pick(e.currentTarget, k) }, t)));
  const box = h("div", { className: "server" }, ui.hero, bar, ui.doc, ui.body);
  const show = () => { box.classList.toggle("fit", S.tab === "console" || S.tab === "files"); $("#main").scrollTop = 0; drawTab(); };
  fill($("#main"), box);
  drawHero(); show(); measure();
  S.timer = setInterval(measure, 2000);
}

export function drawHero() {
  const s = now(), k = kindOf(s);
  drawDoctor(ui.doc);
  ui.pict.classList.toggle("off", !isUp(s));
  const old = $("h1", ui.sign);
  fill(ui.sign,
    h("div", { className: "grow" }, old && old.textContent === s.name ? old : h("h1", {}, s.name), h("div", { className: "meta" }, state(s), h("span", {}, `${k.name}${["latest", "custom"].includes(s.version) ? "" : " " + s.version}`), s.pack && h("span", { className: "cut" }, s.pack), s.earlyBuild && h("span", { title: "The makers call this build unfinished. Keep backups." }, "Early build"))),
    h("div", { className: "row" }, ["starting", "stopping", "left"].includes(s.phase) && h("button", { className: "btn bare", onclick: async () => {
      if (await ask("Force it to stop?", "Use this only if the server has frozen. Anything since the last save is lost.", "Force stop")) call("kill", { id: s.id }).catch(oops);
    } }, "Force stop"),
    s.phase === "running" && h("button", { className: "btn big", onclick: (e) => busy(e.currentTarget, null, () => call("restart", { id: s.id })) }, icon("redo"), "Restart"), powerButton(s)));
}

async function measure() {
  const s = now();
  if (!s || document.hidden) return;
  if (s.phase === "left") { const f = (await call("servers").catch(() => [])).find((x) => x.id === s.id); if (f && f.phase !== "left") put(f); return; }
  const v = await call("stats", { id: s.id }).catch(() => null);
  const g = (S.graph[s.id] ||= []);
  if (v) { g.push(v); if (g.length > 60) g.shift(); } else g.length = 0;
  if (now()?.id === s.id) ui.gauges?.(v, g);
}

// ---- joining someone else ------------------------------------------------------

async function drawJoin() {
  const list = h("div", { className: "list" });
  const show = (all) => { list.hidden = !all.length; fill(list, all.map((j) => h("div", { className: "item" }, h("div", { className: "pic" }, icon("link")),
    h("div", { className: "grow" }, h("p", {}, "In Minecraft, choose Multiplayer, Direct Connection, and join"), h("b", { className: "copyable" }, `127.0.0.1:${j.port}`), h("p", { className: "cut" }, j.link.replace(/[^/]+$/, "…"))),
    h("button", { className: "btn slim", onclick: () => copy(`127.0.0.1:${j.port}`, "Address copied.") }, icon("copy"), "Copy"), h("button", { className: "btn slim", onclick: () => call("join_close", { port: j.port }).then(show, oops) }, "Disconnect")))); };
  const hint = h("p", { role: "status" });
  const link = h("input", { type: "text", placeholder: "Paste the link here", "aria-label": "Join link", spellcheck: false, autocomplete: "off" });
  fill($("#main"), h("div", { className: "page", style: { "max-width": "860px" } },
    h("div", { className: "head" }, h("div", {}, h("h1", {}, "Join with a link"), h("p", {}, "Paste the link a friend sent you. If their server has mods, Kiln sets those up too."))),
    h("form", { className: "row", onsubmit: async (e) => {
      e.preventDefault();
      if (!link.value.trim()) return link.focus();
      const text = link.value, btn = $("button", e.currentTarget);
      const all = await busy(btn, "Connecting…", () => call("join_open", { link: text }));
      if (!all) return;
      link.value = ""; show(all); S.profile = "";
      const port = all[all.length - 1].port, need = await busy(btn, "Checking mods…", () => call("join_look", { link: text }));
      if (need?.game) fill(hint, `Use Minecraft ${need.game}.`);
      await readyMods(text, need, port);
      if (S.profile || (need?.loader && need.state === "ready")) fill(hint, h("b", {}, "Now: "), `restart the Minecraft Launcher, pick "${S.profile || need.name + " (Kiln)"}", press Play, then join ${need.name} from Multiplayer. If it isn't listed, use Direct Connection with the address above.`);
      else toast("Connected. Join from Minecraft with the address below.");
    } }, h("div", { className: "grow" }, link), h("button", { className: "btn hot" }, "Connect")),
    list, hint, h("p", { className: "small soft" }, "Keep Kiln running while you play. These links work with Kiln and with the TunnelCraft mod.")));
  show(await call("join_list").catch(() => []));
}

// ---- Kiln's own settings -----------------------------------------------------------

async function drawSettings() {
  const a = (S.about = await call("about"));
  if (S.page !== "settings") return;
  const fact = (t, v, b) => h("div", { className: "item" }, h("div", { className: "grow" }, h("b", {}, t), h("p", { className: "copyable" }, v)), b);
  fill($("#main"), h("div", { className: "page", style: { "max-width": "860px" } }, h("h1", {}, "Kiln settings"),
    h("section", { className: "card", style: { "padding-block": "4px" } }, flip("Open Kiln when I sign in to Windows", "It stays in the tray, so schedules and servers set to start with Kiln can run.", a.atLogin, (on, el) => call("set_at_login", { on }).catch((e) => { el.checked = !on; oops(e); }))),
    updateCard(),
    h("section", { className: "list" }, fact("Where everything is kept", a.home, h("button", { className: "btn slim", onclick: () => call("open_link", { which: "home" }).catch(oops) }, icon("folder"), "Open")), fact("Free space there", size(a.freeDisk)), a.javas.length > 0 && fact("Java", a.javas.map((j) => (j.waiting ? `${j.release || j.major} (update goes in when its servers restart)` : j.release || `${j.major}, checking for a newer one`)).join(", ") + ". Kiln keeps it up to date by itself."), fact("This PC's memory", `${gb(Math.round(a.totalMb / 1024) * 1024)}, ${gb(a.freeMb)} free now`), fact("Version", a.version)),
    h("section", { className: "card stack" }, h("h2", {}, "About Kiln"),
      h("p", { className: "soft" }, "Not an official Minecraft product. Not approved by or associated with Mojang or Microsoft. The pictures in Kiln were made for it and contain nothing from the game."),
      h("p", { className: "soft" }, "Kiln does not track you and shows no ads. It goes online to list and download what you ask for, to keep Java safe, to look for its own updates unless you turn that off, and for the links and Discord posts you turn on."),
      h("p", { className: "soft" }, "Kiln is open source under the Apache License 2.0 and is made by Akira-official. Questions and problems: ", h("button", { className: "link", onclick: () => call("open_link", { which: "issues" }).catch(oops) }, "github.com/Akira-official/Kiln"), "."),
      h("p", { className: "soft" }, "Links follow the design of ", h("button", { className: "link", onclick: () => call("open_link", { which: "tunnelcraft" }).catch(oops) }, "TunnelCraft"), " (Apache License 2.0) and travel through Cloudflare. Type is Hanken Grotesk and JetBrains Mono (SIL Open Font License)."))));
}

// ---- keeping up ---------------------------------------------------------------------

export function put(s) {
  if (!s?.id) return;
  const i = S.servers.findIndex((x) => x.id === s.id);
  if (i < 0) S.servers.push(s); else S.servers[i] = s;
  drawRail();
  if (S.page === "home") drawHome();
  else if (S.page === "server" && s.id === S.open) { drawHero(); onServer(s); }
}

listen("server", (e) => put(e.payload));
listen("console", (e) => { if (S.page === "server" && S.tab === "console" && e.payload.id === S.open) addLines(e.payload.lines); });
listen("progress", (e) => onProgress(e.payload));
listen("backups", (e) => { if (S.page === "server" && S.tab === "backups" && e.payload.id === S.open) ui.reload?.(); });
listen("notice", (e) => toast(e.payload.text, true));
listen("quitting", () => fill($("#main"), h("div", { className: "page" }, h("h1", {}, "Saving your worlds"), h("p", { className: "soft" }, "Kiln closes by itself when every server has stopped."))));

$("#w-min").onclick = () => frame().minimize(); $("#w-max").onclick = () => frame().toggleMaximize(); $("#w-close").onclick = async () => { if (!guard.check || (await guard.check())) frame().close(); };
document.addEventListener("contextmenu", (e) => { if (!e.target.closest("input, textarea, .copyable, .lines")) e.preventDefault(); });

async function pc() { const a = await call("about").catch(() => null); if (a) { S.about = a; $("#machine").textContent = `${gb(a.freeMb)} memory free, ${size(a.freeDisk)} disk free`; } }
try {
  const [kinds, servers] = await Promise.all([call("kinds"), call("servers"), pc()]);
  for (const k of kinds) S.kinds[k.id] = k;
  S.servers = servers;
} catch (e) { oops(e); }
setInterval(() => document.hidden || pc(), 15000);
if (S.servers.length === 1) { S.page = "server"; S.open = S.servers[0].id; }
drawRail(); drawMain();
loadUpdate(); loadPeople();
