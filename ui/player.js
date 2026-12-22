// One player: who they are, what they carry, what they have done, and things to do for them or for the world.
import { S, isUp, kindOf, now, put, reloadServers, go, ui } from "./app.js";
import { $, ago, busy, call, choose, enter, face, fill, flip, h, icon, menu, oops, plural, segment, sheet, size, toast, undone } from "./kit.js";
import { whileOff } from "./addons.js";
import { follow } from "./make.js";
import { pickTab } from "./tabs.js";

const nice = (id) => (id.split(":").pop() || id).replace(/[_/]/g, " ").replace(/\b\w/g, (c) => c.toUpperCase());
const q = (n) => (n.includes(" ") ? `"${n}"` : n);
const num = (n) => Math.round(n).toLocaleString();
export const played = (n) => (n < 3600 ? plural(Math.max(1, Math.round(n / 60)), "minute") : `${+(n / 3600).toFixed(n < 36000 ? 1 : 0)} hours`);
const far = (cm) => (cm < 100000 ? `${num(cm / 100)} blocks` : `${(cm / 100000).toFixed(cm < 1e6 ? 1 : 0)} km`);
const WORLDS = { "minecraft:overworld": "Overworld", "minecraft:the_nether": "The Nether", "minecraft:the_end": "The End" };
const world = (w) => WORLDS[w] || nice(w);

// ---- pictures: skins and items --------------------------------------------------------

const skins = new Map();
/** Their skin as a picture, or null. Asked for once, unless it is switched off. */
export const skinOf = (id, who) => { if (localStorage.skins === "off") return Promise.resolve(null); const k = id + "\n" + who; if (!skins.has(k)) skins.set(k, call("player_skin", { id, who }).catch(() => null)); return skins.get(k); };
/** The front of their head. Until it arrives, and for players without a skin, their first letter. */
export function avatar(id, who, big = 38) {
  const el = face(who);
  if (big !== 38) { el.style.width = el.style.height = big + "px"; el.style.fontSize = big * .42 + "px"; }
  skinOf(id, who).then((url) => {
    if (!url) return;
    const k = big / 8;
    el.textContent = ""; el.classList.add("head1");
    el.append(h("i", { style: { "background-image": `url("${url}")`, "background-size": `${64 * k}px`, "background-position": `${-8 * k}px ${-8 * k}px` } }), h("i", { style: { "background-image": `url("${url}")`, "background-size": `${64 * k}px`, "background-position": `${-40 * k}px ${-8 * k}px` } }));
  });
  return el;
}

/** The whole player, built from their skin. Drag to turn. */
function figure(url) {
  const K = 7, box = h("div", { className: "figure", title: "Drag to turn", "aria-hidden": "true" }), body = h("div", { className: "body3" });
  const img = new Image();
  img.onload = () => {
    const c = new OffscreenCanvas(64, 64).getContext("2d"); c.drawImage(img, 0, 0);
    const old = img.naturalHeight === 32, arm = !old && c.getImageData(54, 20, 1, 1).data[3] === 0 ? 3 : 4;
    // [where, size, place on the skin, its second layer]
    const parts = [[[0, -12, 0], [8, 8, 8], [0, 0], [32, 0]], [[0, 0, 0], [8, 12, 4], [16, 16], old ? null : [16, 32]], [[-(4 + arm / 2), 0, 0], [arm, 12, 4], [40, 16], old ? null : [40, 32]], [[4 + arm / 2, 0, 0], [arm, 12, 4], old ? [40, 16] : [32, 48], old ? null : [48, 48]], [[-2, 12, 0], [4, 12, 4], [0, 16], old ? null : [0, 32]], [[2, 12, 0], [4, 12, 4], old ? [0, 16] : [16, 48], old ? null : [0, 48]]];
    for (const [at, dim, skin, over] of parts) for (const [uv, grow] of [[skin, 0], [over, .5]]) {
      if (!uv) continue;
      const [w, t, d] = dim, [u, v] = uv, y = dim[1] === 8 ? at[1] + 2 : at[1];
      const part = h("div", { className: "part3", style: { transform: `translate3d(${at[0] * K}px, ${y * K}px, 0) scale3d(${1 + grow * 2 / w}, ${1 + grow * 2 / t}, ${1 + grow * 2 / d})` } });
      for (const [x, z, sw, sh, turn, off] of [[u + d, v + d, w, t, "", d / 2], [u + d * 2 + w, v + d, w, t, "rotateY(180deg)", d / 2], [u, v + d, d, t, "rotateY(-90deg)", w / 2], [u + d + w, v + d, d, t, "rotateY(90deg)", w / 2], [u + d, v, w, d, "rotateX(90deg)", t / 2], [u + d + w, v, w, d, "rotateX(-90deg)", t / 2]])
        part.append(h("i", { style: { width: sw * K + "px", height: sh * K + "px", margin: `${-sh * K / 2}px ${-sw * K / 2}px`, transform: `${turn} translateZ(${off * K}px)`, "background-image": `url("${url}")`, "background-size": `${64 * K}px`, "background-position": `${-x * K}px ${-z * K}px` } }));
      body.append(part);
    }
  };
  img.src = url;
  let turn = -28, tip = -7; const put = () => (body.style.transform = `rotateX(${tip}deg) rotateY(${turn}deg)`); put();
  box.onpointerdown = (e) => { box.setPointerCapture(e.pointerId); let x = e.clientX, y = e.clientY; box.onpointermove = (m) => { turn += (m.clientX - x) * .7; tip = Math.max(-35, Math.min(25, tip - (m.clientY - y) * .4)); x = m.clientX; y = m.clientY; put(); }; };
  box.onpointerup = box.onpointercancel = () => (box.onpointermove = null);
  box.append(body);
  return box;
}

