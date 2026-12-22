// Quick search, the right-click menu of a server, dropping files on the window, and the first-run guide.
import { S, go, isUp, kindOf, now, put, reloadServers, start } from "./app.js";
import { $, ask, busy, call, copy, fill, h, icon, listen, menu, oops, toast, undone } from "./kit.js";
import { look, setLook } from "./look.js";
import { reportProblem } from "./report.js";
import { copyServer, openPlayer } from "./player.js";
import { TABS, here, pickTab } from "./tabs.js";

const lan = (s) => `${S.about.lanIp || "localhost"}:${s.port}`;
export async function backUp(s) { toast(`Backing up ${s.name}…`); await call("backup_now", { id: s.id }); toast(`${s.name} is backed up.`); }
export async function removeServer(s) {
  if (isUp(s)) return oops("Stop the server first.");
  if (!(await ask(`Delete ${s.name}?`, "The server and its world move to the Recycle Bin. Its backups stay.", "Delete"))) return false;
  const token = await call("delete", { id: s.id });
  S.servers = S.servers.filter((x) => x.id !== s.id);
  if (S.open === s.id || S.page === "home") await go("home"); else reloadServers();
  undone(`${s.name} is in the Recycle Bin.`, async () => { await call("bring_back", { token }); await reloadServers(); toast(`${s.name} is back.`); });
  return true;
}
const tab = (s, t) => async () => { if (S.page !== "server" || S.open !== s.id) await go("server", s.id); pickTab(t); };

/** Everything one can do to a server: [words, icon, job, { bad, off }]. */
function acts(s) {
  const up = isUp(s), k = kindOf(s), link = s.tunnel.live?.state === "online" && s.tunnel.live.page;
  return [
    !up && ["Start", "play", () => start(s, h("button"))], ["running", "left"].includes(s.phase) && ["Stop", "stop", () => call("stop", { id: s.id })], s.phase === "running" && ["Restart", "redo", () => call("restart", { id: s.id })],
    ["Back up now", "box", () => backUp(s), { off: ["starting", "stopping", "left"].includes(s.phase) || (up && k.family === "bedrock") }], null,
    link && ["Copy join link", "link", () => copy(link, "Link copied. Anyone who has it can try to join, so share it like a password.")], ["Copy home address", "copy", () => copy(lan(s), "Address copied. It works for anyone on your home network.")], ["Open its folder", "folder", () => call("open_folder", { id: s.id })], ["Make a copy…", "copy", () => copyServer(s), { off: ["starting", "stopping", "left"].includes(s.phase) }],
  ].filter((x) => x !== false && x !== "");
}
export const serverMenu = (e, s) => menu(e, [s.name, S.open !== s.id && ["Open", "next", () => go("server", s.id)], ...acts(s), ["Settings", "gear", tab(s, "settings")], null, ["Delete…", "bin", () => removeServer(s), { bad: true, off: isUp(s) }]]);

// ---- Ctrl+K ---------------------------------------------------------------------------

