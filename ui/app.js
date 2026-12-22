import { $, ask, busy, call, copy, enter, fill, flip, frame, gb, glide, h, icon, listen, oops, plural, sheet, size, sortable, toast } from "./kit.js";
import { drawGuide, openFind, serverMenu } from "./acts.js";
import { drawCloud, loadDrive } from "./cloud.js";
import { drawHome as home, homeSide } from "./home.js";
import { drawJoin } from "./join.js";
import { bellCard, look, lookCard, tint } from "./look.js";
import { drawMake, onProgress } from "./make.js";
import { drawDoctor } from "./doctor.js";
import { drawPeople, loadPeople, peopleWaiting } from "./people.js";
import { drawPhone, loadUpdate, showUpdate, updateCard, updateWaiting } from "./extras.js";
import { addLines } from "./console.js";
import { reportProblem } from "./report.js";
import { TABS, drawTab, onServer } from "./tabs.js";

export const S = { servers: [], kinds: {}, about: {}, page: "home", open: null, tab: "console", graph: {}, span: 300 };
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
S.thumb = (s) => cover(s, true).src;
export const forgetCover = (id) => delete own[id];

// ---- side ------------------------------------------------------------------

export const state = (s) => h("span", { className: "state " + s.phase }, h("i", { className: "dot" }), s.phase === "running" && s.players.length ? `${plural(s.players.length, "player")} on` : WORDS[s.phase]);

let railAt = "";
/** Remember the order the servers were dragged into. */
const reorder = (kids) => { const ids = kids[0] instanceof Element ? kids.map((k) => k.dataset.id) : kids; S.servers.sort((a, b) => ids.indexOf(a.id) - ids.indexOf(b.id)); drawRail(); if (S.page === "home") drawHome(); call("order_set", { ids }).catch(oops); };
const hold = (on) => { S.hold = on; if (!on && S.missed) { S.missed = false; drawRail(); if (S.page === "home") drawHome(); } };

export function drawRail() {
  if (S.hold) return void (S.missed = true);
  const nav = (page, ic, text) => h("button", { className: "nav", "aria-current": String(S.page === page), onclick: () => go(page) }, icon(ic), text);
  const top = $("#rail ul")?.scrollTop;
  fill($("#rail"),
    h("button", { className: "btn hot", onclick: () => go("make") }, icon("plus"), "New server"),
    h("button", { className: "seek", onclick: openFind }, icon("find"), "Search", h("kbd", {}, "Ctrl K")),
    nav("home", "home", "All servers"), nav("join", "link", "Join with a link"), nav("people", "people", peopleWaiting() ? `Friends (${peopleWaiting()} waiting)` : "Friends"), nav("phone", "phone", "Phone control"), nav("cloud", "cloud", "Cloud backups"),
    h("h2", {}, "Your servers"),
    S.servers.length ? sortable(h("ul", {}, S.servers.map((s) => h("li", { "data-id": s.id, oncontextmenu: (e) => serverMenu(e, s) }, h("button", { className: `srv ${s.phase} ${isUp(s) ? "" : "off"}`, "aria-current": String(S.page === "server" && s.id === S.open), onclick: () => go("server", s.id) },
      cover(s, true, { className: "thumb" }), h("span", { className: "grow" }, h("b", { className: "cut" }, s.name), h("small", {}, h("i", { className: "dot" }), s.phase === "running" && s.players.length ? `${plural(s.players.length, "player")} on` : WORDS[s.phase])))))), hold, reorder) : h("ul", {}, h("li", { className: "small soft", style: { padding: "4px 10px" } }, "Nothing here yet.")),
    updateWaiting() && h("button", { className: "nav news", onclick: showUpdate }, icon("down"), h("span", { className: "grow cut" }, S.update.state === "downloading" ? `Updating, ${S.update.percent}%` : `Update to ${S.update.version}`)),
    nav("settings", "gear", "Kiln settings"));
  if (top) $("#rail ul").scrollTop = top;
  const at = S.page + S.open, el = $("#rail [aria-current=true]");
  if (at === railAt) el?.prepend(h("i", { className: "glider" })); else glide(el, "rail");
  railAt = at;
}

