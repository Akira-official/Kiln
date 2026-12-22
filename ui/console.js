// The console: messages, search, command suggestions, and the live graphs beside it.
import { S, isUp, kindOf, measure, now, ui } from "./app.js";
import { $, call, copy, fill, gb, h, icon, menu, oops, plural, segment, toast } from "./kit.js";

const PACK = 100, MOST = 10000;
const CHAT = /^(\[?[^\]]*\](?: \[[^\]]*\])*:? )(?:\[Not Secure\] )?<([^>]{1,40})> /, HEAD = /^(\[?[^\]]*\](?: \[[^\]]*\])*:? )(.*)$/s;
function kind(t) {
  if (t.startsWith("> ")) return "you";
  if (/\b(ERROR|FATAL|SEVERE)\b|^\s+at |Exception/.test(t)) return "err";
  if (/\bWARN(ING)?\b/.test(t)) return "warn";
  if (CHAT.test(t)) return "chat";
  if (/(joined|left) the game|Player (dis)?connected/.test(t)) return "joined";
  return /\bDone \([\d.]+s\)!|Server started\./.test(t) ? "good" : "";
}
function lineEl(t) {
  const k = kind(t), m = k !== "you" && t.match(k === "chat" ? CHAT : HEAD);
  if (!m) return h("div", { className: k }, t);
  return k === "chat" ? h("div", { className: k }, h("i", {}, m[1]), h("b", {}, `<${m[2]}> `), t.slice(m[0].length)) : h("div", { className: k }, h("i", {}, m[1]), m[2]);
}

let queue = [], frame = 0;
/** Lines wait for the next frame, so a flood of them costs one update. */
export function addLines(lines) { queue.push(...lines); frame ||= requestAnimationFrame(flush); }
function flush() {
  frame = 0;
  const box = ui.lines, lines = queue.slice(-MOST); queue = [];
  if (!box?.isConnected || !lines.length) return;
  const low = box.scrollHeight - box.scrollTop - box.clientHeight < 60;
  $(".blank", box)?.remove();
  for (let i = 0; i < lines.length;) {
    let p = box.lastElementChild;
    if (!p || p.childElementCount >= PACK) box.append((p = h("div", { className: "pack" })));
    const some = lines.slice(i, i + PACK - p.childElementCount); i += some.length;
    p.append(...some.map((t) => { const el = lineEl(t); if (ui.wanted && !t.toLowerCase().includes(ui.wanted)) el.hidden = true; return el; }));
  }
  while ((box.childElementCount - 1) * PACK > MOST) box.firstChild.remove();
  if (low) box.scrollTop = box.scrollHeight; else if (ui.latest) { ui.missed += lines.length; ui.latest.hidden = false; $("span", ui.latest).textContent = plural(ui.missed, "new message"); }
  if (ui.wanted) marks();
}
/** Paint what was searched for without touching the messages themselves. */
function marks() {
  if (!CSS.highlights) return 0;
  const q = ui.wanted, found = new Highlight();
  let n = 0;
  if (q) {
    const walk = document.createTreeWalker(ui.lines, NodeFilter.SHOW_TEXT);
    for (let t; (t = walk.nextNode()) && n < 2000;) { if (t.parentElement.closest("[hidden]")) continue; const s = t.data.toLowerCase(); for (let i = s.indexOf(q); i >= 0; i = s.indexOf(q, i + q.length)) { const r = new Range(); r.setStart(t, i); r.setEnd(t, i + q.length); found.add(r); n++; } }
  }
  CSS.highlights.set("found", found);
}

// ---- commands -----------------------------------------------------------------------------

