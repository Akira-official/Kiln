// Plugins and mods: what a server has, newer versions of it, and finding more.
import { S, isUp, kindOf, now, ui } from "./app.js";
import { ago, ask, busy, call, choose, copy, fill, h, icon, listen, menu, oops, plural, segment, sheet, size, toast, undone } from "./kit.js";
import { picture2 } from "./make.js";
import { goTo, mark } from "./mark.js";

const KINDS = [["", "All"], ["optimization", "Performance"], ["worldgen", "World"], ["adventure", "Adventure"], ["mobs", "Mobs"], ["magic", "Magic"], ["technology", "Technology"], ["decoration", "Building"], ["equipment", "Gear"], ["food", "Food"], ["storage", "Storage"], ["transportation", "Travel"], ["game-mechanics", "Gameplay"], ["minigame", "Minigames"], ["economy", "Economy"], ["social", "Social"], ["management", "Admin"], ["utility", "Tools"], ["library", "Libraries"]];
const SORTS = [["", "Best match"], ["downloads", "Most popular"], ["follows", "Most followed"], ["updated", "Recently updated"], ["newest", "Newest"]];
const picked = {}, asked = {};
const short = new Intl.NumberFormat(undefined, { notation: "compact", maximumFractionDigits: 1 }), day = new Intl.DateTimeFormat(undefined, { day: "numeric", month: "short", year: "numeric" });
const since = (iso) => day.format(new Date(iso));
const names = (l) => (l.length < 3 ? l.join(" and ") : `${l[0]}, ${l[1]} and ${plural(l.length - 2, "other")}`);
let step = null, drop1 = null;   // the message that offers to undo the last update
const run = (btn, job) => (btn ? busy(btn, null, job) : job().catch(oops));
listen("mods", (e) => step?.(e.payload));

/** Everything that changes a file needs the server off. Offer to do that, and to start it again after. */
export async function whileOff(id, doing, job) {
  const s = S.servers.find((x) => x.id === id);
  if (!isUp(s)) return job();
  if (s.phase === "starting" || s.phase === "stopping") return oops("Wait until the server has finished starting or stopping.");
  const on = s.players?.length || 0;
  if (!(await ask("The server has to stop for this", `${on ? `${plural(on, "player")} will be disconnected. ` : ""}Kiln saves the world and stops it, ${doing}, then starts it again.`, "Stop, then start again", "hot"))) return;
  await call("stop", { id });
  const t = Date.now(), up = () => isUp(S.servers.find((x) => x.id === id) || { phase: "stopped" });
  while (up()) { if (Date.now() - t > 120000) throw "The server is taking very long to stop, so nothing was changed."; await new Promise((r) => setTimeout(r, 200)); }
  try { return await job(); } finally { call("start", { id }).catch(oops); }
}

