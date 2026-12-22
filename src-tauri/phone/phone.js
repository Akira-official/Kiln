"use strict";
const $ = (s) => document.querySelector(s), COVERS = ["meadow", "peaks", "mesa", "cherry", "night", "coast", "ember", "end"];
const WORDS = { stopped: "Off", starting: "Starting", running: "Running", stopping: "Saving and stopping", crashed: "Crashed", left: "Still running from last time" };
/** The secret in the link, or the one this phone got by signing in with Google. */
const kept = () => { try { return localStorage.getItem("kiln") || ""; } catch { return ""; } }, keep = (v) => { try { v ? localStorage.setItem("kiln", v) : localStorage.removeItem("kiln"); } catch {} };
let key = location.hash.slice(1) || kept(), me = { owner: true }, host = "", waiting = false;
let all = [], open = null, next = 0, run = -1, dead = false, timer;
/** Text only ever goes in as text: player names and console lines are not to be trusted. */
function h(tag, props, ...kids) { const e = document.createElement(tag); for (const [k, v] of Object.entries(props || {})) k.startsWith("on") ? e.addEventListener(k.slice(2), v) : k in e ? (e[k] = v) : e.setAttribute(k, v); e.append(...kids.flat().filter((x) => x != null && x !== false)); return e; }
async function api(path, body) {
  let r;
  try { r = await fetch("/api/" + path, { method: body === undefined ? "GET" : "POST", body, headers: { Authorization: "Bearer " + key }, signal: AbortSignal.timeout(15000) }); } catch { throw Object.assign(new Error("Your PC did not answer."), { net: true }); }
  const v = await r.json().catch(() => { throw Object.assign(new Error("Your PC did not answer."), { net: true }); });
  if (r.status === 401) { dead = true; $("#net").hidden = true; keep(""); door(v.error); }
  if (v.waiting) { if (!waiting) { waiting = true; hold(); } throw new Error(v.error); }
  if (!r.ok) throw new Error(v.error);
  return v;
}
/** Parts that do not apply are left out rather than shown as "false". */
const fill = (...kids) => $("#main").replaceChildren(...kids.flat().filter((x) => x != null && x !== false && x !== ""));
function toast(t) { const el = $("#toast"); el.textContent = t; el.classList.add("show"); clearTimeout(toast.t); toast.t = setTimeout(() => el.classList.remove("show"), 3500); }
const act = async (b, path, body, said) => { b.disabled = true; try { await api(path, body ?? ""); if (said) toast(said); await tick(); } catch (e) { toast(e.message); } finally { b.disabled = false; } };
const ask = (title, text, yes, then) => { const d = $("#ask"); d.replaceChildren(h("b", {}, title), h("p", {}, text), h("div", { className: "row" }, h("button", { onclick: () => d.close() }, "Cancel"), h("button", { className: "bad", onclick: () => { d.close(); then(); } }, yes))); d.showModal(); };
const art = (s) => `/art/${COVERS.includes(s.cover) ? s.cover : COVERS[[...s.id].reduce((a, c) => a + c.charCodeAt(0), 0) % 8]}`;
const cls = (s) => s.phase + (["running", "starting", "stopping", "left"].includes(s.phase) ? "" : " off");
const state = (s) => h("span", { className: "state" }, h("i"), s.phase === "running" && s.players.length ? `${s.players.length} playing` : WORDS[s.phase]);
const gb = (mb) => (mb == null ? "–" : mb < 1000 ? mb + " MB" : (mb / 1024).toFixed(1) + " GB");

// ---- signing in ---------------------------------------------------------
async function door(why) {
  key = "";
  const hello = await fetch("/api/hello").then((r) => r.json()).catch(() => ({}));
  if (!hello.google) return fill(h("p", { className: "wait" }, why || "Open the link from Kiln on your PC, or scan its code."));
  fill(h("div", { className: "sign" }, h("img", { src: "/icon.png", alt: "" }), h("h1", {}, hello.host ? `${hello.host}'s servers` : "Sign in to Kiln"), h("p", {}, why || "Sign in so the host knows it's you. Kiln only sees your name and email address, and they stay on the host's PC."),
    h("button", { className: "g", onclick: (e) => google(e.currentTarget) }, "Sign in with Google")));
}
async function google(b) {
  b.disabled = true;
  try {
    const t = await post("google/start");
    let on = true;
    fill(h("div", { className: "sign" }, h("h1", {}, "Type this code at Google"), h("p", {}, "Only do this if you opened this page yourself."), h("div", { className: "code" }, t.code),
      h("button", { onclick: async () => { try { await navigator.clipboard.writeText(t.code); toast("Code copied."); } catch { toast("Press and hold the code to copy it."); } } }, "Copy code"),
      h("a", { className: "btn g", href: "https://www.google.com/device", target: "_blank", rel: "noopener noreferrer" }, "Open Google"), h("p", {}, "Then come back here. This page goes on by itself."), h("button", { onclick: () => { on = false; door(); } }, "Cancel")));
    while (on) {
      await new Promise((r) => setTimeout(r, t.every * 1000 + 300));
      if (!on) return;
      let v; try { v = await post("google/poll", t.ticket); } catch (e) { if (e.net) continue; throw e; }
      if (v.wait) continue;
      key = v.key; keep(key); dead = waiting = false; history.replaceState(null, "", "/");
      fill(h("p", { className: "wait" }, "Connecting to the host's PC…"));
      return tick();
    }
  } catch (e) { toast(e.message); door(); }
}
async function post(path, body = "") {
  let r, v;
  try { r = await fetch("/api/" + path, { method: "POST", body }); v = await r.json(); } catch { throw Object.assign(new Error("The host's PC did not answer."), { net: true }); }
  if (!r.ok) throw new Error(v.error);
  return v;
}
function hold() { fill(h("div", { className: "sign" }, h("img", { src: "/icon.png", alt: "" }), h("h1", {}, "Waiting for the host"), h("p", {}, "They see your request in Kiln, under Friends. This page opens by itself once they let you in."), h("button", { onclick: () => { keep(""); location.replace("/"); } }, "Use another account"))); }
const may = (s, what) => s.can.includes(what);