const PLAYER = "<player>";
const JAVA = [["say", "<message>", "Tell everyone something"], ["give", `${PLAYER} <item> [amount]`, "Give someone items"], ["tp", `${PLAYER} ${PLAYER}`, "Move one player to another"], ["gamemode", `<mode> ${PLAYER}`, "Survival, creative, adventure or spectator"], ["time set", "<day|noon|night>", "Change the time"], ["weather", "<clear|rain|thunder>", "Change the weather"], ["difficulty", "<peaceful|easy|normal|hard>", "Change the difficulty"], ["kick", `${PLAYER} [why]`, "Send someone out"], ["ban", `${PLAYER} [why]`, "Keep someone out for good"], ["pardon", PLAYER, "Unban someone"], ["op", PLAYER, "Let someone use every command"], ["deop", PLAYER, "Take that away again"], ["whitelist add", PLAYER, "Put someone on the guest list"], ["whitelist remove", PLAYER, "Take someone off the guest list"], ["whitelist list", "", "Who is on the guest list"], ["list", "", "Who is playing"], ["save-all", "", "Save the world now"], ["seed", "", "The world's seed"], ["kill", PLAYER, "Take someone's last heart"], ["heal", PLAYER, "Needs a plugin"], ["effect give", `${PLAYER} <effect> [seconds]`, "Give someone an effect"], ["enchant", `${PLAYER} <enchantment> [level]`, "Enchant what someone holds"], ["xp add", `${PLAYER} <amount>`, "Give someone experience"], ["gamerule keepInventory", "<true|false>", "Keep items after dying"], ["gamerule doDaylightCycle", "<true|false>", "Let time pass"], ["gamerule mobGriefing", "<true|false>", "Let creepers break blocks"], ["setworldspawn", "", "Where new players start"], ["worldborder set", "<blocks>", "How big the world may be"], ["title", `${PLAYER} title "<text>"`, "Show big words on someone's screen"], ["reload", "", "Load data packs again"], ["plugins", "", "Which plugins are on"], ["tps", "", "How smoothly the server runs"], ["help", "[command]", "Every command there is"], ["stop", "", "Save and turn the server off"]];
const BEDROCK = JAVA.filter((c) => ["say", "give", "tp", "gamemode", "time set", "weather", "difficulty", "kick", "op", "deop", "list", "kill", "effect give", "enchant", "help", "stop"].includes(c[0])).map((c) => (c[0] === "effect give" ? ["effect", `${PLAYER} <effect> [seconds]`, c[2]] : c)).concat([["allowlist add", PLAYER, "Put someone on the guest list"], ["allowlist remove", PLAYER, "Take someone off the guest list"]]);
const PAPER = ["plugins", "tps", "heal"];
function suggest(s, text, past) {
  const k = kindOf(s), t = text.replace(/^\//, ""), low = t.toLowerCase();
  if (!t.trim()) return [];
  const known = k.family === "bedrock" ? BEDROCK : k.family === "proxy" ? [] : JAVA.filter((c) => !PAPER.includes(c[0]) || (k.addons || []).some((a) => a.what === "plugin"));
  const cmd = known.filter((c) => low.startsWith(c[0].toLowerCase() + " ")).sort((a, b) => b[0].length - a[0].length)[0];
  if (cmd) {
    // Inside a command: offer what fits in the place being typed.
    const args = cmd[1].match(/"[^"]*"|\S+/g) || [], typed = t.slice(cmd[0].length + 1).split(" "), want = args[typed.length - 1] || "", last = typed.at(-1).toLowerCase(), before = t.slice(0, t.length - typed.at(-1).length);
    const list = want === PLAYER ? [...s.players, ...(cmd[0] === "tp" || k.family === "proxy" ? [] : ["@a"])] : want === "<mode>" ? ["survival", "creative", "adventure", "spectator"] : /^<[a-z|]+\|[a-z|]+>$/.test(want) ? want.slice(1, -1).split("|") : want === "<item>" ? ["diamond", "bread", "iron_ingot", "torch", "oak_log", "elytra", "golden_apple", "netherite_ingot", "ender_pearl", "white_bed"] : [];
    const hits = list.filter((x) => x.toLowerCase().startsWith(last) && x.toLowerCase() !== last).slice(0, 7).map((x) => [before + (x.includes(" ") ? `"${x}"` : x) + (args.length > typed.length ? " " : ""), x === "@a" ? "Everyone" : ""]);
    return hits.length ? hits : typed.length <= args.length && !last ? [[null, cmd[2], `${cmd[0]} ${cmd[1]}`]] : [];
  }
  const old = [...new Set([...past].reverse())].filter((c) => c.toLowerCase().startsWith(low) && c.toLowerCase() !== low).slice(0, 2).map((c) => [c, "Used before"]);
  return [...old, ...known.filter((c) => c[0].toLowerCase().includes(low)).sort((a, b) => b[0].toLowerCase().startsWith(low) - a[0].toLowerCase().startsWith(low)).slice(0, 7 - old.length).map((c) => [c[0] + (c[1] ? " " : ""), c[2], `${c[0]} ${c[1]}`])];
}

// ---- graphs ----------------------------------------------------------------------------------

const NS = "http://www.w3.org/2000/svg", clock = new Intl.DateTimeFormat(undefined, { hour: "numeric", minute: "2-digit", second: "2-digit" });
/** One line over time, with a reading wherever the pointer is. */
function graph(name, say, get, most) {
  const word = h("b"), box = h("div", { className: "graph" }), top = h("div", { className: "gauge" }, h("h3", {}, name), word), svg = document.createElementNS(NS, "svg"), fillPath = document.createElementNS(NS, "path"), line = document.createElementNS(NS, "path"), at = h("i", { className: "at", hidden: true });
  svg.setAttribute("viewBox", "0 0 240 52"); svg.setAttribute("preserveAspectRatio", "none"); svg.setAttribute("aria-hidden", "true");
  fillPath.setAttribute("fill", "var(--wash)"); line.setAttribute("fill", "none"); line.setAttribute("stroke", "var(--hot)"); line.setAttribute("stroke-width", "2"); line.setAttribute("stroke-linejoin", "round"); line.setAttribute("vector-effect", "non-scaling-stroke");
  svg.append(fillPath, line); box.append(svg, at);
  let pts = [], max = 1, end = 0, over = null;
  const X = (p) => 240 - ((end - p.t) / S.span) * 240, Y = (p) => 50 - Math.min(1, (get(p) || 0) / max) * 46;
  const paint = () => {
    if (over != null && pts.length) {
      const p = pts.reduce((b, x) => (Math.abs(X(x) - over) < Math.abs(X(b) - over) ? x : b));
      at.hidden = false; at.style.left = (X(p) / 240) * 100 + "%"; at.style.setProperty("--y", (Y(p) / 52) * 100 + "%");
      fill(word, say(p), h("span", {}, " " + clock.format(p.t * 1000)));
    } else { at.hidden = true; word.textContent = pts.length ? say(pts.at(-1)) : "Off"; }
  };
  box.onpointermove = (e) => { const r = box.getBoundingClientRect(); over = ((e.clientX - r.x) / r.width) * 240; paint(); }; box.onpointerleave = () => { over = null; paint(); };
  return { el: h("section", {}, top, box), set(g) {
    pts = g; end = g.at(-1)?.t || 0; max = most(g);
    const d = g.map((p) => `${X(p).toFixed(1)},${Y(p).toFixed(1)}`).join("L");
    line.setAttribute("d", g.length > 1 ? "M" + d : ""); fillPath.setAttribute("d", g.length > 1 ? `M${X(g[0]).toFixed(1)},52L${d}L240,52Z` : ""); paint();
  } };
}

// ---- the tab ------------------------------------------------------------------------------------

export async function tabConsole({ still, lan, copyBtn, linkLine }) {
  const s = now(), k = kindOf(s), key = "past-" + s.id, past = JSON.parse(localStorage[key] || "[]");
  let at = past.length, pick = -1, hits = [];
  queue = []; ui.wanted = ""; ui.missed = 0;
  ui.lines = h("div", { className: "lines", tabIndex: 0, role: "log", "aria-label": "Server messages", oncontextmenu: (e) => {
    const line = e.target.closest(".pack > div"), sel = String(getSelection());
    menu(e, [sel && ["Copy selection", "copy", () => copy(sel, "Copied.")], line && ["Copy this message", "copy", () => copy(line.textContent, "Copied.")], ["Copy all messages", "copy", all], null, ["Clear the screen", "bin", () => ui.lines.replaceChildren()]]);
  }, onscroll: () => { if (ui.lines.scrollHeight - ui.lines.scrollTop - ui.lines.clientHeight < 60) { ui.latest.hidden = true; ui.missed = 0; } } });
  const all = () => copy([...ui.lines.querySelectorAll(".pack > div")].map((l) => l.textContent).join("\n"), "Messages copied.");
  ui.latest = h("button", { className: "btn slim latest", hidden: true, onclick: () => (ui.lines.scrollTop = ui.lines.scrollHeight) }, icon("down"), h("span"));
  let wait;
  const filter = h("input", { type: "search", placeholder: "Search messages", "aria-label": "Search messages", title: "Ctrl F", oninput: () => { clearTimeout(wait); wait = setTimeout(() => { ui.wanted = filter.value.toLowerCase(); for (const l of ui.lines.querySelectorAll(".pack > div")) l.hidden = !!ui.wanted && !l.textContent.toLowerCase().includes(ui.wanted); marks(); ui.lines.scrollTop = ui.lines.scrollHeight; }, 90); } });
  const only = segment([["", "All"], ["chat", "Chat"], ["joined", "Joins"], ["warn", "Warnings"], ["err", "Errors"]], "", (v) => { ui.lines.dataset.only = v; ui.lines.scrollTop = ui.lines.scrollHeight; }, "Show");
  const hints = h("div", { className: "hints", role: "listbox", hidden: true });
  const input = h("input", { type: "text", spellcheck: false, autocomplete: "off", "aria-label": "Command", oninput: () => { pick = -1; offer(); }, onblur: () => setTimeout(() => (hints.hidden = true), 120), onkeydown: (e) => {
    const step = { ArrowUp: -1, ArrowDown: 1 }[e.key], real = hits.filter((x) => x[0] != null);
    if (e.key === "Tab" && !hints.hidden && real.length) { e.preventDefault(); take(real[Math.max(0, pick)]); }
    else if (e.key === "Escape" && !hints.hidden) { e.stopPropagation(); hints.hidden = true; pick = -1; }
    else if (step && !hints.hidden && real.length && (pick >= 0 || input.value)) { e.preventDefault(); pick = (pick + step + real.length) % real.length; offer(true); }
    else if (step) { e.preventDefault(); at = Math.max(0, Math.min(past.length, at + step)); input.value = past[at] || ""; hints.hidden = true; }
    else if (e.key === "Enter" && pick >= 0 && !hints.hidden) { e.preventDefault(); take(real[pick]); }
  } });
  const take = (x) => { input.value = x[0]; pick = -1; input.focus(); offer(); };
  function offer(keep) {
    if (!keep) hits = suggest(now(), input.value, past);
    hints.hidden = !hits.length;
    fill(hints, hits.map((x, i) => h("button", { type: "button", role: "option", tabIndex: -1, "aria-selected": String(i === pick), onpointerdown: (e) => { e.preventDefault(); if (x[0] != null) take(x); } }, h("span", { className: "cut" }, x[2] || x[0]), x[1] && h("small", { className: "cut" }, x[1]))));
  }
  const send = (c) => call("send", { id: s.id, command: c }).then(() => addLines(["> " + c]), oops);
  const quick = k.family === "java" && !k.own ? [["Make it day", "time set day"], ["Stop the rain", "weather clear"], ["Save now", "save-all"]] : [];
  const cmd = h("form", { className: "cmd", onsubmit: (e) => { e.preventDefault(); const c = input.value.trim(); if (!c) return; if (past.at(-1) !== c) past.push(c); at = past.length; localStorage[key] = JSON.stringify(past.slice(-60)); input.value = ""; hints.hidden = true; ui.lines.scrollTop = ui.lines.scrollHeight; send(c); } }, hints, input, h("button", { className: "btn hot" }, "Send"));
  const tools = h("div", { className: "tools" }, filter, only, h("span", { className: "grow" }), h("button", { className: "btn bare slim quick", onclick: (e) => menu(e, quick.map(([t, c]) => [t, "spark", () => send(c)])) }, "Quick commands"));
  if (!quick.length) tools.lastChild.remove();
  ui.body.style.height = "100%";

  const addr = h("section"), web = h("section"), who = h("section"), up = h("section");
  const mem = graph("Memory", (p) => gb(p.memoryMb), (p) => p.memoryMb, () => now().memoryMb * 1.15), cpu = graph("Processor", (p) => (p.cpu == null ? "…" : p.cpu + "%"), (p) => p.cpu, () => 100), folk = graph("Players", (p) => String(p.players), (p) => p.players, (g) => Math.max(4, ...g.map((p) => p.players)));
  const span = segment([[300, "5 min"], [3600, "1 hour"]], S.span, (v) => { S.span = v; measure(); }, "How far back"); span.style.justifySelf = "start";
  fill(ui.body, h("div", { className: "con" }, h("div", { className: "term" }, tools, ui.lines, cmd, ui.latest), h("aside", { className: "info", "aria-label": "At a glance" }, addr, web, mem.el, cpu.el, folk.el, span, who, up)));
  ui.gauges = (v, g) => {
    for (const x of [mem, cpu, folk]) x.set(g);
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
    fill(who, s.players.length > 0 && [h("h3", {}, "Playing now"), h("p", { className: "small soft" }, s.players.slice(0, 12).join(", ") + (s.players.length > 12 ? "…" : ""))]); who.hidden = !s.players.length;
  };
  ui.update(s); ui.gauges(null, []); measure();
  const old = await call("log", { id: s.id }).catch(() => []);
  if (!still(s.id, "console")) return;
  queue = []; ui.lines.replaceChildren();
  if (old.length) { queue = old; flush(); } else fill(ui.lines, h("div", { className: "blank" }, "What your server says shows up here once it starts."));
  ui.lines.scrollTop = ui.lines.scrollHeight;
}
document.addEventListener("keydown", (e) => { if (e.ctrlKey && e.key.toLowerCase() === "f") { const f = $("#main input[type=search]"); if (f) { e.preventDefault(); f.focus(); f.select(); } } });