export async function tabAddons() {
  const s = now(), all = kindOf(s).addons, a = all.find((x) => x.what === picked[s.id]) || all[0], what = a.what, args = { id: s.id, what };
  const f = (asked[s.id + what] ||= { query: "", kind: "", sort: "" });
  const here = () => S.page === "server" && S.open === s.id && S.tab === "addons" && root.isConnected;
  const later = () => isUp(now()) && toast("Restart the server for this to work.");
  const news = h("div", { className: "stack" }), mine = h("div", { className: "list" }), found = h("div", { className: "two" }), more = h("div", { className: "row", style: { "justify-content": "center" } }), total = h("p", { role: "status" });
  let list = [], fresh = {}, state = a.search ? "looking" : "none", undo = null, pack = "", only = "", turn = 0, wait, hits = [], working = false;
  const has = (p) => list.find((x) => x.project === p);

  // ---- changing what is there ----

  const refresh = async () => {
    try { const v = await call("addon_list", args); if (!here()) return; ({ list, undo, pack } = v); } catch (e) { if (here()) oops(e); }
    if (here()) { drawMine(); drawNews(); drawHits(); }
  };
  const check = async (now) => {
    if (!a.search || (!list.length && !now)) { state = "none"; drawNews(); return; }
    state = "looking"; drawNews();
    try { fresh = await call("addon_updates", { ...args, fresh: !!now }); state = "done"; } catch (e) { state = String(e); }
    if (here()) await refresh();
  };
  const after = async () => { await refresh(); check(); };
  const update = async (files, btn) => {
    if (working) return;
    if (pack && !(await ask("This server runs a modpack", `The makers of ${pack} tested it with exactly these versions. Newer ones can stop it from starting. You can undo it here if that happens.`, "Update anyway", "hot"))) return;
    working = true;
    const text = btn?.querySelector("span"), words = text?.textContent;
    step = (p) => { if (p.id === s.id && text?.isConnected) text.textContent = p.done < p.of ? `${p.done} of ${p.of}` : "Finishing"; };
    try {
      const got = await run(btn, () => whileOff(s.id, "updates them", () => call("addon_update", { ...args, files })));
      if (got) { for (const f of files) delete fresh[f]; drop1 = toast(`Updated ${names(got)}.`, false, ["Undo", back]); }
    } finally { working = false; step = null; if (words) text.textContent = words; }
    if (here()) await after();
  };
  const back = async () => { const got = await whileOff(s.id, "brings the old versions back", () => call("addon_undo", { id: s.id })); if (got) drop1?.(); if (got) toast(`${got.length ? names(got) : "The update"} ${got.length > 1 ? "are" : "is"} back as before.`); if (here()) await after(); };
  const turnOn = async (files, on) => { for (const f of files) await call("addon_toggle", { ...args, file: on ? f + ".disabled" : f }); };
  /** What to do about the ones that need it: "all", "one" or nothing. */
  const others = (x, word) => sheet(`${x.chain.length === 1 ? `${x.chain[0].title} needs` : `${x.chain.length} others need`} ${x.title}`, (end) => [
    h("p", {}, `Without ${x.title}, ${x.chain.length === 1 ? "it" : "these"} will not work, and the server may not start.`),
    h("ul", { className: "needs" }, x.chain.map((c) => h("li", {}, c.title))),
    h("div", { className: "ends" }, h("button", { className: "btn", onclick: () => end() }, "Cancel"), h("button", { className: "btn", onclick: () => end("one") }, `${word} only this`), h("button", { className: "btn hot", onclick: () => end("all") }, word === "Remove" ? "Remove, and turn the others off" : x.chain.length === 1 ? "Turn off both" : `Turn off all ${x.chain.length + 1}`))]);
  const flick = async (x) => {
    try {
      if (x.on && x.chain.length) {
        const how = await others(x, "Turn off");
        if (!how) return drawMine();
        const files = how === "all" ? [...x.chain.map((c) => c.file), x.file] : [x.file];
        await call("addon_off", { ...args, files });
        undone(`${files.length === 1 ? x.title + " is" : plural(files.length, what) + " are"} off.`, async () => { await turnOn(files, true); if (here()) refresh(); });
      } else await call("addon_toggle", { ...args, file: x.file });
      later();
    } catch (e) { oops(e); }
    await refresh();
  };
  const drop = async (x) => {
    const how = x.on && x.chain.length ? await others(x, "Remove") : "one";
    if (!how) return;
    const off = how === "all" ? x.chain.map((c) => c.file) : [];
    if (off.length) await call("addon_off", { ...args, files: off });
    let token;
    try { token = await call("addon_remove", { ...args, file: x.file }); } catch (e) { if (off.length) await turnOn(off, true); throw e; }
    later(); undone(`${x.title} is in the Recycle Bin.${off.length ? ` ${plural(off.length, "other")} turned off.` : ""}`, async () => { await call("bring_back", { token }); await turnOn(off, true); if (here()) refresh(); });
    await refresh();
  };
  const add = async (p, btn, version) => {
    const old = has(p.project), job = () => call("addon_install", { ...args, project: p.project, version: version || null });
    const got = await busy(btn, null, () => (old ? whileOff(s.id, "changes the version", job) : job()));
    if (!got) return false;
    { const t = toast(old ? `${p.title} was changed.` : `Added ${names(got)}.`, false, old ? ["Undo", back] : null); if (old) drop1 = t; } if (!old) later();
    if (here()) await after();
    return true;
  };
  const find = async (m) => {
    try { await detail({ project: await call("addon_find", { name: m.id }), title: m.id }); }
    catch { f.query = m.id; f.kind = ""; drawFind(); search(); box.scrollIntoView({ behavior: window.look.still() ? "auto" : "smooth", block: "start" }); }
  };

  // ---- reading about one ----

  const notes = (x, u) => sheet(`What is new in ${x.title}`, (end) => [h("p", {}, `${u.from} to ${u.to}, from ${since(u.date)}`), h("div", { className: "reader" }, u.notes.trim() ? mark(u.notes) : h("p", {}, "Its maker wrote nothing about this version.")), h("div", { className: "ends" }, h("button", { className: "btn", onclick: () => end() }, "Close"), h("button", { className: "btn hot", onclick: () => { end(); update([x.file]); } }, "Update"))], true);
  async function detail(p) {
    let d = null, tab = "about";
    const body = h("div", { className: "reader tall", tabIndex: 0 }), foot = h("div", { className: "ends" }), top = h("div", { className: "stack", style: { gap: "12px" } });
    const vers = () => h("div", { className: "vers" }, d.versions.length ? d.versions.map((v) => {
      const m = has(d.project), cur = m && m.version && (v.number === m.version || v.number.replace(/^v/, "") === m.version);
      return h("details", {}, h("summary", {}, icon("next"), h("b", { className: "cut" }, v.number), v.kind !== "release" && h("span", { className: "tag" }, v.kind === "beta" ? "Beta" : "Alpha"), h("span", { className: "small soft grow" }, since(v.date)), h("span", { className: "small soft" }, `${short.format(v.downloads)} downloads`),
        cur ? h("span", { className: "small soft here" }, "Installed") : h("button", { type: "button", className: "btn slim", "aria-label": `Use version ${v.number}`, onclick: async (e) => { e.preventDefault(); const b = e.currentTarget; if (await add(d, b, v.id).catch(oops)) $close(); } }, h("span", {}, m ? "Use this" : "Add"))),
        v.notes.trim() ? mark(v.notes) : h("p", { className: "small soft" }, "No notes for this version."));
    }) : h("p", { className: "blank" }, `There is no version for ${s.game ? "Minecraft " + s.game : kindOf(s).name} yet.`), d.total > d.versions.length && h("p", { className: "small soft", style: { padding: "10px 4px" } }, `The newest ${d.versions.length} of ${d.total} versions that fit this server.`));
    const paint = () => {
      const m = has(d.project), u = m && fresh[m.file];
      fill(top, h("div", { className: "about1" }, picture2(d.icon, d.title), h("div", { className: "grow" }, h("p", {}, d.about), h("p", { className: "small facts" }, h("span", {}, `${short.format(d.downloads)} downloads`), h("span", {}, `Updated ${since(d.updated)}`), d.license && h("span", {}, d.license), what === "mod" && h("span", {}, d.client === "required" ? "Players need it too" : d.client === "optional" ? "Optional for players" : "Only the server needs it")))),
        d.pictures.length > 0 && h("div", { className: "shots", tabIndex: 0, "aria-label": "Pictures" }, d.pictures.map((g) => h("button", { type: "button", "aria-label": g.title || "Open picture", onclick: () => big(g) }, h("img", { src: g.url, alt: g.title || "", loading: "lazy", onerror: (e) => e.currentTarget.parentElement.remove() })))),
        segment([["about", "About"], ["versions", `Versions (${d.total})`]], tab, (t) => { tab = t; body.scrollTop = 0; fill(body, t === "about" ? mark(d.body) : vers()); }, "Show"));
      fill(body, tab === "about" ? mark(d.body) : vers());
      fill(foot, h("div", { className: "row grow", style: { gap: "2px" } }, [["page", "Modrinth"], ["wiki", "Wiki"], ["issues", "Problems"], ["discord", "Discord"]].filter(([k]) => d.links[k]).map(([k, t]) => h("button", { type: "button", className: "btn bare slim", title: d.links[k], onclick: () => goTo(d.links[k]) }, t))),
        h("button", { className: "btn", onclick: () => $close() }, "Close"),
        u ? h("button", { className: "btn hot", onclick: () => { $close(); update([m.file]); } }, `Update to ${u.to}`) : m ? null : h("button", { className: "btn hot", disabled: !d.total, onclick: async (e) => { if (await add(d, e.currentTarget).catch(oops)) $close(); } }, h("span", {}, d.total ? "Add" : "No version fits")));
    };
    const big = (g) => { const v = h("button", { type: "button", className: "bigpic", "aria-label": "Close picture", onclick: () => v.remove(), onkeydown: (e) => { if (e.key === "Escape") { e.preventDefault(); e.stopPropagation(); v.remove(); } } }, h("img", { src: g.url, alt: g.title || "" }), g.title && h("span", {}, g.title)); document.querySelector("#ask").append(v); v.focus(); };
    let $close = () => {};
    const job = call("addon_detail", { ...args, project: p.project });
    fill(body, h("p", { className: "blank" }, "Loading…"));
    fill(foot, h("button", { className: "btn", onclick: () => $close() }, "Close"));
    const shown = sheet(p.title, (end) => (($close = end), [top, body, foot]), "min(860px, 94vw)");
    job.then((v) => { d = v; if (body.isConnected) { const t = document.querySelector("#ask h2"); if (t) t.textContent = d.title; paint(); } }, (e) => fill(body, h("p", { className: "blank" }, String(e))));
    await shown;
  }

  // ---- drawing ----

  function drawNews() {
    const files = list.map((x) => x.file).filter((x) => fresh[x]), n = files.length;
    fill(news,
      n > 0 && h("div", { className: "card fresh" }, h("span", { className: "badge" }, icon("up")), h("div", { className: "grow" }, h("b", {}, `${plural(n, "update")} ready`), h("p", { className: "small soft" }, names(files.map((x) => list.find((y) => y.file === x).title)), ". The old versions are kept, so you can undo it.")), h("button", { className: "btn hot", onclick: (e) => update(files, e.currentTarget).catch(oops) }, h("span", {}, n === 1 ? "Update" : "Update all"))),
      undo && h("div", { className: "undo small" }, h("span", { className: "soft grow" }, `Updated ${names(undo.names)} ${ago(undo.at)}.`), h("button", { className: "link", onclick: (e) => busy(e.currentTarget, null, back) }, "Undo this update")));
    fill(status, state === "looking" ? "Checking for updates…" : state === "none" ? "" : state !== "done" ? "Could not check for updates." : n ? "" : list.length ? "Everything is up to date." : "");
    status.title = ["looking", "none", "done"].includes(state) ? "" : state;
  }
  function row(x) {
    const u = fresh[x.file], open = () => (x.project ? detail(x).catch(oops) : null);
    return h("div", { className: "item" + (x.on ? "" : " dim"), oncontextmenu: (e) => menu(e, [x.title, x.project && ["Details", "file", open], u && ["What is new", "spark", () => notes(x, u)], u && ["Update", "up", () => update([x.file]).catch(oops)], [x.on ? "Turn off" : "Turn on", x.on ? "stop" : "play", () => flick(x)], a.search && x.project && [x.held ? "Allow updates again" : "Stay on this version", "pin", () => call("addon_hold", { ...args, file: x.file, on: !x.held }).then(() => check(), oops)], ["Copy its file name", "copy", () => copy(x.file, "Copied.")], ["Show its folder", "folder", () => call("open_folder", { id: s.id })], null, ["Remove", "bin", () => drop(x).catch(oops), { bad: true }]].filter((i) => i !== false && i !== undefined)) },
      picture2(x.icon, x.title),
      h("div", { className: "grow" }, x.project ? h("button", { type: "button", className: "name cut", onclick: open }, x.title) : h("b", { className: "cut" }, x.title),
        h("p", { className: "cut" }, [x.on ? null : "Off", x.version || x.file, x.held && "updates paused", x.neededBy.length && `needed by ${names(x.neededBy)}`].filter(Boolean).join(" · ")),
        x.twin && h("p", { className: "warn small" }, "This is here twice. Remove the older one, or the server may not start."),
        x.misses.map((m) => h("p", { className: "warn small" }, `Needs ${m.title || m.id}, which is ${m.file ? "off" : "not here"}. `, m.file ? h("button", { className: "link", onclick: () => call("addon_toggle", { ...args, file: m.file }).then(later).then(refresh, oops) }, "Turn it on") : a.search && h("button", { className: "link", onclick: (e) => busy(e.currentTarget, null, () => find(m)) }, "Find it")))),
      u && h("button", { className: "link small", onclick: () => notes(x, u) }, "What is new"),
      u && h("button", { className: "btn slim", title: `${u.from} to ${u.to}`, "aria-label": `Update ${x.title} to ${u.to}`, onclick: (e) => update([x.file], e.currentTarget).catch(oops) }, h("span", {}, "Update")),
      h("input", { type: "checkbox", className: "switch", checked: x.on, "aria-label": `Use ${x.title}`, onchange: () => flick(x) }),
      h("button", { className: "btn sq bare", "aria-label": `Remove ${x.title}`, title: "Move to the Recycle Bin", onclick: (e) => busy(e.currentTarget, null, () => drop(x)) }, icon("bin")));
  }
  function drawMine() {
    const q = only.toLowerCase(), l = list.filter((x) => !q || (x.title + x.file).toLowerCase().includes(q));
    // What needs attention comes first, then what can be updated.
    const rank = (x) => (x.misses.length || x.twin ? 0 : fresh[x.file] ? 1 : 2);
    l.sort((x, y) => rank(x) - rank(y));
    sift.hidden = list.length < 9;
    fill(mine, l.length ? l.map(row) : h("p", { className: "blank" }, list.length ? "None of yours match that." : a.search ? `No ${what}s yet. Add one below and Kiln picks the version that fits. You can also drop files anywhere on this window.` : `No ${what}s yet. Add files you downloaded.`));
    fill(count, list.length ? `${plural(list.length, what)}${list.some((x) => !x.on) ? `, ${list.filter((x) => !x.on).length} off` : ""}` : "");
  }
  const card = (x) => {
    const m = has(x.project);
    return h("div", { className: "item find", onclick: (e) => { if (!e.target.closest("button")) detail(x).catch(oops); } }, picture2(x.icon, x.title), h("div", { className: "grow" }, h("button", { type: "button", className: "name cut", onclick: () => detail(x).catch(oops) }, x.title), h("p", {}, x.about), h("p", { className: "small meta" }, `${short.format(x.downloads)} downloads`)),
      m ? h("span", { className: "small soft" }, m.on ? "Added" : "Off") : h("button", { className: "btn slim", "aria-label": `Add ${x.title}`, onclick: (e) => add(x, e.currentTarget).catch(oops) }, h("span", {}, "Add")));
  };
  function drawHits() { if (hits.length) fill(found, hits.map(card)); }
  async function search(next) {
    if (!a.search) return;
    const me = ++turn;
    if (!next) { hits = []; fill(more); fill(found, Array.from({ length: 6 }, () => h("div", { className: "item bone", "aria-hidden": "true" }))); fill(total, "Looking on Modrinth…"); }
    try {
      const v = await call("addon_search", { ...args, ask: { ...f, from: next ? hits.length : 0 } });
      if (me !== turn || !here()) return;
      const known = new Set(hits.map((x) => x.project)), got = v.hits.filter((x) => !known.has(x.project));
      hits.push(...got);
      if (next) found.append(...got.map(card)); else fill(found, hits.map(card));
      fill(total, hits.length ? `${v.total.toLocaleString()} fit this server` : "");
      if (!hits.length) fill(found, h("p", { className: "blank", style: { "grid-column": "1 / -1" } }, `Nothing for ${s.game ? "Minecraft " + s.game : kindOf(s).name} matches that. Try fewer words${f.kind ? " or another kind" : ""}.`));
      fill(more, v.hits.length === 24 && hits.length < v.total && h("button", { className: "btn", onclick: (e) => busy(e.currentTarget, "Loading…", () => search(true)) }, "Show more"));
    } catch (e) {
      if (me !== turn || !here()) return;
      if (next) return oops(e);
      fill(total); fill(found, h("div", { className: "blank", style: { "grid-column": "1 / -1" } }, h("p", {}, String(e)), h("button", { className: "btn", onclick: () => search() }, "Try again")));
    }
  }
  const box = h("section", { className: "stack" });
  function drawFind() {
    const kinds = segment(KINDS, f.kind, (k) => { f.kind = k; search(); }, "Kind");
    kinds.classList.add("chips");
    fill(box, h("div", { className: "head" }, h("div", {}, h("h2", {}, `Find more ${what}s`), total), h("div", { className: "row" },
      choose(SORTS, f.sort, (v) => { f.sort = v; search(); }, { "aria-label": "Sort by", style: { width: "auto" } }),
      h("input", { type: "search", placeholder: "Search by name or idea", "aria-label": `Search ${what}s`, value: f.query, style: { width: "250px" }, oninput: (e) => { f.query = e.target.value.trim(); clearTimeout(wait); wait = setTimeout(search, 300); } }))), kinds, found, more);
  }
  const count = h("span", {}), status = h("span", { role: "status" });
  const sift = h("input", { type: "search", hidden: true, placeholder: `Find in your ${what}s`, "aria-label": `Find in your ${what}s`, style: { width: "210px" }, oninput: (e) => { only = e.target.value.trim(); drawMine(); } });
  const root = h("div", { className: "page" },
    all.length > 1 && h("div", { className: "seg", style: { "justify-self": "start" } }, all.map((x) => h("button", { "aria-pressed": String(x === a), onclick: () => { picked[s.id] = x.what; tabAddons(); } }, x.what === "mod" ? "Mods" : "Plugins"))),
    h("div", { className: "head" }, h("div", {}, h("h2", {}, `Your ${what}s`), h("p", { className: "dots" }, count, status)), h("div", { className: "row" }, sift,
      a.search && h("button", { className: "btn", onclick: (e) => busy(e.currentTarget, "Checking…", () => check(true)) }, icon("redo"), "Check for updates"),
      h("button", { className: "btn", onclick: async () => { const files = await call("pick", { what: "addons" }).catch((e) => (oops(e), [])); if (files.length) call("addon_files", { ...args, files }).then(() => { toast("Added."); later(); after(); }, oops); } }, icon("plus"), "Add files"))),
    news, mine, a.search && box);
  fill(ui.body, root);
  if (a.search) drawFind();
  await refresh();
  if (here()) { search(); check(); }
}