function home() {
  fill(h("div", { className: "top" }, h("div", { className: "mine" }, h("h1", {}, me.owner ? "Your servers" : host ? `${host}'s servers` : "Servers"), !me.owner && kept() && h("button", { onclick: () => ask("Sign out?", "You can sign in again any time.", "Sign out", () => { keep(""); location.replace("/"); }) }, me.name)), h("p", { className: "soft" }, all.length ? `${all.filter((s) => s.phase === "running").length} of ${all.length} running` : me.owner ? "Make one in Kiln on your PC." : "The host has not shared a server with you yet.")),
    h("div", { className: "cards" }, all.map((s) => h("button", { className: "card " + cls(s), onclick: () => show(s.id) }, h("img", { src: art(s), alt: "" }), h("span", { className: "in" }, h("b", { className: "cut" }, s.name), h("span", { className: "soft" }, `${s.kind} ${/^(latest|custom)$/.test(s.version) ? "" : s.version} `), h("br"), state(s))))));
}
function show(id, keep) {
  open = id; next = 0; run = -1;
  if (!keep) history.pushState({ id }, "", location.href);
  const s = all.find((x) => x.id === id);
  if (!s) { open = null; return home(); }
  const log = h("div", { className: "log", id: "log", role: "log" }), input = h("input", { id: "cmd", placeholder: "Type a command", autocapitalize: "off", autocomplete: "off", spellcheck: false, enterKeyHint: "send", "aria-label": "Command" });
  const send = (b, c, said) => act(b, "send/" + id, c, said);
  const chips = [["Make it day", "time set day"], ["Stop the rain", "weather clear"], ["Save now", "save-all"], ["Who is on", "list"]];
  fill(h("button", { className: "back", onclick: () => history.back() }, "‹ Servers"), h("div", { className: "hero " + cls(s), id: "hero" }, h("img", { src: art(s), alt: "" }), h("div", {}, h("h1", { className: "cut" }, s.name), h("span", { id: "state" }))),
    h("div", { className: "row", id: "power" }), h("div", { className: "facts", id: "facts" }), h("p", { className: "why", id: "why" }), h("section", { id: "link" }), may(s, "console") && [h("h2", {}, "Console"), log],
    s.java && may(s, "commands") ? h("div", { className: "chips", id: "chips" }, chips.map(([t, c]) => h("button", { onclick: (e) => send(e.currentTarget, c) }, t))) : "",
    may(s, "commands") && h("form", { onsubmit: (e) => { e.preventDefault(); const c = input.value.trim(); if (!c) return; input.value = ""; lines(["> " + c]); send(e.currentTarget.lastChild, c); } }, input, h("button", { className: "hot" }, "Send")), h("section", { id: "who" }), may(s, "players") && s.guests && h("section", {}, h("h2", {}, "Guest list"), h("form", { onsubmit: (e) => { e.preventDefault(); const i = e.currentTarget.firstChild, n = i.value.trim(); if (!n) return; act(e.currentTarget.lastChild, `player/${id}/allow`, n, `${n} is on the guest list.`).then(() => (i.value = "")); } }, h("input", { placeholder: "Minecraft name", autocapitalize: "off", autocomplete: "off", spellcheck: false, "aria-label": "Minecraft name" }), h("button", {}, "Add"))));
  scrollTo(0, 0); fresh(s); tick();
}
let shown = "";
function fresh(s) {
  $("#facts").replaceChildren(...[["Players", s.phase === "running" ? `${s.players.length} / ${s.maxPlayers}` : "–"], ["Memory", gb(s.memory)], ["Processor", s.cpu == null ? "–" : s.cpu + "%"]].map(([t, v]) => h("div", {}, h("small", {}, t), h("b", {}, v))));
  const now = JSON.stringify([s.id, s.can, s.phase, s.players, s.link, s.agreed, s.why]);
  if (now === shown && $("#power").firstChild) return;
  shown = now;
  $("#hero").className = "hero " + cls(s); $("#state").className = s.phase; $("#state").replaceChildren(state(s));
  const b = (t, c, path, said) => h("button", { className: c, onclick: (e) => act(e.currentTarget, `do/${s.id}/${path}`, "", said) }, t), on = s.phase === "running";
  const cant = (t) => h("p", { className: "soft" }, t), force = me.owner && h("button", { className: "bad", onclick: (e) => { const el = e.currentTarget; ask("Force it to stop?", "Only if it has frozen. Anything since the last save is lost.", "Force stop", () => act(el, `do/${s.id}/kill`)); } }, "Force stop");
  $("#power").replaceChildren(...(on ? [may(s, "stop") && may(s, "start") && b("Restart", "", "restart", "Saving, then starting again."), may(s, "stop") && b("Stop", "", "stop")] : s.phase === "left" ? [may(s, "stop") && b("Stop", "", "stop"), force] : ["starting", "stopping"].includes(s.phase) ? [h("button", { disabled: true }, WORDS[s.phase] + "…"), force] : !may(s, "start") ? [cant("Only the host can start this one.")] : s.agreed ? [b("Start", "hot", "start")] : [cant("The host has to start it once in Kiln first, to agree to the Minecraft EULA.")]).filter(Boolean));
  if ($("#cmd")) $("#cmd").disabled = !on && s.phase !== "starting"; for (const c of document.querySelectorAll("#chips button")) c.disabled = !on;
  $("#why").hidden = !s.why; $("#why").textContent = s.why ? (on ? "Last crash: " : "") + s.why + (on ? "" : me.owner ? ". Open Kiln on your PC to fix it." : ". The host can fix it in Kiln.") : "";
  $("#link").replaceChildren(...(s.link ? [h("h2", {}, "Join link"), h("button", { onclick: async () => { try { if (navigator.share) await navigator.share({ text: s.link }); else { await navigator.clipboard.writeText(s.link); toast("Link copied."); } } catch {} } }, "Share the join link")] : []));
  $("#who").replaceChildren(...(s.players.length ? [h("h2", {}, "Playing now"), ...s.players.map((p) => h("div", { className: "who" }, h("b", { className: "cut" }, p), may(s, "players") && h("button", { onclick: (e) => { const el = e.currentTarget; ask(`Kick ${p}?`, "They are sent out but can come back.", "Kick", () => act(el, `player/${s.id}/kick`, p, `${p} was sent out.`)); } }, "Kick")))] : []));
}
function lines(list) {
  const box = $("#log"); if (!box) return;
  const low = box.scrollHeight - box.scrollTop - box.clientHeight < 60;
  box.append(...list.map((t) => h("div", { className: t.startsWith("> ") ? "y" : /\b(ERROR|FATAL|SEVERE)\b|Exception/.test(t) ? "e" : /\bWARN/.test(t) ? "w" : "" }, t)));
  while (box.childElementCount > 500) box.firstChild.remove();
  if (low) box.scrollTop = box.scrollHeight;
}
let going = null;
/** One look at a time; whoever asks meanwhile waits for the same one. */
function tick() { return (going ||= look().finally(() => (going = null))); }
async function look() {
  clearTimeout(timer);
  if (dead) return;
  try {
    const at = open, sees = at && all.find((s) => s.id === at)?.can.includes("console"), [st, log] = await Promise.all([api("state"), sees ? api(`log/${encodeURIComponent(at)}?after=${next}`) : null]);
    $("#net").hidden = true;
    const was = JSON.stringify(all.map((s) => [s.id, s.name, s.phase, s.players.length]));
    all = st.servers; me = st.me; host = st.host;
    if (waiting) { waiting = false; home(); }
    if (at !== open) { /* moved on meanwhile */ }
    else if (open) {
      const s = all.find((x) => x.id === open);
      if (!s) { open = null; home(); } else {
        fresh(s);
        if (!log || !$("#log")) { /* not theirs to read */ } else if (log.run !== run) { if (run !== -1) { $("#log").replaceChildren(); next = 0; run = log.run; } else { run = log.run; next = log.next; lines(log.lines); } } else if (log.next > next) { next = log.next; lines(log.lines); }
      }
    } else if (was !== JSON.stringify(all.map((s) => [s.id, s.name, s.phase, s.players.length])) || !$(".top")) home();
  } catch (e) { if (e.net) $("#net").hidden = false; }
  if (!dead && !document.hidden) timer = setTimeout(tick, 2000);
}
addEventListener("popstate", (e) => { if (e.state?.id) show(e.state.id, true); else { open = null; home(); } });
document.addEventListener("visibilitychange", () => { if (!document.hidden) tick(); });
if (key) tick(); else { dead = true; door(); }
