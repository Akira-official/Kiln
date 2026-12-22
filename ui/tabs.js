// What is inside each tab of a server's page.
import { COVERS, S, cover, drawHero, drawMain, forgetCover, go, guard, isUp, kindOf, now, put, start, ui } from "./app.js";
import { packCard } from "./people.js";
import { $, ask, busy, call, choose, copy, fill, flip, gb, h, icon, memorySlider, oops, plural, prompt, sheet, size, toast, when } from "./kit.js";
import { linkState, ownAddress } from "./extras.js";
import { block, follow, picture2, versionPicker } from "./make.js";

export const TABS = (s) => {
  const k = kindOf(s), a = k.addons || [];
  return [["console", "Console"], ["players", "Players"], a.length && ["addons", a.length > 1 ? "Plugins and mods" : a[0].what === "mod" ? "Mods" : "Plugins"], ["files", "Files"], k.props && ["game", "Game"], ["network", "Network"], ["tasks", "Schedules"], ["discord", "Discord"], ["backups", "Backups"], ["settings", "Settings"]].filter(Boolean);
};
const DRAW = { console: tabConsole, players: tabPlayers, addons: tabAddons, files: tabFiles, game: tabGame, network: tabNetwork, tasks: tabTasks, discord: tabDiscord, backups: tabBackups, settings: tabSettings };
export function drawTab() { ui.gauges = ui.reload = ui.update = null; ui.body.className = ""; ui.body.style.height = ""; DRAW[S.tab](); }
/** The server changed: refresh only what shows it, never what is being typed. */
export function onServer(s) { ui.update?.(s); }
const still = (id, tab) => S.page === "server" && S.open === id && S.tab === tab;
const page = (...kids) => fill(ui.body, h("div", { className: "page" }, kids));
const head = (title, text, ...right) => h("div", { className: "head" }, h("div", {}, h("h2", {}, title), text && h("p", {}, text)), right);
const save = (s, to, said = "Saved.") => call("change", { id: s.id, to }).then((x) => { put(x); if (said) toast(said); return x; });
const later = () => isUp(now()) && toast("Restart the server for this to work.");

// ---- console ------------------------------------------------------------------

function lineEl(t) {
  const c = t.startsWith("> ") ? "you" : /\b(ERROR|FATAL|SEVERE)\b|^\s+at |Exception/.test(t) ? "err" : /\bWARN(ING)?\b/.test(t) ? "warn" : "";
  const m = !c && t.match(/^(\[?[^\]]*\](?: \[[^\]]*\])*:? )(.*)$/s), q = ui.filter?.value.toLowerCase();
  return h("div", { className: c + (q && !t.toLowerCase().includes(q) ? " no" : "") }, m ? [h("i", {}, m[1]), m[2]] : t);
}
export function addLines(lines) {
  const box = ui.lines, low = box.scrollHeight - box.scrollTop - box.clientHeight < 40;
  $(".blank", box)?.remove();
  box.append(...lines.map(lineEl));
  while (box.childElementCount > 1500) box.firstChild.remove();
  if (low) box.scrollTop = box.scrollHeight;
}