const looks = new Map(); let wanted = new Map(), soon = 0;
/** Pictures are asked for together, a moment later, however many appear at once. */
function picture(id, item, el) {
  const k = id + "\n" + item;
  const show = (url) => { if (url) { el.textContent = ""; el.append(h("img", { src: url, alt: "", draggable: false })); } };
  if (looks.has(k)) return show(looks.get(k));
  if (!wanted.has(k)) wanted.set(k, []);
  wanted.get(k).push(show);
  soon ||= setTimeout(async () => {
    const all = wanted; wanted = new Map(); soon = 0;
    const by = {}; for (const k of all.keys()) { const [id, item] = k.split("\n"); (by[id] ||= []).push(item); }
    for (const [id, items] of Object.entries(by)) for (let i = 0; i < items.length; i += 60) {
      const some = items.slice(i, i + 60), got = await call("items_look", { id, ids: some }).catch(() => ({}));
      for (const x of some) { looks.set(id + "\n" + x, got[x] || null); for (const f of all.get(id + "\n" + x)) f(got[x]); }
    }
  }, 16);
}
const pic = (id, item, name) => { const el = h("span", { className: "thing", "aria-hidden": "true" }, h("em", {}, (name || nice(item))[0])); picture(id, item, el); return el; };

function slot(id, x, label) {
  if (!x) return h("div", { className: "slot", title: label || null });
  const about = [x.called ? `“${x.called}”` : "", x.name + (x.count > 1 ? ` × ${x.count}` : ""), ...x.magic, x.worn ? `Used ${plural(x.worn, "time")}` : ""].filter(Boolean);
  return h("div", { className: "slot full" + (x.magic.length ? " magic" : ""), tabIndex: 0, role: "img", "aria-label": about.join(", "), "data-tip": about.join("\n"), onpointerenter: tip, onfocus: tip, onpointerleave: untip, onblur: untip }, pic(id, x.id, x.name), x.count > 1 && h("b", {}, x.count));
}
const untip = () => $("#tip")?.remove();
function tip(e) {
  untip();
  const r = e.currentTarget.getBoundingClientRect(), t = h("div", { id: "tip" }, e.currentTarget.dataset.tip.split("\n").map((l, i) => h("span", { className: i ? "soft" : "" }, l)));
  document.body.append(t);
  t.style.left = Math.max(6, Math.min(innerWidth - t.offsetWidth - 6, r.x + r.width / 2 - t.offsetWidth / 2)) + "px";
  t.style.top = (r.y - t.offsetHeight - 8 > 46 ? r.y - t.offsetHeight - 8 : r.bottom + 8) + "px";
}

// ---- doing things ------------------------------------------------------------------------