const settings = (id) => async () => { await go("settings"); setTimeout(() => $(id)?.scrollIntoView({ block: "start", behavior: look.still() ? "auto" : "smooth" }), 60); };
function everything() {
  const out = [], add = (text, pic, job, side = "", more = "", rank = 0) => out.push({ text, pic, job, side, find: `${text} ${side} ${more}`.toLowerCase(), rank });
  const first = now(), all = first ? [first, ...S.servers.filter((s) => s !== first)] : S.servers;
  for (const s of all) {
    const near = s === first ? 3 : 0;
    add(s.name, `pic:${s.id}`, () => go("server", s.id), "Open", "open server go", 4 + near);
    for (const x of acts(s)) if (x && !x[3]?.off) add(`${x[0]}`, x[1], x[2], s.name, { Start: "run launch on", Stop: "off shut", "Back up now": "backup save copy", "Make a copy…": "duplicate clone test" }[x[0]] || "", 2 + near);
    for (const [k, t] of TABS(s)) add(t, { console: "term", players: "people", map: "map", files: "folder", settings: "gear", backups: "box", network: "link" }[k] || "next", tab(s, k), s.name, `${k} open go ${k === "map" ? "world 3d" : ""}`, near);
  }
  for (const s of all) if (kindOf(s).family !== "proxy") for (const p of s.players) add(p, "name", async () => { if (S.page !== "server" || S.open !== s.id) await go("server", s.id); openPlayer(p); }, s.name, "player profile give heal teleport items", 2);
  add("New server", "plus", () => go("make"), "Ctrl N", "create make add", 3);
  for (const [p, i, t, m] of [["home", "home", "All servers", "home"], ["join", "link", "Join with a link", "friend paste"], ["people", "people", "Friends", "roles share"], ["phone", "phone", "Phone control", "mobile remote qr"], ["cloud", "cloud", "Cloud backups", "google drive backup"], ["settings", "gear", "Kiln settings", "options preferences"]]) add(t, i, () => go(p), "", m, 1);
  for (const [t, w] of [["light", "Light theme"], ["dark", "Dark theme"], ["black", "Black theme"], ["system", "Theme that matches Windows"]]) if (look.theme !== t) add(w, "look", () => setLook({ theme: t }), "Look", "mode color colour appearance", -1);
  add("Report a problem", "flag", () => reportProblem(), "", "bug help broken issue github", 1);
  add("Colours, text size and motion", "look", settings("#look"), "Look", "accent appearance font compact theme"); add("Look for updates", "down", settings("#updates"), "", "version new");
  return out;
}
export function openFind() {
  const d = $("#find");
  if (d.open) return;
  const all = everything(), list = h("ul", { role: "listbox", id: "found" });
  let hits = [], at = 0;
  const input = h("input", { type: "text", placeholder: "Search, or type what to do, like: start copper", "aria-label": "Search Kiln", role: "combobox", "aria-expanded": "true", "aria-controls": "found", spellcheck: false, autocomplete: "off", oninput: () => { at = 0; draw(); }, onkeydown: (e) => {
    const step = { ArrowDown: 1, ArrowUp: -1 }[e.key];
    if (step && hits.length) { e.preventDefault(); at = (at + step + hits.length) % hits.length; mark(); } else if (e.key === "Enter") { e.preventDefault(); run(hits[at]); }
  } });
  const run = (x) => { if (!x) return; d.close(); Promise.resolve(x.job()).catch(oops); };
  const mark = () => [...list.children].forEach((li, i) => { li.setAttribute("aria-selected", String(i === at)); if (i === at) { li.scrollIntoView({ block: "nearest" }); input.setAttribute("aria-activedescendant", li.id); } });
  const score = (x, words) => {
    let n = x.rank;
    for (const w of words) { const i = x.find.indexOf(w); if (i < 0) return -1; n += i === 0 ? 14 : x.find[i - 1] === " " ? 9 : 2; if (x.text.toLowerCase().includes(w)) n += 3; }
    return n;
  };
  const say = (q) => { const s = now(), c = q.replace(/^\//, ""); return q.startsWith("/") && c && s?.phase === "running" ? [{ text: `Run "${c}"`, pic: "term", side: s.name, job: () => call("send", { id: s.id, command: c }).then(() => toast(`Sent to ${s.name}.`)) }] : []; };
  const draw = () => {
    const q = input.value.trim().toLowerCase(), words = q.split(/\s+/).filter(Boolean);
    hits = [...say(input.value.trim()), ...all.map((x) => [score(x, words), x]).filter((x) => x[0] >= (words.length ? 1 : 1)).sort((a, b) => b[0] - a[0]).map((x) => x[1])].slice(0, 30);
    fill(list, hits.length ? hits.map((x, i) => h("li", { role: "option", id: "hit" + i, onpointermove: () => { if (at !== i) { at = i; mark(); } }, onclick: () => run(x) }, x.pic.startsWith("pic:") ? $(`.srv img`, $(`#rail li[data-id="${CSS.escape(x.pic.slice(4))}"]`))?.cloneNode() : icon(x.pic), h("span", { className: "cut" }, x.text), x.side && h("small", {}, x.side))) : h("p", { className: "blank" }, "Nothing matches that."));
    mark();
  };
  d.onclick = (e) => { if (e.target === d) d.close(); };
  fill(d, input, list); draw(); d.showModal(); input.focus();
}
document.addEventListener("keydown", (e) => {
  if (!e.ctrlKey || e.altKey || e.shiftKey) return;
  const k = e.key.toLowerCase(), n = +k;
  if (k === "k") { e.preventDefault(); if ($("#find").open) $("#find").close(); else if (!$("#ask").open) openFind(); return; }
  if ($("#ask").open || $("#find").open) return;
  if (k === "n") { e.preventDefault(); go("make"); } else if (k === ",") { e.preventDefault(); go("settings"); } else if (n >= 1 && S.servers[n - 1]) { e.preventDefault(); go("server", S.servers[n - 1].id); }
});

// ---- files dropped on the window ----------------------------------------------------------

/** What would happen if these landed now: [title, hint, job]. */
function landing(all) {
  const s = S.page === "server" && now(), one = all.length === 1 && all[0], paths = all.map((x) => x.path);
  if (s && S.tab === "files") return ["Copy in here", `To ${here(s) || s.name}`, () => call("file_import", { id: s.id, path: here(s), files: paths }).then(() => { toast("Copied in."); pickTab("files"); })];
  if (s) {
    const a = kindOf(s).addons || [], what = (a.find((x) => (all[0].name.endsWith(".phar") ? x.what === "plugin" : S.tab !== "addons" || x.what)) || a[0])?.what;
    if (what && all.every((x) => x.is === "jar")) return [`Add ${all.length === 1 ? all[0].name : all.length + " files"}`, `As ${all.length === 1 ? "a " + what : what + "s"} on ${s.name}`, () => call("addon_files", { id: s.id, what, files: paths }).then(() => { toast(isUp(s) ? "Added. Restart the server to use it." : "Added."); pickTab("addons"); })];
    if (one?.is === "world" && kindOf(s).family === "java") return ["Use this world", `On ${s.name}, in place of the one it has`, async () => {
      if (isUp(now())) return oops("Stop the server first, then drop the world again.");
      if (!(await ask(`Play ${one.name} on ${s.name}?`, "Kiln backs up the world that is there now, so you can go back to it in Backups.", "Use this world", "hot"))) return;
      toast("Bringing the world in…"); await call("world_import", { id: s.id, from: one.path }); toast("The new world is in. Start the server to play it.");
    }];
    return null;
  }
  const make = (wish) => () => { S.wish = wish; go("make"); };
  if (one?.is === "world") return ["Make a server from this world", one.name, make({ kind: "vanilla", world: one.path })];
  if (one?.is === "server") return ["Bring this server into Kiln", one.name, make({ kind: "paper", folder: one.path })];
  if (one?.is === "jar") return ["Make a server from this file", one.name, make({ kind: "custom", jar: one.path })];
  return null;
}
let falling = null;
const lift = () => { falling = null; $("#drop")?.remove(); };
listen("tauri://drag-enter", async (e) => {
  const mine = (falling = {}), all = await call("drop_look", { paths: e.payload.paths }).catch(() => []);
  if (falling !== mine || !all.length || $("dialog[open]")) return;
  mine.land = landing(all); $("#drop")?.remove();
  document.body.append(h("div", { id: "drop" }, h("div", {}, icon(mine.land ? "down" : "close"), h("h2", {}, mine.land ? mine.land[0] : "Kiln can't use that here"), h("p", { className: "soft" }, mine.land ? mine.land[1] : "Drop mods and worlds on a server, or any file in its Files tab."))));
});
listen("tauri://drag-leave", lift);
listen("tauri://drag-drop", async (e) => {
  const land = falling?.land || landing(await call("drop_look", { paths: e.payload.paths }).catch(() => []) || []);
  lift();
  if (land && !$("dialog[open]")) Promise.resolve(land[2]()).catch(oops);
});

// ---- the first server, step by step ----------------------------------------------------------

export function drawGuide(el) {
  const s = now(), mine = localStorage.guide === s?.id;
  el.hidden = !mine;
  if (!mine) return;
  const on = s.phase === "running", met = s.players.length > 0 || localStorage.guideMet === s.id, link = s.tunnel.on;
  if (s.players.length) localStorage.guideMet = s.id;
  const at = !on && !met ? 1 : !met ? 2 : !link ? 3 : 4, key = [s.id, at, s.phase, s.agreed].join();
  if (el.dataset.key === key) return;
  el.dataset.key = key;
  const shut = () => { delete localStorage.guide; el.hidden = true; };
  const step = (n, title, text, ...more) => h("li", { className: n < at ? "done" : n === at ? "next" : "" }, h("b", {}, n < at ? icon("tick") : `${n + 1}.`, title), h("span", {}, text), n === at && more);
  fill(el, h("section", { className: "guide", "aria-label": "Getting started" }, h("div", { className: "row" }, h("h2", { className: "grow" }, at === 4 ? "You're all set" : "Your first server, step by step"), h("button", { className: "btn bare slim", onclick: shut }, at === 4 ? "Done" : "Hide")),
    h("ol", {}, step(0, "Make it", `${s.name} is ready.`),
      step(1, "Start it", s.phase === "starting" ? "Making the world. The first time takes a minute or two." : "The first start makes the world.", !isUp(s) && h("button", { className: "btn hot slim", onclick: (e) => start(s, e.currentTarget) }, icon("play"), "Start")),
      step(2, "Join it yourself", `${kindOf(s).family === "bedrock" ? "In Minecraft: Play, Servers, Add Server." : "In Minecraft: Multiplayer, Direct Connection."} Paste this address.`, h("button", { className: "btn hot slim", onclick: () => copy(`localhost:${s.port}`, "Address copied. Paste it in Minecraft.") }, icon("copy"), `localhost:${s.port}`), h("button", { className: "link small", onclick: () => { localStorage.guideMet = s.id; drawGuide(el); } }, "I'm in")),
      step(3, "Invite friends", kindOf(s).udp ? "The Network tab shows how friends reach it." : "Turn on the internet link, then send it to them.", h("button", { className: "btn hot slim", onclick: () => { pickTab("network"); if (kindOf(s).udp) shut(); } }, icon("people"), "Open Network")))));
}
export const beginGuide = (id) => { if (S.servers.length <= 1) localStorage.guide = id; };