async function tabConsole() {
  const s = now(), k = kindOf(s), past = [];
  let at = 0;
  ui.lines = h("div", { className: "lines", tabIndex: 0, role: "log", "aria-label": "Server messages" });
  ui.filter = h("input", { type: "search", placeholder: "Filter messages", "aria-label": "Filter messages", oninput: () => { const q = ui.filter.value.toLowerCase(); for (const l of ui.lines.children) l.classList.toggle("no", !!q && !l.textContent.toLowerCase().includes(q)); ui.lines.scrollTop = ui.lines.scrollHeight; } });
  const input = h("input", { type: "text", spellcheck: false, autocomplete: "off", "aria-label": "Command", onkeydown: (e) => {
    if (!["ArrowUp", "ArrowDown"].includes(e.key)) return;
    e.preventDefault();
    at = Math.max(0, Math.min(past.length, at + (e.key === "ArrowUp" ? -1 : 1)));
    input.value = past[at] || "";
  } });
  const send = (c) => call("send", { id: s.id, command: c }).then(() => addLines(["> " + c]), oops);
  const quick = k.family === "java" && !k.own ? [["Make it day", "time set day"], ["Stop the rain", "weather clear"], ["Save now", "save-all"]] : [];
  const cmd = h("form", { className: "cmd", onsubmit: (e) => { e.preventDefault(); const c = input.value.trim(); if (!c) return; past.push(c); at = past.length; input.value = ""; send(c); } }, input, h("button", { className: "btn hot" }, "Send"));
  const tools = h("div", { className: "tools" }, ui.filter, h("span", { className: "grow" }), quick.map(([t, c]) => h("button", { className: "btn bare slim quick", onclick: () => send(c) }, t)),
    h("button", { className: "btn bare slim", title: "Copy all messages", "aria-label": "Copy all messages", onclick: () => copy([...ui.lines.children].map((l) => l.textContent).join("\n"), "Messages copied.") }, icon("copy")));
  const side = h("aside", { className: "info", "aria-label": "At a glance" });
  ui.body.style.height = "100%";
  fill(ui.body, h("div", { className: "con" }, h("div", { className: "term" }, tools, ui.lines, cmd), side));

  const addr = h("section"), web = h("section"), mem = h("section"), cpu = h("section"), who = h("section"), up = h("section");
  fill(side, addr, web, mem, cpu, who, up);
  ui.gauges = (v, g) => {
    const one = (box, name, text, get, max) => fill(box, h("div", { className: "gauge" }, h("h3", {}, name), h("b", {}, text)), spark(g.map(get), max));
    one(mem, "Memory", v ? `${gb(v.memoryMb)} of ${gb(now().memoryMb)}` : "Off", (x) => x.memoryMb, now().memoryMb * 1.15);
    one(cpu, "Processor", v ? (v.cpu == null ? "…" : v.cpu + "%") : "Off", (x) => x.cpu || 0, 100);
    const t = Math.max(0, Date.now() / 1000 - now().since) | 0, on = now().phase === "running";
    fill(up, on && [h("h3", {}, "Running for"), h("b", {}, t < 3600 ? plural(Math.max(1, (t / 60) | 0), "minute") : `${(t / 3600) | 0} h ${((t % 3600) / 60) | 0} min`)]);
    up.hidden = !on;
  };
  ui.update = (s) => {
    const on = s.phase === "running";
    for (const el of cmd.elements) el.disabled = !isUp(s) || s.phase === "left";
    for (const b of tools.querySelectorAll(".quick")) b.disabled = !on;
    input.placeholder = s.phase === "left" ? "Kiln closed unexpectedly. Stop and start the server to use its console" : isUp(s) ? (k.family === "java" ? "Type a command, like: give Steve bread 5" : "Type a command") : "Commands work while the server is on";
    const a = lan(s);
    fill(addr, h("h3", {}, "Address on your network"), h("div", { className: "addr" }, h("span", { className: "copyable cut" }, a), copyBtn(a, "Address copied. It works for anyone on your home network.")));
    web.hidden = k.udp;
    fill(web, h("h3", {}, "Internet link"), linkLine(s));
    fill(who, h("h3", {}, "Players"), h("b", {}, k.props ? `${s.players.length} of ${s.maxPlayers}` : s.players.length), s.players.length > 0 && h("p", { className: "small soft" }, s.players.slice(0, 12).join(", ") + (s.players.length > 12 ? "…" : "")));
  };
  ui.update(s); ui.gauges(null, []);
  const old = await call("log", { id: s.id }).catch(() => []);
  if (!still(s.id, "console")) return;
  ui.lines.replaceChildren();
  if (old.length) addLines(old); else fill(ui.lines, h("div", { className: "blank" }, "What your server says shows up here once it starts."));
  ui.lines.scrollTop = ui.lines.scrollHeight;
}
function spark(v, max) {
  const ns = "http://www.w3.org/2000/svg", s = document.createElementNS(ns, "svg"), n = 60;
  s.setAttribute("viewBox", "0 0 240 44"); s.setAttribute("class", "spark"); s.setAttribute("preserveAspectRatio", "none"); s.setAttribute("aria-hidden", "true");
  if (v.length > 1) {
    const pts = v.map((y, i) => `${(240 - ((v.length - 1 - i) * 240) / (n - 1)).toFixed(1)},${(43 - Math.min(1, y / max) * 40).toFixed(1)}`);
    for (const [d, a] of [[`M${pts[0].split(",")[0]},44L${pts.join("L")}L240,44Z`, { fill: "rgb(232 120 58 / .16)" }], ["M" + pts.join("L"), { fill: "none", stroke: "#e8783a", "stroke-width": 1.6, "vector-effect": "non-scaling-stroke" }]]) {
      const p = document.createElementNS(ns, "path"); p.setAttribute("d", d); for (const [k, x] of Object.entries(a)) p.setAttribute(k, x); s.append(p);
    }
  }
  return s;
}
const lan = (s) => `${S.about.lanIp || "localhost"}:${s.port}`;
const copyBtn = (text, said) => h("button", { className: "btn sq", "aria-label": "Copy", title: "Copy", onclick: () => copy(text, said) }, icon("copy"));
const SAID = "Link copied. Anyone who has it can try to join, so share it like a password.";
function linkLine(s) {
  const t = s.tunnel, l = t.live;
  if (!t.on) return [h("span", { className: "small soft" }, "Off. Only your home network can join."), h("button", { className: "btn slim", style: { "justify-self": "start", "margin-top": "4px" }, onclick: () => pickTab("network") }, "Set up")];
  if (!l) return h("span", { className: "small soft" }, "Opens when the server starts.");
  if (l.state === "online") return h("div", { className: "addr" }, h("span", { className: "cut copyable" }, l.page), copyBtn(l.page, SAID));
  return h("span", { className: "small", style: { color: "var(--warn)" } }, linkState(l));
}
export const pickTab = (k) => { const i = TABS(now()).findIndex((t) => t[0] === k); $(".tabs").children[i]?.click(); };

// ---- players ------------------------------------------------------------------