const act = (id, who, what, args = {}) => call("player_act", { id, who, what, with: args });
const EFFECTS = [["night_vision", "See in the dark"], ["water_breathing", "Breathe under water"], ["fire_resistance", "Fire can't hurt"], ["speed", "Run faster"], ["jump_boost", "Jump higher"], ["resistance", "Take less damage"], ["invisibility", "Be invisible"], ["slow_falling", "Fall slowly"], ["haste", "Dig faster"]];
const COMMON = "bread cooked_beef golden_apple golden_carrot torch coal charcoal iron_ingot gold_ingot copper_ingot diamond emerald lapis_lazuli redstone netherite_ingot ender_pearl oak_log oak_planks spruce_log birch_log cobblestone stone stone_bricks glass sand gravel dirt obsidian crafting_table furnace chest ender_chest shulker_box anvil enchanting_table bookshelf ladder bucket water_bucket lava_bucket iron_pickaxe diamond_pickaxe netherite_pickaxe diamond_axe diamond_shovel iron_sword diamond_sword netherite_sword bow crossbow arrow shield trident iron_helmet iron_chestplate iron_leggings iron_boots diamond_helmet diamond_chestplate diamond_leggings diamond_boots elytra firework_rocket totem_of_undying experience_bottle name_tag saddle lead compass clock map spyglass fishing_rod shears flint_and_steel tnt rail powered_rail minecart string leather paper book slime_ball gunpowder bone_meal wheat_seeds carrot potato".split(" ").map((n) => ["minecraft:" + n, nice(n)]);
const KITS = [["starter", "Starter", "Stone tools, bread, torches, a bed"], ["miner", "Miner", "Iron tools, torches, food, a chest"], ["fighter", "Fighter", "Iron armour, a sword, a bow, food"], ["builder", "Builder", "Stacks of wood, stone and glass"]];
const books = new Map();

export function giveItems(id, who, after, full) {
  if (!books.has(id)) books.set(id, call("items_all", { id }).then((l) => (l.length ? l : COMMON), () => COMMON));
  let count = 1, all = COMMON, at = 0, shown = 60;
  return sheet(`Give ${who} something`, (end) => {
    const said = h("span", { className: "grow small", role: "status" }), list = h("div", { className: "things", role: "listbox", "aria-label": "Items" }), many = h("input", { type: "number", min: 1, max: 640, value: 1, "aria-label": "How many", oninput: () => { count = Math.max(1, Math.min(640, +many.value || 1)); for (const b of quick.children) b.setAttribute("aria-pressed", String(+b.textContent === count)); } });
    const quick = segment([[1, "1"], [16, "16"], [64, "64"]], 1, (n) => { count = n; many.value = n; }, "How many");
    const give = async (btn, words, what, args) => { btn.disabled = true; try { await act(id, who, what, args); fill(said, h("span", { style: { color: "var(--ok)" } }, `${who} got ${words}.${full?.() ? " Their inventory is full, so it may lie at their feet." : ""}`)); after?.(); } catch (e) { fill(said, h("span", { style: { color: "var(--bad)" } }, String(e?.message || e))); } finally { btn.disabled = false; } };
    const draw = () => {
      const text = find.value.trim().toLowerCase(), words = text.split(/\s+/).filter(Boolean);
      const fits = words.length ? all.map(([i, n]) => { const s = `${n} ${i}`.toLowerCase(); return words.every((w) => s.includes(w)) ? [n.toLowerCase() === text ? 0 : n.toLowerCase().startsWith(text) ? 1 : 2, i, n] : null; }).filter(Boolean).sort((a, b) => a[0] - b[0] || a[2].length - b[2].length).map((x) => x.slice(1)) : all === COMMON ? all : [...COMMON.filter((c) => known.has(c[0])).slice(0, 30), ...all];
      const typed = /^[a-z0-9_.-]+:[a-z0-9_./-]+$/.test(text) && !fits.some((f) => f[0] === text) ? [[text, text]] : [];
      const rows = [...typed, ...fits];
      fill(list, rows.length ? rows.slice(0, shown).map(([i, n]) => h("button", { type: "button", role: "option", title: i, onclick: (e) => give(e.currentTarget, count > 1 ? `${count} × ${n}` : n, "give", { item: i, count }) }, pic(id, i, n), h("span", {}, n))) : h("p", { className: "blank" }, "Nothing is called that. For an item from a mod, type its full name, like create:wrench."), rows.length > shown && h("button", { type: "button", className: "more1", onclick: () => { shown += 90; draw(); } }, `Show more (${(rows.length - shown).toLocaleString()} left)`));
    };
    const find = h("input", { type: "search", placeholder: "Search every item", "aria-label": "Search every item", spellcheck: false, oninput: () => { clearTimeout(at); at = setTimeout(() => { shown = 60; list.scrollTop = 0; draw(); }, 60); } });
    let known = new Set(COMMON.map((c) => c[0]));
    books.get(id).then((l) => { all = l; known = new Set(l.map((x) => x[0])); draw(); });
    draw(); setTimeout(() => find.focus(), 0);
    return [h("div", { className: "kits" }, KITS.map(([k, t, d]) => h("button", { type: "button", onclick: (e) => give(e.currentTarget, `the ${t.toLowerCase()} kit`, "kit", { kit: k }) }, h("b", {}, t), h("span", {}, d)))),
      h("div", { className: "row nowrap" }, h("div", { className: "grow" }, find), quick, h("div", { style: { width: "84px" } }, many)), list,
      h("div", { className: "ends" }, said, h("button", { className: "btn", onclick: () => end() }, "Done"))];
  }, "min(760px, 94vw)");
}