/** Set by a page that holds unsaved work; asks before leaving it. */
export const guard = { check: null };
export async function go(page, id) {
  if (guard.check && !(await guard.check())) return;
  guard.check = null;
  if (id && id !== S.open) S.tab = "console";
  const was = S.page, wasId = S.open, main = $("#main");
  const change = () => { S.page = page; S.open = id || null; drawRail(); return drawMain(); };
  const opens = page === "server" && was === "home", shuts = page === "home" && was === "server";
  if ((opens || shuts) && document.startViewTransition && !look.still()) {
    // A card grows into its server, and shrinks back into its place.
    const tile = (id) => $(`.tile[data-id="${CSS.escape(id)}"] .pict`), from = opens ? tile(id) : ui.pict;
    let to;
    if (from) from.style.viewTransitionName = "pict";
    const t = document.startViewTransition(async () => {
      if (from) from.style.viewTransitionName = "";
      await change();
      to = opens ? ui.pict : tile(wasId);
      if (to) { to.style.viewTransitionName = "pict"; await Promise.race([to.decode().catch(() => {}), new Promise((r) => setTimeout(r, 80))]); }
    });
    t.ready.catch(() => {}); t.finished.catch(() => {}).finally(() => { if (to) to.style.viewTransitionName = ""; });
    return t.updateCallbackDone.catch(() => {});
  }
  const order = ["home", "join", "people", "phone", "cloud", "make", "server", "settings"], way = order.indexOf(page) < order.indexOf(was) ? -1 : 1;
  await change();
  if (was !== page || wasId !== S.open) enter(main.firstElementChild, 0, 16 * way);
}
export function drawMain() {
  clearInterval(S.timer);
  if (S.page === "server" && !now()) S.page = "home";
  $("#main").scrollTop = 0;
  return { home: drawHome, make: drawMake, join: drawJoin, phone: drawPhone, people: drawPeople, cloud: drawCloud, settings: drawSettings, server: drawServer }[S.page]();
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

function drawHome() { if (S.hold) S.missed = true; else home(hold, reorder); }

// ---- one server --------------------------------------------------------------

export const ui = {};
function drawServer() {
  const s = now(), tabs = TABS(s);
  if (!tabs.some((t) => t[0] === S.tab)) S.tab = "console";
  ui.pict = cover(s, false, { className: isUp(s) ? "" : "off" });
  ui.sign = h("div", { className: "row", style: { flex: 1, "justify-content": "space-between", "align-items": "end" } });
  ui.hero = h("section", { className: "hero" }, ui.pict, ui.sign);
  ui.body = h("div", { role: "tabpanel", style: { "min-height": 0 } }); ui.doc = h("div", { role: "status", hidden: true }); ui.guide = h("div", { hidden: true });
  const pick = async (b, k) => {
    if (guard.check && !(await guard.check())) return;
    const way = Math.sign([...bar.children].indexOf(b) - [...bar.children].findIndex((x) => x.getAttribute("aria-selected") === "true"));
    guard.check = null; S.tab = k; glide(b, bar);
    for (const x of bar.children) { x.setAttribute("aria-selected", String(x === b)); x.tabIndex = x === b ? 0 : -1; }
    b.scrollIntoView({ inline: "nearest", block: "nearest" });
    show(); if (way) enter(ui.body, 22 * way, 0);
  };
  const bar = h("div", { className: "tabs", role: "tablist", onkeydown: (e) => {
    const step = { ArrowRight: 1, ArrowLeft: -1 }[e.key];
    if (!step) return;
    const all = [...bar.children], next = all[(all.indexOf(document.activeElement) + step + all.length) % all.length];
    next.focus(); next.click();
  } }, tabs.map(([k, t]) => h("button", { role: "tab", "aria-selected": String(k === S.tab), tabIndex: k === S.tab ? 0 : -1, onclick: (e) => { if (e.isTrusted) S.who = null; pick(e.currentTarget, k); } }, t)));
  const box = h("div", { className: "server" }, ui.hero, bar, ui.doc, ui.guide, ui.body);
  tint(box, ui.pict, s.cover === "own" ? "own" : ui.pict.getAttribute("src"));
  ui.hero.oncontextmenu = (e) => serverMenu(e, now());
  const show = () => { box.classList.toggle("fit", ["console", "files", "map"].includes(S.tab)); $("#main").scrollTop = 0; drawTab(); };
  fill($("#main"), box); $("[aria-selected=true]", bar).prepend(h("i", { className: "glider" }));
  drawHero(); show(); measure();
  S.timer = setInterval(measure, 2000);
}

export function drawHero() {
  const s = now(), k = kindOf(s);
  drawDoctor(ui.doc); drawGuide(ui.guide);
  ui.pict.classList.toggle("off", !isUp(s));
  const old = $("h1", ui.sign);
  fill(ui.sign,
    h("div", { className: "grow" }, old && old.textContent === s.name ? old : h("h1", {}, s.name), h("div", { className: "meta" }, state(s), h("span", {}, `${k.name}${["latest", "custom"].includes(s.version) ? "" : " " + s.version}`), s.pack && h("span", { className: "cut" }, s.pack), s.copyOf && h("span", { className: "cut" }, `Copy of ${S.servers.find((x) => x.id === s.copyOf)?.name || "a server"}`), s.earlyBuild && h("span", { title: "The makers call this build unfinished. Keep backups." }, "Early build"))),
    h("div", { className: "row" }, ["starting", "stopping", "left"].includes(s.phase) && h("button", { className: "btn bare", onclick: async () => {
      if (await ask("Force it to stop?", "Use this only if the server has frozen. Anything since the last save is lost.", "Force stop")) call("kill", { id: s.id }).catch(oops);
    } }, "Force stop"),
    s.phase === "running" && h("button", { className: "btn big", onclick: (e) => busy(e.currentTarget, null, () => call("restart", { id: s.id })) }, icon("redo"), "Restart"), powerButton(s)));
}

export async function measure() {
  const s = now();
  if (!s || document.hidden) return;
  if (s.phase === "left") { const f = (await call("servers").catch(() => [])).find((x) => x.id === s.id); if (f && f.phase !== "left") put(f); return; }
  if (S.tab !== "console") return;
  const g = await call("graph", { id: s.id, secs: S.span }).catch(() => null);
  if (now()?.id === s.id) ui.gauges?.(g?.at(-1) || null, g || []);
}

// ---- Kiln's own settings -----------------------------------------------------------

async function drawSettings() {
  const a = (S.about = await call("about"));
  if (S.page !== "settings") return;
  const fact = (t, v, b) => h("div", { className: "item" }, h("div", { className: "grow" }, h("b", {}, t), h("p", { className: "copyable" }, v)), b);
  const part = (id, title, ...kids) => h("section", { className: "part", id: "set-" + id }, title && h("h2", {}, title), kids);
  const PARTS = [["general", "General", "gear"], ["look", "Look and feel", "look"], ["bell", "Notifications", "bell"], ["updates", "Updates", "down"], ["keys", "Shortcuts", "term"], ["pc", "Storage and Java", "folder"], ["about", "About", "file"]];
  const keys = [["Ctrl K", "Search everything"], ["Ctrl N", "New server"], ["Ctrl 1 to 9", "Open a server from the side"], ["Ctrl ,", "These settings"], ["Ctrl Z", "Undo the last delete"], ["/", "In search: send a command to the open server"]];
  const side = h("nav", { className: "jump", "aria-label": "Settings" }, PARTS.map(([id, t, i], n) => h("button", { className: "nav", "aria-current": String(!n), onclick: (e) => { mark(e.currentTarget); $("#set-" + id).scrollIntoView({ block: "start", behavior: look.still() ? "auto" : "smooth" }); } }, icon(i), t)));
  const mark = (b) => { if (b.getAttribute("aria-current") === "true") return; for (const x of side.children) x.setAttribute("aria-current", String(x === b)); glide(b, side); };
  fill($("#main"), h("div", { className: "page wide" }, h("h1", {}, "Settings"), h("div", { className: "setup" }, side, h("div", { className: "stack roomy" },
    part("general", null, h("section", { className: "card", style: { "padding-block": "4px" } }, flip("Open Kiln when I sign in to Windows", "It stays in the tray, so schedules and servers set to start with Kiln can run.", a.atLogin, (on, el) => call("set_at_login", { on }).catch((e) => { el.checked = !on; oops(e); })))),
    part("look", null, lookCard()), part("bell", null, bellCard()), part("updates", null, updateCard()),
    part("keys", null, h("section", { className: "card stack" }, h("h2", {}, "Shortcuts"), h("dl", { className: "keys" }, keys.map(([k, t]) => h("div", {}, h("dt", {}, t), h("dd", {}, k)))))),
    part("pc", "Storage and Java", h("section", { className: "list" }, fact("Where everything is kept", a.home, h("button", { className: "btn slim", onclick: () => call("open_link", { which: "home" }).catch(oops) }, icon("folder"), "Open")), fact("Free space there", size(a.freeDisk)), a.javas.length > 0 && fact("Java", a.javas.map((j) => (j.waiting ? `${j.release || j.major} (update goes in when its servers restart)` : j.release || `${j.major}, checking for a newer one`)).join(", ") + ". Kiln keeps it up to date by itself."), fact("This PC's memory", `${gb(Math.round(a.totalMb / 1024) * 1024)}, ${gb(a.freeMb)} free now`), fact("Version", a.version))),
    part("about", null, h("section", { className: "card stack" }, h("h2", {}, "About Kiln"),
      h("p", { className: "soft" }, "Not an official Minecraft product. Not approved by or associated with Mojang or Microsoft. The pictures in Kiln were made for it, some of them with AI, and contain nothing from the game."),
      h("p", { className: "soft" }, "Kiln does not track you and shows no ads. It goes online to list and download what you ask for, to keep Java safe, to look for its own updates unless you turn that off, and for the links, Discord posts and Google Drive backups you turn on."),
      h("p", { className: "soft" }, "Kiln is open source under the Apache License 2.0 and is made by Akira-official: ", h("button", { className: "link", onclick: () => call("open_link", { which: "issues" }).catch(oops) }, "github.com/Akira-official/Kiln"), "."),
      h("div", { className: "row" }, h("button", { className: "btn", onclick: () => reportProblem("") }, icon("flag"), "Report a problem")),
      h("p", { className: "soft" }, "Links follow the design of ", h("button", { className: "link", onclick: () => call("open_link", { which: "tunnelcraft" }).catch(oops) }, "TunnelCraft"), " (Apache License 2.0) and travel through Cloudflare. Type is Hanken Grotesk and JetBrains Mono (SIL Open Font License).")))))));
  $("[aria-current=true]", side).prepend(h("i", { className: "glider" }));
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
/** Read the whole list again, after a server came back or arrived. */
export async function reloadServers() { S.servers = await call("servers"); drawRail(); if (S.page === "home") drawHome(); }

listen("server", (e) => put(e.payload));
listen("open", (e) => S.servers.some((s) => s.id === e.payload) && go("server", e.payload));
listen("console", (e) => { if (S.page === "server" && S.tab === "console" && e.payload.id === S.open) addLines(e.payload.lines); });
listen("progress", (e) => onProgress(e.payload));
listen("backups", (e) => { if (S.page === "server" && S.tab === "backups" && e.payload.id === S.open) ui.reload?.(); });
listen("notice", (e) => toast(e.payload.text, true));
listen("quitting", () => fill($("#main"), h("div", { className: "page" }, h("h1", {}, "Saving your worlds"), h("p", { className: "soft" }, "Kiln closes by itself when every server has stopped."))));

$("#w-min").onclick = () => frame().minimize(); $("#w-max").onclick = () => frame().toggleMaximize(); $("#w-close").onclick = async () => { if (!guard.check || (await guard.check())) frame().close(); };
document.addEventListener("contextmenu", (e) => { if (!e.target.closest("input, textarea, .copyable, .lines")) e.preventDefault(); });

async function pc() { const a = await call("about").catch(() => null); if (a) { S.about = a; $("#machine").textContent = `${gb(a.freeMb)} memory free, ${size(a.freeDisk)} disk free`; homeSide(); } }
try {
  const [kinds, servers] = await Promise.all([call("kinds"), call("servers"), pc()]);
  for (const k of kinds) S.kinds[k.id] = k;
  S.servers = servers;
} catch (e) { oops(e); }
setInterval(() => document.hidden || pc(), 15000);
drawRail(); drawMain();
loadUpdate(); loadPeople().then(() => S.page === "home" && drawHome()); loadDrive().then(homeSide);