function tabPlayers() {
  const s = now(), k = kindOf(s), bedrock = s.kind.startsWith("bedrock"), box = h("div", { className: "stack", style: { gap: "22px" } });
  page(box);
  const guests = bedrock ? "allowlist" : "whitelist", q = (n) => (n.includes(" ") ? `"${n}"` : n);
  const send = (c, done) => call("send", { id: s.id, command: c }).then(() => { toast(done); setTimeout(() => still(s.id, "players") && lists(), 700); }, oops);
  if (k.family === "proxy") {
    ui.update = (s) => fill(box, head(s.players.length ? `${plural(s.players.length, "player")} on the network` : "Nobody is on the network", "Players are managed on the servers behind it."), s.players.length > 0 && h("div", { className: "list" }, s.players.map((p) => h("div", { className: "item" }, picture2(null, p), h("b", {}, p)))));
    return ui.update(s);
  }
  const online = h("div", { className: "stack" }), known = h("div", { className: "form", style: { "align-items": "start" } });
  const name = h("input", { type: "text", placeholder: "Player name", "aria-label": "Player name", maxLength: 32, spellcheck: false });
  const byName = (cmd, done) => () => { const n = name.value.trim(); if (!(k.family === "bedrock" ? /^[\w .'-]{1,32}$/ : /^\.?\w{1,16}$/).test(n)) return oops("Type a player's exact name first."); send(`${cmd} ${q(n)}`, done(n)); name.value = ""; };
  const act = h("fieldset", { style: { border: 0, padding: 0, margin: 0 }, className: "row" }, h("div", { style: { width: "240px" } }, name), h("button", { className: "btn", onclick: byName(guests + " add", (n) => `${n} is on the guest list.`) }, "Add to guest list"), h("button", { className: "btn", onclick: byName("op", (n) => `${n} can use commands.`) }, "Make operator"), !bedrock && h("button", { className: "btn", onclick: byName("ban", (n) => `${n} is banned.`) }, "Ban"));
  fill(box, online, h("section", { className: "card stack" }, h("div", {}, h("h3", {}, "Someone who isn't on right now"), h("p", { className: "hint" }, "Type their name, then choose. The server has to be running.")), act), known);
  async function lists() {
    const l = await call("player_lists", { id: s.id }).catch(() => null);
    if (!l || !still(s.id, "players")) return;
    const on = now().phase === "running";
    const col = (title, names, none, undo, word) => h("section", {}, h("h3", { style: { "margin-bottom": "8px" } }, title), h("div", { className: "list" }, names.length ? names.map((n) => h("div", { className: "item", style: { "padding-block": "7px" } }, h("span", { className: "grow cut" }, n), h("button", { className: "btn bare slim", disabled: !on, onclick: () => send(`${undo} ${q(n)}`, `${n}: done.`) }, word))) : h("p", { className: "small soft", style: { padding: "13px 16px" } }, none)));
    fill(known, col("Guest list", l.guests, "Empty. It only counts when Guest list only is on in Game.", guests + " remove", "Take off"), !bedrock && col("Operators", l.ops, "Nobody. Operators can use every command.", "deop", "Remove"), !bedrock && col("Banned", l.banned, "Nobody.", "pardon", "Unban"));
  }
  ui.update = (s) => {
    const on = s.phase === "running";
    act.disabled = !on;
    fill(online, head(on ? (s.players.length ? `${s.players.length} of ${s.maxPlayers} players on` : "Nobody is on yet") : "The server is off", on ? (s.players.length ? null : "Share the address or link in Network to invite someone.") : "Start it to let people in and manage them."),
      s.players.length > 0 && h("div", { className: "list" }, s.players.map((p) => h("div", { className: "item" }, picture2(null, p), h("b", { className: "grow cut" }, p),
        h("button", { className: "btn slim", onclick: () => send(`op ${q(p)}`, `${p} can use commands.`) }, "Make operator"), h("button", { className: "btn slim", onclick: () => send(`kick ${q(p)}`, `${p} was sent out. They can come back.`) }, "Kick"),
        !bedrock && h("button", { className: "btn slim bad", onclick: async () => { if (await ask(`Ban ${p}?`, "They are sent out and cannot come back until you unban them.", "Ban")) send(`ban ${q(p)}`, `${p} is banned.`); } }, "Ban")))));
    lists();
  };
  ui.update(s);
}

// ---- plugins and mods -----------------------------------------------------------

const picked = {}, asked = {};
async function tabAddons() {
  const s = now(), all = kindOf(s).addons, a = all.find((x) => x.what === picked[s.id]) || all[0], what = a.what, args = { id: s.id, what };
  const mine = h("div", { className: "list" }), found = h("div", { className: "two" });
  let have = new Set(), turn = 0, wait;
  const refresh = async () => {
    const list = await call("addon_list", args).catch((e) => (oops(e), []));
    if (!still(s.id, "addons")) return;
    have = new Set(list.map((x) => x.project).filter(Boolean));
    fill(mine, list.length ? list.map((x) => h("div", { className: "item" }, picture2(x.icon, x.title), h("div", { className: "grow" }, h("b", { className: "cut" }, x.title), h("p", { className: "cut" }, x.on ? x.file : "Off")),
      h("input", { type: "checkbox", className: "switch", checked: x.on, "aria-label": `Use ${x.title}`, onchange: async () => { await call("addon_toggle", { ...args, file: x.file }).then(later, oops); refresh(); } }),
      h("button", { className: "btn sq bare", "aria-label": `Remove ${x.title}`, title: "Move to the Recycle Bin", onclick: async (e) => { await busy(e.currentTarget, null, () => call("addon_remove", { ...args, file: x.file }).then(later)); refresh(); } }, icon("bin")))) : h("p", { className: "blank" }, a.search ? `No ${what}s yet. Add one below and Kiln picks the version that fits.` : `No ${what}s yet. Add files you downloaded.`));
  };
  const search = async () => {
    const me = ++turn, q = asked[s.id + what] || "";
    fill(found, h("p", { className: "soft" }, "Looking on Modrinth…"));
    try {
      const hits = await call("addon_search", { ...args, query: q });
      if (me !== turn) return;
      fill(found, hits.length ? hits.map((x) => h("div", { className: "item" }, picture2(x.icon, x.title), h("div", { className: "grow" }, h("b", { className: "cut" }, x.title), h("p", {}, x.about)),
        have.has(x.project) ? h("span", { className: "small soft" }, "Added") : h("button", { className: "btn slim", "aria-label": `Add ${x.title}`, onclick: async (e) => {
          const b = e.currentTarget, got = await busy(b, "Adding…", () => call("addon_install", { ...args, project: x.project }));
          if (!got) return;
          toast(`Added ${got.join(", ")}.`); later(); b.replaceWith(h("span", { className: "small soft" }, "Added")); refresh();
        } }, "Add"))) : h("p", { className: "soft" }, `Nothing for ${s.game ? "Minecraft " + s.game : kindOf(s).name} matches that. Try fewer words.`));
    } catch (e) { if (me === turn) fill(found, h("p", { className: "soft" }, String(e))); }
  };
  page(all.length > 1 && h("div", { className: "seg", style: { "justify-self": "start" } }, all.map((x) => h("button", { "aria-pressed": String(x === a), onclick: () => { picked[s.id] = x.what; tabAddons(); } }, x.what === "mod" ? "Mods" : "Plugins"))),
    head(`Your ${what}s`, null, h("button", { className: "btn", onclick: async () => { const files = await call("pick", { what: "addons" }).catch((e) => (oops(e), [])); if (files.length) call("addon_files", { ...args, files }).then(() => { toast("Added."); later(); refresh(); }, oops); } }, icon("plus"), "Add files")), mine,
    a.search && [head(`Find more ${what}s`, null, h("input", { type: "search", placeholder: "Search by name or idea", "aria-label": `Search ${what}s`, value: asked[s.id + what] || "", style: { "max-width": "300px" }, oninput: (e) => { asked[s.id + what] = e.target.value; clearTimeout(wait); wait = setTimeout(search, 350); } })), found]);
  await refresh(); if (a.search) search();
}

// ---- files ---------------------------------------------------------------------

const where = {};
async function tabFiles() {
  const s = now(), at = where[s.id] || "", join = (n) => (at ? at + "/" : "") + n, open = (p) => { where[s.id] = p; tabFiles(); };
  let list;
  try { list = await call("files_list", { id: s.id, path: at }); } catch (e) { if (at) return open(at.split("/").slice(0, -1).join("/")); return oops(e); }
  if (!still(s.id, "files")) return;
  const act = (name, args, said) => call(name, { id: s.id, ...args }).then(() => { if (said) toast(said); tabFiles(); }, oops);
  const make = async (folder) => { const n = await prompt(folder ? "New folder" : "New file", "Name", "", "Create"); if (n) act("file_make", { path: join(n), folder }); };
  const parts = at ? at.split("/") : [];
  ui.body.style.height = "";
  page(h("div", { className: "head" }, h("nav", { className: "crumbs", "aria-label": "Folder" }, h("button", { onclick: () => open("") }, s.name), parts.map((p, i) => [h("span", { className: "soft" }, "/"), h("button", { onclick: () => open(parts.slice(0, i + 1).join("/")) }, p)])),
    h("div", { className: "row" }, h("button", { className: "btn slim", onclick: () => make(false) }, icon("file"), "New file"), h("button", { className: "btn slim", onclick: () => make(true) }, icon("folder"), "New folder"),
      h("button", { className: "btn slim", onclick: async () => { const files = await call("pick", { what: "files" }).catch((e) => (oops(e), [])); if (files.length) act("file_import", { path: at, files }, "Copied in."); } }, icon("up"), "Add files"), h("button", { className: "btn slim", onclick: () => call("open_folder", { id: s.id }).catch(oops) }, "Open in Explorer"))),
    h("div", { className: "list" }, list.length ? h("table", { className: "files" }, h("tbody", {}, list.map((f) => h("tr", {}, h("td", {}, h("button", { className: "open", onclick: () => (f.dir ? open(join(f.name)) : editFile(s, join(f.name))) }, h("span", { className: f.dir ? "dir" : "", style: { display: "flex" } }, icon(f.dir ? "folder" : "file")), h("span", { className: "cut" }, f.name))),
      h("td", {}, f.dir ? "" : size(f.size)), h("td", {}, f.at ? when(f.at) : ""), h("td", {}, h("span", { style: { display: "inline-flex", gap: "2px" } },
        /\.zip$/i.test(f.name) && h("button", { className: "btn bare sq", title: "Unpack", "aria-label": `Unpack ${f.name}`, onclick: () => act("file_extract", { path: join(f.name) }, "Unpacked.") }, icon("box")),
        h("button", { className: "btn bare sq", title: "Rename", "aria-label": `Rename ${f.name}`, onclick: async () => { const n = await prompt("Rename", "New name", f.name, "Rename"); if (n && n !== f.name) act("file_rename", { from: join(f.name), to: join(n) }); } }, icon("pen")),
        h("button", { className: "btn bare sq", title: "Move to the Recycle Bin", "aria-label": `Delete ${f.name}`, onclick: async () => { if (await ask(`Delete ${f.name}?`, "It moves to the Recycle Bin.", "Delete")) act("file_delete", { path: join(f.name) }); } }, icon("bin")))))))) : h("p", { className: "blank" }, "This folder is empty.")));
}

async function editFile(s, path) {
  let text;
  try { text = await call("file_read", { id: s.id, path }); } catch (e) { return oops(e); }
  if (!still(s.id, "files")) return;
  const crlf = text.includes("\r\n"), area = h("textarea", { value: text.replaceAll("\r\n", "\n"), spellcheck: false, "aria-label": path }), saved = { v: area.value };
  const dirty = () => area.value !== saved.v, mark = () => { put1.disabled = !dirty(); note.textContent = dirty() ? "Not saved yet" : ""; };
  const write = () => busy(put1, "Saving…", async () => { const v = area.value; await call("file_write", { id: s.id, path, text: crlf ? v.replaceAll("\n", "\r\n") : v }); saved.v = v; toast(isUp(now()) ? "Saved. Restart the server if it doesn't pick this up." : "Saved."); }).then(mark);
  const leave = async () => { if (await guard.check()) { guard.check = null; tabFiles(); } };
  const put1 = h("button", { className: "btn hot slim", disabled: true, onclick: write }, "Save"), note = h("span", { className: "small soft" });
  guard.check = async () => !dirty() || !!(await ask("Leave without saving?", `Your changes to ${path.split("/").pop()} will be lost.`, "Don't save"));
  area.addEventListener("input", mark);
  area.addEventListener("keydown", (e) => { if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "s") { e.preventDefault(); if (dirty()) write(); } });
  ui.body.style.height = "100%";
  fill(ui.body, h("div", { className: "edit" }, h("header", {}, h("button", { className: "btn bare slim", onclick: leave }, "Back to files"), h("b", { className: "grow cut mono" }, path), note, put1), area));
  area.focus(); area.setSelectionRange(0, 0); area.scrollTop = 0;
}

// ---- the game's settings ----------------------------------------------------------

const MODES = [["survival", "Survival"], ["creative", "Creative"], ["adventure", "Adventure"], ["spectator", "Spectator"]], LEVELS = [["peaceful", "Peaceful"], ["easy", "Easy"], ["normal", "Normal"], ["hard", "Hard"]];
/** Collects edits and shows one bar to save or undo them all. */
function draft(redraw, store) {
  const edits = new Map(), bar = h("div", { className: "save", hidden: true });
  fill(bar, h("b", {}, "You have changes to save"), h("div", { className: "row" }, h("button", { className: "btn slim", onclick: () => { guard.check = null; redraw(); } }, "Undo"), h("button", { className: "btn slim hot", onclick: (e) => busy(e.currentTarget, "Saving…", async () => { await store(Object.fromEntries(edits)); guard.check = null; toast(isUp(now()) ? "Saved. Restart the server to use the changes." : "Saved."); redraw(); }) }, "Save changes")));
  return { bar, set(k, v, old) { if (JSON.stringify(v) === JSON.stringify(old)) edits.delete(k); else edits.set(k, v); bar.hidden = !edits.size; guard.check = edits.size ? async () => !!(await ask("Leave without saving?", "Your changes on this page will be lost.", "Don't save")) : null; } };
}

async function tabGame() {
  const s = now(), bedrock = kindOf(s).family === "bedrock";
  let rows;
  try { rows = await call("props", { id: s.id }); } catch (e) { return oops(e); }
  if (!still(s.id, "game")) return;
  const props = Object.fromEntries(rows), d = draft(tabGame, (e) => call("set_props", { id: s.id, to: Object.entries(e) }));
  const get = (k, x) => props[k] ?? x, set = (k, x) => (v) => { d.set(k, String(v), get(k, x)); const o = everything.querySelector(`[data-k="${k}"]`); if (o) o.value = String(v); };
  const sw = (k, x, t, text) => flip(t, text, get(k, x) === "true", set(k, x)), has = (k) => k in props;
  const num = (k, x, t, text, min, max) => h("label", { className: "field" }, t, h("input", { type: "number", min, max, value: get(k, x), oninput: (e) => e.target.validity.valid && e.target.value && set(k, x)(Math.round(+e.target.value)) }), h("small", {}, text));
  const word = (k, t, text) => h("label", { className: "field" }, t, h("input", { type: "text", maxLength: 200, value: get(k, ""), oninput: (e) => set(k, "")(e.target.value) }), text && h("small", {}, text));
  const pick = (k, x, t, list) => h("label", { className: "field" }, t, choose(list.some((o) => o[0] === get(k, x)) ? list : [...list, [get(k, x), get(k, x)]], get(k, x), set(k, x)));
  const guest = bedrock && has("allow-list") ? "allow-list" : "white-list", everything = h("div", { className: "list" });
  const showAll = (q = "") => fill(everything, rows.filter(([k]) => k.includes(q)).map(([k, v]) => h("label", { className: "item", style: { "padding-block": "7px" } }, h("span", { className: "mono grow cut", title: k }, k), h("input", { type: "text", value: v, "data-k": k, spellcheck: false, readOnly: k === "server-port" || k === "server-portv6", className: "mono", style: { width: "46%" }, oninput: (e) => d.set(k, e.target.value, v) }))));
  showAll();
  page(h("section", { className: "card stack" }, h("h2", {}, "The game"), h("div", { className: "form" }, pick("gamemode", "survival", "Game mode for new players", MODES), pick("difficulty", "easy", "Difficulty", LEVELS), num("max-players", "20", "Most players at once", "More players need more memory", 1, 1000),
      num("view-distance", "10", "How far players see", "In chunks. Lower this first if it lags", 2, 32), !bedrock && num("simulation-distance", "10", "How far things move and grow", "In chunks around each player", 2, 32), !bedrock && num("spawn-protection", "16", "Protected area at spawn", "Blocks only operators can change. 0 is off", 0, 1000),
      bedrock ? word("server-name", "Name in the server list") : word("motd", "Message in the server list", "Colour codes with § work"), word("level-seed", "World seed", "Only used when a new world is made"))),
    h("section", { className: "card", style: { "padding-block": "8px" } }, h("h2", { style: { padding: "12px 0 4px" } }, "Rules"), sw(guest, "false", "Guest list only", "Only names on the guest list in Players can join."), sw("online-mode", "true", "Check Minecraft accounts", "Leave this on. Turned off, anyone can join under any name, even yours."),
      has("pvp") && sw("pvp", "true", "Players can hurt each other", "Turn off for friendly building."), has("allow-flight") && sw("allow-flight", "false", "Allow flying mods", "Stops the server from kicking players it thinks are flying."), has("hardcore") && sw("hardcore", "false", "Hardcore", "One life each."), has("allow-cheats") && sw("allow-cheats", "false", "Allow commands", "Players with permission can use commands."), !bedrock && sw("enable-command-block", "false", "Command blocks", "Needed by many downloaded maps.")),
    rows.length > 0 && h("section", { className: "stack" }, head("Every setting", "All of server.properties, for when you know what you're looking for.", h("input", { type: "search", placeholder: "Find a setting", "aria-label": "Find a setting", style: { "max-width": "240px" }, oninput: (e) => showAll(e.target.value.trim().toLowerCase()) })), everything), d.bar);
}

// ---- network ---------------------------------------------------------------------

function tabNetwork() {
  const s = now(), k = kindOf(s), t = s.tunnel, live = h("div", { className: "stack" }), bed = h("section", { className: "card stack" }), modded = k.addons.some((a) => a.what === "mod"), pack = h("section", { className: "card stack" });
  const set = (on, extra = {}) => call("tunnel_set", { id: s.id, on, hostname: now().tunnel.hostname, token: null, port: now().tunnel.bridgePort, ...extra });
  const toggle = h("input", { type: "checkbox", className: "switch", checked: t.on, "aria-label": "Internet link", onchange: async (e) => { const on = e.target.checked; try { await set(on); } catch (x) { e.target.checked = !on; oops(x); } } });
  page(h("section", { className: "card row" }, h("div", { className: "grow" }, h("h2", {}, "On your home network"), h("p", { className: "soft" }, "Anyone on the same Wi-Fi or router can join with this address."), h("p", { className: "copyable", style: { "font-size": "18px", "font-weight": 650, "margin-top": "8px" } }, lan(s))), h("button", { className: "btn", onclick: () => copy(lan(s), "Address copied.") }, icon("copy"), "Copy")),
    k.family === "java" || k.crossplay ? bed : null,
    k.udp ? h("section", { className: "card stack" }, h("h2", {}, "Over the internet"), h("p", { className: "soft" }, `Cloudflare links carry Java Edition only. For ${k.name}, forward port ${s.port} (${s.kind === "geyser" ? "TCP and UDP" : "UDP"}) to this PC in your router's settings, then share your public address.`))
      : [h("section", { className: "card stack" }, h("div", { className: "row", style: { "flex-wrap": "nowrap", gap: "20px" } }, h("div", { className: "grow" }, h("h2", {}, "Over the internet"), h("p", { className: "soft" }, "A free Cloudflare link. No router settings and no account, and your home address stays hidden.")), toggle), live),
        modded && pack,
        h("section", { className: "card stack" }, h("div", {}, h("h2", {}, "How friends join"), h("p", { className: "soft" }, "A normal server address can't travel through a free Cloudflare tunnel, so friends need one of these:")), h("ul", { style: { "padding-left": "20px", display: "grid", gap: "6px" } }, h("li", {}, h("b", {}, "Kiln: "), "they open your link, get Kiln and paste the link there.", modded ? " It sets up your mods too." : " No mod needed."), h("li", {}, h("b", {}, "The TunnelCraft mod: "), "they paste the mod's own link in Minecraft's server list. ", t.live?.link && h("button", { className: "link", onclick: () => copy(now().tunnel.live?.link || "", SAID) }, "Copy that link"), " ", h("button", { className: "link", onclick: () => call("open_link", { which: "tunnelcraft" }).catch(oops) }, "Get the mod")))),
        ownAddress(t, 25580, set, tabNetwork)],
    k.family === "proxy" && s.kind !== "geyser" && h("p", { className: "note" }, "Connect your other servers to this one in Files. Servers behind a network usually need Check Minecraft accounts turned off, so never share their own address or link."));
  let working = false;
  ui.update = (s) => {
    const t = s.tunnel, l = t.live;
    toggle.checked = t.on;
    if (!working) bedrockCard(s, bed, (w) => (working = w));
    fill(live, t.on && [l?.state === "online" ? h("div", { className: "row", style: { "flex-wrap": "nowrap" } }, h("span", { className: "mono grow cut copyable", style: { background: "var(--well)", padding: "10px 12px", "border-radius": "8px" } }, l.page), h("button", { className: "btn hot", onclick: () => copy(l.page, SAID) }, icon("copy"), "Copy link"), h("button", { className: "btn", onclick: async (e) => { const b = e.currentTarget; if (await ask("Make a new link?", "The old link stops working at once. People already playing stay.", "New link", "hot")) busy(b, null, () => call("tunnel_renew", { id: s.id })); } }, "New link"))
      : h("p", { style: { color: l ? "var(--warn)" : "var(--soft)" } }, l ? linkState(l) : "The link opens when the server starts."),
      h("p", { className: "small soft" }, `Treat the link like a password.${t.hostname ? "" : " Free links change each time the server starts, and Cloudflare doesn't promise they stay up."} To the server, everyone who joins this way appears to come from this PC, so ban by name, not by address.`)]);
    live.hidden = !t.on;
  };
  ui.update(s);
  if (modded) packCard(s, pack);
}

// ---- schedules --------------------------------------------------------------------

const ACTS = { command: "Run a command", restart: "Restart", start: "Start", stop: "Stop", backup: "Back up" }, DAYS = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"], EVERY = [[5, "5 minutes"], [15, "15 minutes"], [30, "30 minutes"], [60, "hour"], [120, "2 hours"], [180, "3 hours"], [360, "6 hours"], [720, "12 hours"]];
const clock = (m) => new Intl.DateTimeFormat(undefined, { hour: "numeric", minute: "2-digit" }).format(new Date(2026, 0, 1, (m / 60) | 0, m % 60));
const says = (t) => (t.every ? `Every ${EVERY.find((e) => e[0] === t.every)?.[1] || t.every + " minutes"}` : `${t.days === 127 ? "Every day" : DAYS.filter((_, i) => (t.days >> i) & 1).join(", ")} at ${clock(t.at)}`);

function tabTasks() {
  const s = now(), all = s.tasks || [], keep = (tasks) => save(s, { tasks }, null).then(tabTasks, oops);
  const edit = async (old, i) => {
    const t = await taskSheet(old);
    if (t) keep(i == null ? [...all, t] : all.map((x, n) => (n === i ? t : x)));
  };
  page(head("Schedules", "Things Kiln does by itself. Kiln has to be running, which it is while it sits in the tray.", h("button", { className: "btn hot", onclick: () => edit() }, icon("plus"), "New schedule")),
    h("div", { className: "list" }, all.length ? all.map((t, i) => h("div", { className: "item" }, h("div", { className: "grow" }, h("b", { className: "cut" }, t.action === "command" ? t.command : ACTS[t.action]), h("p", {}, says(t))),
      h("input", { type: "checkbox", className: "switch", checked: t.on, "aria-label": "On", onchange: (e) => keep(all.map((x, n) => (n === i ? { ...x, on: e.target.checked } : x))) }), h("button", { className: "btn sq bare", "aria-label": "Change", title: "Change", onclick: () => edit(t, i) }, icon("pen")), h("button", { className: "btn sq bare", "aria-label": "Remove", title: "Remove", onclick: () => keep(all.filter((_, n) => n !== i)) }, icon("bin"))))
      : h("div", { className: "blank" }, "Nothing scheduled. A nightly restart keeps a busy server quick.", h("button", { className: "btn", onclick: () => keep([{ on: true, action: "restart", command: "", every: 0, at: 300, days: 127 }]) }, `Restart every day at ${clock(300)}`))));
}
const taskSheet = (old) => sheet(old ? "Change schedule" : "New schedule", (end) => {
  const t = { on: true, action: "command", command: "", every: 0, at: 300, days: 127, ...old };
  const cmd = h("label", { className: "field" }, "Command", h("input", { type: "text", value: t.command, placeholder: "say Good morning!", spellcheck: false, oninput: (e) => (t.command = e.target.value) }));
  const days = h("div", { className: "days", role: "group", "aria-label": "Days" }, DAYS.map((d, i) => h("button", { type: "button", "aria-pressed": String(!!((t.days >> i) & 1)), onclick: (e) => { t.days ^= 1 << i; e.currentTarget.setAttribute("aria-pressed", String(!!((t.days >> i) & 1))); } }, d)));
  const time = h("div", { className: "stack" }, h("label", { className: "field" }, "Time", h("input", { type: "time", required: true, value: `${String((t.at / 60) | 0).padStart(2, "0")}:${String(t.at % 60).padStart(2, "0")}`, onchange: (e) => { const [a, b] = e.target.value.split(":"); t.at = a * 60 + +b || 0; } })), days);
  const see = () => { cmd.hidden = t.action !== "command"; time.hidden = t.every > 0; };
  see();
  return h("form", { className: "stack", onsubmit: (e) => { e.preventDefault(); if (t.action === "command" && !t.command.trim()) return oops("Write the command to run."); if (!t.every && !t.days) return oops("Pick at least one day."); end(t); } },
    h("label", { className: "field" }, "What to do", choose(Object.entries(ACTS), t.action, (v) => { t.action = v; see(); })), cmd, h("label", { className: "field" }, "How often", choose([[0, "At a time of day"], ...EVERY.map(([m, w]) => [m, "Every " + w])], t.every, (v) => { t.every = +v; see(); })), time,
    h("div", { className: "ends" }, h("button", { type: "button", className: "btn", onclick: () => end() }, "Cancel"), h("button", { className: "btn hot" }, "Save")));
});

// ---- backups --------------------------------------------------------------------

function tabBackups() {
  const s = now(), k = kindOf(s), list = h("div", { className: "list" }), live = k.family === "java";
  const btn = h("button", { className: "btn hot", onclick: (e) => busy(e.currentTarget, "Copying…", async () => { await call("backup_now", { id: s.id }); toast("Backup saved."); ui.reload?.(); }) }, icon("down"), "Back up now");
  page(head("Backups", k.family === "proxy" ? "A copy of its settings and plugins that you can go back to." : live ? "A copy of your whole world that you can go back to. Works while people are playing." : "A copy of your worlds that you can go back to. The server has to be off for a moment.", btn),
    h("section", { className: "card form" }, h("label", { className: "field" }, "Back up by itself", choose([[0, "Never"], [1, "Every hour"], [3, "Every 3 hours"], [6, "Every 6 hours"], [12, "Every 12 hours"], [24, "Every day"]], s.backupHours, (v) => save(s, { backupHours: +v }).catch(oops)), h("small", {}, live ? "While the server is on" : k.family === "proxy" ? "Use a schedule for this kind of server" : "When the server stops, if it has been that long")),
      h("label", { className: "field" }, "Automatic copies to keep", choose([3, 5, 10, 20, 50].map((n) => [n, `Newest ${n}`]), s.backupKeep, (v) => save(s, { backupKeep: +v }).catch(oops)), h("small", {}, "The ones you make stay until you delete them"))), list);
  ui.update = (s) => (btn.disabled = ["starting", "stopping"].includes(s.phase) || (!live && k.family !== "proxy" && s.phase === "running"));
  ui.update(s);
  ui.reload = async () => {
    const all = await call("backups", { id: s.id }).catch((e) => (oops(e), []));
    if (!still(s.id, "backups")) return;
    fill(list, all.length ? all.map((b) => h("div", { className: "item" }, h("span", { className: "pic" }, icon("box")), h("div", { className: "grow" }, h("b", {}, when(b.at)), h("p", {}, `${b.auto ? "Automatic" : b.file.startsWith("before-change") ? "Before a change of version" : b.beforeRestore ? "Before going back" : "Made by you"}, ${size(b.size)}`)),
      h("button", { className: "btn slim", onclick: async (e) => {
        const el = e.currentTarget;
        if (isUp(now())) return oops("Stop the server first, then go back to this backup.");
        if (await ask("Go back to this backup?", `Everything returns to how it was on ${when(b.at)}. Kiln backs up what is there now first, so you can undo this.`, "Go back", "hot")) busy(el, "Going back…", async () => { await call("backup_restore", { id: s.id, file: b.file }); toast("You're back to that backup."); ui.reload?.(); });
      } }, icon("redo"), "Go back to this"), h("button", { className: "btn sq bare", "aria-label": "Delete backup", title: "Move to the Recycle Bin", onclick: async (e) => { const el = e.currentTarget; if (await ask("Delete this backup?", "It moves to the Recycle Bin.", "Delete")) busy(el, null, async () => { await call("backup_delete", { id: s.id, file: b.file }); ui.reload?.(); }); } }, icon("bin")))) : h("p", { className: "blank" }, "No backups yet."));
  };
  ui.reload();
}

// ---- settings -------------------------------------------------------------------

function tabSettings() {
  const s = now(), k = kindOf(s), st = { ...s.start }, d = draft(tabSettings, (e) => save(s, e, null)), start = (key, v) => { st[key] = v; d.set("start", { ...st }, s.start); };
  const covers = h("div", { className: "covers", style: { "grid-template-columns": "repeat(auto-fill, minmax(116px, 1fr))" } }, COVERS.map((c) => h("button", { "aria-label": c, "aria-pressed": String(s.cover === c), onclick: () => save(s, { cover: c }, null).then(drawMain, oops) }, h("img", { src: `art/${c}-s.webp`, alt: "" }))),
    h("button", { "aria-pressed": String(s.cover === "own"), onclick: async (e) => { if (await busy(e.currentTarget, null, () => call("cover_pick", { id: s.id }))) { forgetCover(s.id); drawMain(); } } }, s.cover === "own" ? cover(s, true) : "Your own picture"));
  const loads = h("div", { className: "stack", style: { gap: "7px" }, hidden: true, role: "status" }), javaLike = s.java > 0;
  page(h("section", { className: "card stack" }, h("h2", {}, "This server"), h("div", { className: "form" }, h("label", { className: "field" }, "Name", h("input", { type: "text", maxLength: 40, value: s.name, oninput: (e) => d.set("name", e.target.value, s.name) })), h("label", { className: "field" }, "Port", h("input", { type: "number", min: 1024, max: 65535, value: s.port, oninput: (e) => e.target.validity.valid && e.target.value && d.set("port", Math.round(+e.target.value), s.port) }), h("small", {}, "Only change this if another program needs it"))),
      h("div", { className: "field" }, "Picture", covers, h("small", {}, "Your Minecraft screenshots work well. The picture stays on this PC."))),
    h("section", { className: "card stack" }, h("h2", {}, "Starting up"), h("div", { className: "form" }, javaLike && memorySlider(S.about.totalMb, s.memoryMb, (v) => d.set("memoryMb", v, s.memoryMb)),
        javaLike && h("label", { className: "field" }, "Java version", choose([[0, `Automatic (Java ${s.java})`], ...s.javaChoices.map((j) => [j, `Java ${j}`])], st.java, (v) => start("java", +v)), h("small", {}, "Automatic is right for almost everyone")),
        javaLike && h("label", { className: "field" }, "Java tuning", choose([["", "Standard"], ["aikar", "Aikar's flags, for busy servers"], ["zgc", "ZGC, for large memory"]], st.preset, (v) => start("preset", v)), h("small", {}, "Changes how memory is tidied up"))),
      h("div", { className: "form" }, javaLike && h("label", { className: "field" }, "Extra Java options", h("input", { type: "text", className: "mono", value: st.javaFlags, placeholder: "-Dexample=true", spellcheck: false, oninput: (e) => start("javaFlags", e.target.value) })), h("label", { className: "field" }, "Extra server options", h("input", { type: "text", className: "mono", value: st.serverArgs, placeholder: k.family === "java" ? "--forceUpgrade" : "", spellcheck: false, oninput: (e) => start("serverArgs", e.target.value) }))),
      h("div", {}, flip("Start again after a crash", "Up to 3 times in 15 minutes.", st.afterCrash, (on) => start("afterCrash", on)), flip("Start when Kiln opens", "Turn on sign-in start in Kiln settings to make this fully automatic.", st.withKiln, (on) => start("withKiln", on)))),
    h("section", { className: "card row" }, h("span", { className: "chunk" }, block(s.kind)), h("div", { className: "grow" }, h("h2", {}, `${k.name}${["latest", "custom"].includes(s.version) ? "" : " " + s.version}`), h("p", { className: "soft" }, s.build || (k.own ? "Your own file" : "Software and version")), loads), !k.own && h("button", { className: "btn", onclick: () => changeSoftware(s, loads) }, "Change or update")),
    h("section", { className: "card row" }, h("div", { className: "grow" }, h("h2", {}, "Delete this server"), h("p", { className: "soft" }, "It moves to the Recycle Bin. Its backups stay.")), h("button", { className: "btn bad", onclick: async (e) => {
      const b = e.currentTarget;
      if (isUp(now())) return oops("Stop the server first.");
      if (await ask(`Delete ${s.name}?`, "The server and its world move to the Recycle Bin. Backups stay in Kiln's folder.", "Delete")) busy(b, null, async () => { await call("delete", { id: s.id }); guard.check = null; S.servers = S.servers.filter((x) => x.id !== s.id); toast(`${s.name} is in the Recycle Bin.`); go("home"); });
    } }, icon("bin"), "Delete")), d.bar);
}

async function changeSoftware(s, box) {
  if (isUp(now())) return oops("Stop the server first.");
  const k = kindOf(s), to = { kind: s.kind, version: "" };
  const yes = await sheet("Change software or version", (end) => {
    const go = h("button", { className: "btn hot", disabled: true, onclick: () => end(true) }, "Back up and change"), v = versionPicker((x) => { to.version = x; go.disabled = !x; });
    v.load(s.kind, s.version);
    return [h("label", { className: "field" }, "Software", choose(Object.values(S.kinds).filter((x) => x.family === k.family && !x.own).map((x) => [x.id, x.name]), s.kind, (x) => { to.kind = x; v.load(x, s.version); })), h("label", { className: "field" }, "Version", v.el, v.again, h("small", {}, "Pick the same version again to get its newest build")),
      h("p", { className: "note" }, "Minecraft worlds can move to a newer version but not back to an older one. Plugins and mods stay where they are, and may need a matching version."), h("div", { className: "ends" }, h("button", { className: "btn", onclick: () => end() }, "Cancel"), go)];
  });
  if (!yes) return;
  guard.check = async () => (toast("Kiln is still changing the server. Give it a moment."), false);
  try { put(await follow(box, () => call("reinstall", { id: s.id, kind: to.kind, version: to.version }))); guard.check = null; toast("Done. Start it when you're ready."); if (still(s.id, "settings")) drawMain(); } catch (e) { guard.check = null; oops(e); }
}

/** Bedrock and Java players on one server. */
function bedrockCard(s, el, work) {
  const k = kindOf(s), c = s.crossplay || {}, on = c.on, a = `${S.about.lanIp || "localhost"}`, load = h("div", { className: "stack", style: { gap: "7px" }, hidden: true, role: "status" });
  const set = async (want, input) => {
    if (isUp(now())) { input.checked = !want; return oops("Stop the server first, then switch this."); }
    work(true); input.disabled = true;
    guard.check = async () => (toast("Kiln is still setting this up. Give it a moment."), false);
    try { await follow(load, () => call("crossplay_set", { id: s.id, on: want })); toast(want ? "Ready. Start the server and Bedrock players can join." : "Bedrock players can no longer join."); } catch (e) { oops(e); }
    guard.check = null; work(false);
    const f = (await call("servers").catch(() => [])).find((x) => x.id === s.id); if (f) put(f);
  };
  fill(el, h("div", { className: "row", style: { "flex-wrap": "nowrap", gap: "20px" } }, h("div", { className: "grow" }, h("h2", {}, "Bedrock and Java together"), h("p", { className: "soft" }, k.crossplay ? "Let friends on phones, consoles and Windows Bedrock join this Java server. They don't need a Java account." : `${k.name} can't do this. Change the software to Paper in Settings, then switch it on here. Your world stays.`)),
    k.crossplay && h("input", { type: "checkbox", className: "switch", checked: !!on, "aria-label": "Bedrock and Java together", onchange: (e) => set(e.target.checked, e.target) })), load,
    on && [h("div", { className: "pair" }, h("div", {}, h("small", {}, "Server address"), h("div", { className: "addr" }, h("b", { className: "copyable" }, a), copyBtn(a, "Address copied."))), h("div", {}, h("small", {}, "Port"), h("div", { className: "addr" }, h("b", { className: "copyable" }, c.port), copyBtn(String(c.port), "Port copied.")))),
      h("p", { className: "small soft" }, `In Minecraft Bedrock: Play, Servers, Add Server. This works on your home network. For friends elsewhere, forward port ${c.port} (TCP and UDP) to this PC in your router, because Cloudflare links carry Java players only. Consoles can only add servers with extra steps. Bedrock names start with a dot.`)]);
}

// ---- Discord --------------------------------------------------------------------

function tabDiscord() {
  const s = now(), d = s.discord, url = h("input", { type: "password", autocomplete: "off", spellcheck: false, placeholder: d.hasUrl ? "Saved. Paste a new one to replace it" : "https://discord.com/api/webhooks/…", "aria-label": "Webhook link" });
  const set = (x) => { const v = now().discord; return call("discord_set", { id: s.id, url: null, joins: v.joins, status: v.status, crashes: v.crashes, link: v.link, ...x }); };
  const sw = (key, t, text) => flip(t, text, d[key], (on, el) => set({ [key]: on }).catch((e) => { el.checked = !on; oops(e); }));
  const err = h("p", { className: "small", style: { color: "var(--bad)" }, role: "status" });
  const save = (e) => { e.preventDefault(); busy($("button", e.currentTarget), "Connecting…", async () => { if (!url.value.trim()) throw "Paste the webhook link first."; await set({ url: url.value }); await call("discord_test", { id: s.id }); toast("Connected. Look in your channel."); tabDiscord(); }); };
  page(head("Discord", `Post what happens on ${s.name} in a channel of yours. Kiln only posts. It never reads your messages.`),
    h("section", { className: "card stack" }, h("div", { className: "row" }, h("h2", { className: "grow" }, d.hasUrl ? "Connected" : "Connect a channel"), d.hasUrl && [h("button", { className: "btn slim", onclick: (e) => busy(e.currentTarget, "Sending…", async () => { await call("discord_test", { id: s.id }); toast("Sent. Look in your channel."); }) }, "Send a test"), h("button", { className: "btn slim", onclick: (e) => busy(e.currentTarget, null, async () => { await set({ url: "" }); tabDiscord(); }) }, "Disconnect")]),
      !d.hasUrl && h("ol", { className: "steps" }, h("li", {}, "In Discord, open your channel's settings and choose Integrations, then Webhooks."), h("li", {}, "Press New Webhook, then Copy Webhook URL."), h("li", {}, "Paste it here.")),
      h("form", { className: "row", onsubmit: save }, h("div", { className: "grow" }, url), h("button", { className: "btn" + (d.hasUrl ? "" : " hot") }, d.hasUrl ? "Replace" : "Connect")), err,
      h("p", { className: "small soft" }, "Kept encrypted with your Windows account. ", h("button", { className: "link", onclick: () => call("open_link", { which: "webhooks" }).catch(oops) }, "Discord's guide to webhooks"))),
    h("section", { className: "card", style: { "padding-block": "8px" } }, h("h2", { style: { padding: "12px 0 4px" } }, "What to post"), sw("joins", "Players joining and leaving", "People who come together share one message."), sw("status", "Going online and offline", "So everyone knows when to join."), sw("crashes", "Crashes", "Also says when Kiln starts it again."),
      !kindOf(s).udp && sw("link", "The current join link", "Posted whenever it changes. Everyone who can see the channel can then try to join.")));
  ui.update = (s) => (err.textContent = s.discord.error || "");
  ui.update(s);
}