function moveThem(id, who, p) {
  const others = (now()?.players || []).filter((n) => n !== who), java = kindOf(now()).family === "java";
  return sheet(`Move ${who}`, (end) => {
    const go = (btn, job, said) => busy(btn, null, async () => { await job(); end(true); toast(said); });
    const row = (el, t, d, job, said) => h("button", { type: "button", className: "choice", onclick: (e) => go(e.currentTarget, job, said) }, el, h("span", { className: "grow" }, h("b", {}, t), d && h("span", {}, d)), icon("next"));
    const box = (l, v) => h("label", { className: "field" }, l, h("input", { type: "number", value: v ?? "", step: "any", required: true })), at = p?.now?.at || [], [x, y, z] = [box("X", at[0] && Math.round(at[0])), box("Height", at[1] && Math.round(at[1])), box("Z", at[2] && Math.round(at[2]))];
    let w = p?.now?.world || "minecraft:overworld";
    const died = p?.now?.died;
    return [h("div", { className: "choices" },
      row(icon("home"), "To the start of the world", "Where new players appear", () => act(id, who, "spawn"), `${who} is at the start.`),
      died && row(icon("pin"), "To where they last died", `${world(died.world)}, ${died.at.join(", ")}`, () => act(id, who, "place", { world: died.world, at: died.at }), `${who} is where they last died.`),
      others.flatMap((o) => [row(avatar(id, o, 30), `To ${o}`, "", () => act(id, who, "to", { to: o }), `${who} is with ${o}.`), row(avatar(id, o, 30), `Bring ${o} here`, "", () => act(id, o, "to", { to: who }), `${o} is with ${who}.`)])),
    h("form", { className: "stack", onsubmit: (e) => { e.preventDefault(); const v = [x, y, z].map((f) => +$("input", f).value); go(e.submitter, () => act(id, who, "place", { world: w, at: v }), `${who} is at ${v.join(", ")}.`); } },
      h("div", { className: "form", style: { "grid-template-columns": java ? "1.5fr 1fr 1fr 1fr" : "1fr 1fr 1fr", gap: "10px" } }, java && h("label", { className: "field" }, "World", choose([...new Set([...Object.keys(WORLDS), w])].map((k) => [k, world(k)]), w, (v) => (w = v))), x, y, z),
      h("div", { className: "ends" }, h("button", { type: "button", className: "btn", onclick: () => end() }, "Cancel"), h("button", { className: "btn hot" }, "Move to this place")))];
  }, "min(560px, 94vw)");
}
function sayTo(id, who) {
  const i = h("input", { type: "text", maxLength: 200, placeholder: who ? `Only ${who} sees it` : "Everyone sees it" });
  return sheet(who ? `Message ${who}` : "Say to everyone", (end) => h("form", { className: "stack", onsubmit: (e) => { e.preventDefault(); busy(e.submitter, null, async () => { await act(id, who || "", who ? "tell" : "say", { text: i.value }); end(); toast("Sent."); }); } }, i, h("div", { className: "ends" }, h("button", { type: "button", className: "btn", onclick: () => end() }, "Cancel"), h("button", { className: "btn hot" }, "Send"))));
}
/** Everything that can be done to somebody. `after` runs when something about them may have changed. */
export function moreFor(e, who, p, after = () => {}) {
  const s = now(), id = s.id, bedrock = s.kind.startsWith("bedrock"), on = s.phase === "running", here = on && s.players.includes(who), guests = bedrock ? "allowlist" : "whitelist";
  const send = (command, said) => call("send", { id, command }).then(() => { if (said) toast(said); setTimeout(after, 700); });
  const doit = (what, args, said) => () => act(id, who, what, args).then(() => { toast(said); after(); });
  const ban = () => send(`ban ${q(who)}`).then(() => undone(`${who} is banned.`, () => send(`pardon ${q(who)}`, `${who} can come back.`)));
  menu(e, [who, !p && ["Open profile", "name", () => openPlayer(who)],
    here && ["Give items…", "box", () => giveItems(id, who, after)], here && ["Heal and feed", "spark", doit("heal", {}, `${who} is healed and fed.`)], here && ["Move to…", "fly", () => moveThem(id, who, p).then((x) => x && after())], here && ["Message…", "pen", () => sayTo(id, who)],
    here && ["Survival mode", "play", doit("mode", { mode: "survival" }, `${who} is in survival mode.`)], here && ["Creative mode", "play", doit("mode", { mode: "creative" }, `${who} is in creative mode.`)], null,
    p?.op ? ["Take away operator", "crown", () => send(`deop ${q(who)}`, `${who} can no longer use commands.`), { off: !on }] : ["Make operator", "crown", () => send(`op ${q(who)}`, `${who} can use commands.`), { off: !on }],
    p?.guest ? ["Take off guest list", "minus", () => send(`${guests} remove ${q(who)}`, `${who} is off the guest list.`), { off: !on }] : ["Add to guest list", "plus", () => send(`${guests} add ${q(who)}`, `${who} is on the guest list.`), { off: !on }],
    ["Copy name", "copy", () => navigator.clipboard.writeText(who).then(() => toast("Name copied."))], null,
    here && ["Kick", "out", () => send(`kick ${q(who)}`, `${who} was sent out. They can come back.`)],
    !bedrock && (p?.banned ? ["Let them back in", "tick", () => send(`pardon ${q(who)}`, `${who} can come back.`), { off: !on }] : ["Ban", "close", ban, { bad: true, off: !on }])]);
}
/** The buttons for the world itself. */
export function worldCard(s) {
  const id = s.id, java = kindOf(s).family === "java", say = { time: { dawn: "It is dawn.", day: "It is day.", noon: "It is noon.", dusk: "It is dusk.", night: "It is night." }, weather: { clear: "The sky is clear.", rain: "It is raining.", thunder: "A storm is on." } };
  const set = (what, all) => h("div", { className: "seg", role: "group", "aria-label": what === "time" ? "Time of day" : "Weather" }, all.map(([v, t]) => h("button", { onclick: (e) => busy(e.currentTarget, null, () => act(id, "", what, { [what]: v }).then(() => toast(say[what][v]))) }, t)));
  const rules = h("div", { className: "rules", hidden: true });
  if (java) call("world_rules", { id }).then((r) => {
    const all = [["keep_inventory", "Keep items on death", "Nobody loses their things."], ["mob_griefing", "Monsters can break blocks", "Turn off to protect builds from creepers."], ["advance_time", "Time moves on", "Turn off to stay at this time of day."]].filter(([k]) => k in r);
    fill(rules, all.map(([k, t, d]) => flip(t, d, r[k], (on, el) => act(id, "", "rule", { rule: k, on }).then(() => toast("Saved."), (e) => { el.checked = !on; oops(e); })))); rules.hidden = !all.length;
  }, () => {});
  return h("section", { className: "card stack" }, h("div", { className: "row" }, h("h3", { className: "grow" }, "The world"), h("button", { className: "btn slim", onclick: () => sayTo(id) }, icon("pen"), "Say to everyone")),
    h("div", { className: "row", style: { gap: "12px 22px" } }, h("div", { className: "row nowrap" }, h("span", { className: "small soft" }, "Time"), set("time", [["dawn", "Dawn"], ["day", "Day"], ["noon", "Noon"], ["dusk", "Dusk"], ["night", "Night"]])), h("div", { className: "row nowrap" }, h("span", { className: "small soft" }, "Weather"), set("weather", [["clear", "Clear"], ["rain", "Rain"], ["thunder", "Storm"]]))), rules);
}

// ---- the profile -----------------------------------------------------------------------------

export function openPlayer(who) { S.who = { id: S.open, who }; pickTab("players"); $("#main").scrollTop = 0; }

const bar = (label, v, max, tone, pic1) => h("div", { className: "gauge1" }, h("div", { className: "row small", style: { "justify-content": "space-between" } }, h("span", {}, pic1, label), h("b", {}, `${Math.ceil(v)} of ${max}`)), h("div", { className: "bar", role: "img", "aria-label": `${label}: ${Math.ceil(v)} of ${max}` }, h("i", { style: { "--v": Math.min(100, (v / max) * 100) + "%", background: tone } })));
const MODES = { survival: "Survival", creative: "Creative", adventure: "Adventure", spectator: "Spectator" };

export function profile(who, still, back) {
  const s0 = now(), id = s0.id, java = kindOf(s0).family === "java";
  const figureBox = h("div", { className: "stand" }, h("div", { className: "face huge" }, who[0].toUpperCase())), name = h("div", { className: "grow" }), tools = h("div", { className: "row" }), left = h("div", { className: "stack", style: { gap: "var(--gap)" } }), right = h("aside", { className: "stack", style: { gap: "var(--gap)" } }), fresh = h("button", { className: "btn slim", onclick: () => busy(fresh, "Reading…", () => load(true)) }, icon("redo"), "Refresh");
  let p = null, bag = "bag", timer = 0;
  figureBox.firstChild.replaceWith(face(who)); figureBox.firstChild.classList.add("huge");
  skinOf(id, who).then((url) => { if (url) fill(figureBox, figure(url)); });
  const alive = () => still(id, "players") && S.who?.who === who, on = () => now()?.phase === "running" && now().players.includes(who);
  // The server writes players down now and then. Ask it to do so first, so this shows what is true now.
  const load = async (ask) => { const v = await call("player", { id, who, fresh: !!ask && on() }); if (!alive()) return; p = v; draw(); };
  const after = () => { clearTimeout(timer); timer = setTimeout(() => alive() && load(true).catch(() => {}), 350); };
  const press = (words, pic1, what, args, said, hot) => h("button", { className: "btn" + (hot ? " hot" : ""), disabled: !on(), onclick: (e) => busy(e.currentTarget, null, () => act(id, who, what, args).then(() => { toast(said); after(); })) }, icon(pic1), words);
  function top() {
    const here = on(), chips = [p?.op && ["Operator", "crown"], p?.guest && ["Guest list", "tick"], p?.banned && ["Banned", "close", "bad"]].filter(Boolean);
    fill(name, h("h1", { className: "cut" }, who), h("div", { className: "meta" }, h("span", { className: "state " + (here ? "running" : "") }, h("i", { className: "dot" }), here ? "Playing now" : p?.last ? `Last on ${ago(p.last)}` : "Not on right now"), here && p?.now?.mode && h("span", {}, MODES[p.now.mode]), chips.map(([t, i, bad]) => h("span", { className: "chip " + (bad || "") }, icon(i), t))),
      p?.banned && p.why && h("p", { className: "small soft" }, `Reason: ${p.why}`),
      p && h("p", { className: "small soft" }, p.visits ? `Played ${played(p.secs)} in ${plural(p.visits, "visit")}. First seen ${ago(p.first)}.` : "Kiln has not seen them join yet."));
    fill(tools, h("button", { className: "btn hot", disabled: !here, onclick: () => giveItems(id, who, after, () => Object.keys(p?.now?.bag || {}).length >= 36) }, icon("box"), "Give items"), press("Heal and feed", "spark", "heal", {}, `${who} is healed and fed.`), h("button", { className: "btn", disabled: !here, onclick: () => moveThem(id, who, p).then((x) => x && after()) }, icon("fly"), "Move"),
      h("button", { className: "btn", onclick: (e) => moreFor(e, who, p || {}, after) }, "More", h("span", { className: "turn" }, icon("next"))), !here && h("span", { className: "small soft" }, now()?.phase === "running" ? `These work when ${who} is on.` : "These work when the server is running."));
  }
  function draw() {
    top();
    const n = p.now, d = p.did, g = p.goals;
    untip();
    if (!java) return fill(left, h("section", { className: "card" }, h("p", { className: "soft" }, "Bedrock servers keep what players carry in a file only Minecraft can read, so Kiln shows the basics here.")));
    if (!n) return fill(left, h("section", { className: "card stack" }, h("h2", {}, "Nothing saved yet"), h("p", { className: "soft" }, on() ? "The server writes down what they carry within a few minutes, or right away when you press Refresh." : "Their things show up here after they have played on this server."), on() && fresh));
    const W = n.worn, cells = (from, to) => Array.from({ length: to - from }, (_, i) => slot(id, n.bag[from + i])), empty = !Object.keys(n.bag).length && !Object.keys(W).length;
    const inv = h("div", { className: "inv" }, bag === "ender" ? h("div", { className: "nine" }, Array.from({ length: 27 }, (_, i) => slot(id, n.ender[i]))) : [h("div", { className: "wear" }, slot(id, W.head, "Helmet"), slot(id, W.chest, "Chestplate"), slot(id, W.legs, "Leggings"), slot(id, W.feet, "Boots"), slot(id, W.offhand, "Other hand")), h("div", { className: "stack", style: { gap: "10px" } }, h("div", { className: "nine" }, cells(9, 36)), h("div", { className: "nine hotbar" }, cells(0, 9).map((c, i) => { if (i === n.hand) c.classList.add("hand"); return c; })))]);
    const count = Object.keys(n.ender).length;
    fill(left, h("section", { className: "card stack" }, h("div", { className: "row" }, h("h2", { className: "grow" }, "Carrying"), segment([["bag", "Inventory"], ["ender", count ? `Ender chest (${count})` : "Ender chest"]], bag, (v) => { bag = v; draw(); }, "What to show")), inv,
        h("div", { className: "row small soft" }, h("span", { className: "grow" }, empty && bag === "bag" ? "Carrying nothing. " : "", `As of ${ago(n.saved)}.`), on() && fresh)),
      d && h("section", { className: "card stack" }, h("h2", {}, "What they have done"), h("div", { className: "tiles1" }, [[num(d.mined), "Blocks mined"], [far(d.cm), "Travelled"], [num(d.mobs), "Monsters and animals killed"], [num(d.deaths), d.deaths === 1 ? "Death" : "Deaths"], [num(d.players), "Players killed"], [num(d.jumps), "Jumps"]].map(([v, t]) => h("div", {}, h("b", {}, v), h("span", {}, t)))),
        h("div", { className: "tops" }, [["Mined most", d.mines, 1], ["Made most", d.makes, 1], ["Killed most", d.kills], ["Killed by", d.killers]].filter((x) => x[1].length).map(([t, l, item]) => h("div", {}, h("h3", {}, t), h("ol", {}, l.slice(0, 5).map((x) => h("li", {}, item && pic(id, x.id, x.name), h("span", { className: "grow cut" }, x.name), h("b", {}, num(x.n))))))))));
    const place = (label, w, at, i) => h("div", { className: "place" }, h("div", { className: "grow" }, h("span", { className: "small soft" }, label), h("b", {}, world(w)), h("span", { className: "small mono" }, at.map((v) => Math.floor(v)).join(", "))), h("button", { className: "btn slim", onclick: () => { S.spot = { id, world: w, at }; pickTab("map"); } }, icon(i), "On map"));
    fill(right, h("section", { className: "card stack" }, h("h2", {}, on() ? "Right now" : "When they left"), bar("Health", n.health ?? 20, Math.max(20, Math.ceil(n.health || 0)), "#e5604d"), bar("Food", n.food ?? 20, 20, "#d99a45"), h("div", { className: "gauge1" }, h("div", { className: "row small", style: { "justify-content": "space-between" } }, h("span", {}, "Experience"), h("b", {}, `Level ${n.level || 0}`)), h("div", { className: "bar" }, h("i", { style: { "--v": (n.xp || 0) * 100 + "%", background: "#5fae4f" } })))),
      h("section", { className: "card stack" }, h("h2", {}, "Where"), n.at && place(on() ? "Is at" : "Left from", n.world, n.at, "map"), n.died && place("Last died at", n.died.world, n.died.at, "pin")),
      on() && h("section", { className: "card stack" }, h("h2", {}, "Change"), h("div", { className: "field" }, "Game mode", choose(Object.entries(MODES), n.mode, (m) => act(id, who, "mode", { mode: m }).then(() => { toast(`${who} is in ${MODES[m].toLowerCase()} mode.`); after(); }, oops), { "aria-label": "Game mode" })),
        h("div", { className: "field" }, "Experience levels", h("div", { className: "row" }, [1, 5, 30].map((v) => press(`+${v}`, "plus", "xp", { levels: v }, `${who} got ${plural(v, "level")}.`)))),
        h("div", { className: "field" }, "Power for 10 minutes", h("div", { className: "row nowrap" }, choose([["", "Pick one"], ...EFFECTS], "", (v, el) => v && act(id, who, "effect", { effect: v }).then(() => toast(`${who} has it for 10 minutes.`), oops)), h("button", { className: "btn", onclick: (e) => busy(e.currentTarget, null, () => act(id, who, "clear").then(() => toast("All powers are gone."))) }, "Clear")))),
      g && g.done > 0 && h("section", { className: "card stack" }, h("div", { className: "row" }, h("h2", { className: "grow" }, "Goals reached"), h("b", {}, g.done)), h("ul", { className: "goals" }, g.last.slice(0, 5).map((x) => h("li", {}, icon("tick"), h("div", {}, h("b", {}, x.name), x.text && h("p", { className: "small soft" }, x.text)))))));
  }
  top();
  let was = on(), run = s0.phase;
  ui.update = (s) => { if (on() !== was || run !== s.phase) { was = on(); run = s.phase; if (p) draw(); else top(); if (was) after(); else setTimeout(() => alive() && load().catch(() => {}), 1200); } };
  load().then(() => on() && load(true)).catch(oops);
  return [h("button", { className: "btn bare slim back1", onclick: back }, h("span", { className: "flipx" }, icon("next")), "All players"), h("section", { className: "card who1" }, figureBox, h("div", { className: "grow stack", style: { gap: "16px" } }, name, tools)), h("div", { className: "sides" }, left, right)];
}

// ---- a copy of a server --------------------------------------------------------------------------

export async function copyServer(s) {
  if (["starting", "stopping", "left"].includes(s.phase)) return oops("Wait until the server has finished starting or stopping.");
  const proxy = kindOf(s).family === "proxy"; let room = null, all = true;
  const plan = await sheet(`Make a copy of ${s.name}`, (end) => {
    const base = s.name.replace(/ \(test( \d+)?\)$/, "").slice(0, 30), free = (n) => { const t = `${base} (test${n > 1 ? ` ${n}` : ""})`; return S.servers.some((x) => x.name === t) ? free(n + 1) : t; };
    const name = h("input", { type: "text", maxLength: 40, value: free(1), spellcheck: false, required: true }), note = h("p", { className: "note", hidden: true }), sizes = [h("small", {}, "…"), h("small", {}, "…")], yes = h("button", { className: "btn hot" }, icon("copy"), "Make the copy");
    const check = () => { if (!room) return; const need = room[all ? 0 : 1], bad = room[2] < need + 1.1e9; note.hidden = !bad; note.textContent = `This needs ${size(need)}, and the drive has ${size(room[2])} free.`; yes.disabled = bad; };
    const pick = (v, t, d, el) => h("button", { type: "button", role: "radio", "aria-checked": String(v === all), onclick: (e) => { all = v; for (const b of e.currentTarget.parentElement.children) b.setAttribute("aria-checked", String(b === e.currentTarget)); check(); } }, h("b", {}, t), h("span", {}, d), el);
    call("copy_size", { id: s.id }).then((r) => { room = r; sizes[0].textContent = size(r[0]); sizes[1].textContent = size(r[1]); check(); }, () => sizes.forEach((x) => (x.textContent = "")));
    return h("form", { className: "stack", onsubmit: (e) => { e.preventDefault(); if (name.value.trim()) end({ name: name.value.trim(), world: all }); } }, h("p", {}, "Try new mods, settings or a new Minecraft version on the copy. The real server stays exactly as it is."),
      h("label", { className: "field" }, "Name of the copy", name), !proxy && h("div", { className: "two1", role: "radiogroup", "aria-label": "What to copy" }, pick(true, "Everything", "The same world, players, mods and settings", sizes[0]), pick(false, "With a new world", "Mods and settings, but a fresh world", sizes[1])), note,
      h("p", { className: "small soft" }, `The copy gets its own port. ${[s.tunnel?.on && "internet link", s.discord?.hasUrl && "Discord posts", s.crossplay?.on && "Bedrock play", (s.tasks?.some((t) => t.on) || s.backupHours > 0) && "schedules"].filter(Boolean).length ? "Its internet link, Discord posts, Bedrock play and schedules start switched off. " : ""}Backups are not copied.${(kindOf(s).addons || []).length ? " A plugin or mod that uses its own port or an outside account may clash if both run at once." : ""}`),
      h("div", { className: "ends" }, h("button", { type: "button", className: "btn", onclick: () => end() }, "Cancel"), yes));
  }, "min(560px, 94vw)");
  if (!plan) return;
  const made = await whileOff(s.id, "copies it", async () => {
    const box = h("div", { className: "stack", style: { gap: "7px" } }), d = $("#ask"), hold = (e) => e.preventDefault();
    let shut; const shown = sheet(`Copying ${s.name}`, (end) => ((shut = end), [box, h("p", { className: "small soft" }, "Keep Kiln open. The real server is only being read.")]));
    d.addEventListener("cancel", hold);
    try { return await follow(box, () => call("copy_make", { id: s.id, ...plan })); } finally { d.removeEventListener("cancel", hold); shut(); await shown; }
  });
  if (!made) return;
  await reloadServers(); await go("server", made.id);
  toast(`${made.name} is ready. Whatever you do here, ${s.name} stays as it is.`);
}
