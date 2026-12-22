// The page that makes a server. Everything is on one screen, and only the software matters.
import { COVERS, S, agreeBox, go, guard, put } from "./app.js";
import { beginGuide } from "./acts.js";
import { $, busy, call, choose, fill, h, icon, memorySlider, oops, segment, size, toast } from "./kit.js";

/** Kiln's own rendered blocks. None of them is a logo of the project it stands for. */
const BLOCK = { vanilla: "grass", snapshot: "prism", paper: "snow", purpur: "crystal", folia: "leaf", leaf: "oak", leaves: "leaf", pufferfish: "sand", spigot: "iron", craftbukkit: "lava", fabric: "clay", neoforge: "copper", forge: "deep", quilt: "cherry", mohist: "stone", youer: "verdigris", "arclight-neoforge": "copper", "arclight-forge": "deep", "arclight-fabric": "clay", sponge: "gold", velocity: "lapis", bungeecord: "cobble", waterfall: "ice", geyser: "lava", nanolimbo: "end", bedrock: "deep", "bedrock-preview": "prism", powernukkitx: "nether", nukkit: "brick", pocketmine: "iron", custom: "cobble", pack: "brick" };
export const block = (kind) => h("img", { src: `art/block-${BLOCK[kind] || "stone"}.webp`, alt: "", draggable: false });
const FIRST = ["vanilla", "paper", "fabric", "pack"];
const PACK = { id: "pack", name: "Modpack", group: "Modpacks", about: "A ready-made set of mods from Modrinth", eula: true, props: true, addons: [] };
const IDEAS = ["Mossy Hollow", "Copper Bay", "Lantern Hill", "Foxglove", "Driftwood", "Cinder Peak", "Willowmere", "Badger's Rest"];
const STAGES = { copy: "Copying your files", copying: "Copying", server: "Downloading the server", install: "Setting it up", java: "Downloading Java", pack: "Downloading the modpack", mods: "Downloading add-ons" };

let progress = null;
export const onProgress = (p) => progress?.(p);
/** A progress bar that follows the engine until `job` ends. */
export async function follow(box, job) {
  const text = h("span", {}, "Getting ready"), pct = h("span", { className: "soft" }), bar = h("i"), wrap = h("div", { className: "bar any" }, bar), line = h("span", { className: "small soft cut" });
  fill(box, h("div", { className: "row small", style: { "justify-content": "space-between" } }, text, pct), wrap, line);
  box.hidden = false;
  progress = (p) => {
    text.textContent = STAGES[p.stage] || p.stage;
    const known = p.stage !== "install" && p.stage !== "copy";
    wrap.classList.toggle("any", !known); bar.style.setProperty("--v", known ? p.percent + "%" : "");
    pct.textContent = known ? p.percent + "%" : ""; line.textContent = p.line || "";
  };
  try { return await job(); } finally { progress = null; box.hidden = true; }
}

/** A version list that loads itself. `onset` gets "" while there is nothing to pick. */
export function versionPicker(onset) {
  let turn = 0;
  const el = h("select", { onchange: () => onset(el.value) }), again = h("button", { type: "button", className: "link", hidden: true }, "Try again");
  const load = async (kind, want) => {
    const me = ++turn;
    again.hidden = true; el.disabled = true; fill(el, h("option", {}, "Loading…")); onset("");
    try {
      const all = await call("versions", { kind });
      if (me !== turn) return;
      fill(el, all.map((v, i) => h("option", { value: v, selected: v === want }, v === "latest" ? "Newest" : i || all.length === 1 ? v : `${v} (newest)`)));
      el.disabled = all.length === 1; onset(el.value);
    } catch (e) { if (me === turn) { fill(el, h("option", {}, "Could not load")); again.hidden = false; again.onclick = () => load(kind, want); oops(e); } }
  };
  return { el, again, load };
}

export function drawMake() {
  const idea = IDEAS[(Math.random() * IDEAS.length) | 0], all = Object.values(S.kinds).toSpliced(-1, 0, PACK);
  const spec = { name: "", kind: "vanilla", version: "", memoryMb: S.about.suggestedMb || 2048, seed: "", gamemode: "survival", difficulty: "easy", agreeEula: false, cover: COVERS[(Math.random() * 8) | 0], pack: "", packName: "", jar: null, folder: null, world: null };
  const wish = S.wish || {}; S.wish = null;
  Object.assign(spec, { world: wish.world || null, folder: wish.folder || null });
  const picked = () => (spec.kind === "pack" ? PACK : S.kinds[spec.kind]);
  const list = h("div", { className: "stack", style: { gap: "24px" } }), find = h("input", { type: "search", placeholder: "Search server types", "aria-label": "Search server types", style: { "max-width": "260px" }, oninput: () => draw() });
  let group = "";
  const tile = (k) => h("button", { type: "button", className: "egg", "aria-pressed": String(k.id === spec.kind), onclick: () => pick(k.id) }, block(k.id), h("span", {}, h("b", {}, k.name), h("small", {}, k.about)));
  const draw = () => {
    const q = find.value.trim().toLowerCase(), hit = (k) => !q || `${k.name} ${k.about} ${k.group}`.toLowerCase().includes(q);
    const sect = (title, ks) => ks.length > 0 && h("section", { className: "group" }, h("h2", {}, title), h("div", { className: "eggs" }, ks.map(tile)));
    const groups = [...new Set(all.map((k) => k.group))].filter((g) => !group || g === group);
    const shown = all.filter((k) => hit(k) && (!group || k.group === group));
    fill(list, !q && !group && sect("Good places to start", FIRST.map((id) => all.find((k) => k.id === id))), groups.map((g) => sect(g, shown.filter((k) => k.group === g && (q || group || !FIRST.includes(k.id))))), !shown.length && h("p", { className: "blank" }, "No server type matches that."));
  };

  // the right-hand side
  const picture = h("img", { alt: "" }), title = h("b", { className: "cut" }), under = h("span", { className: "small soft" });
  const versions = versionPicker((v) => { spec.version = v; ready(); }), source = h("div", { className: "stack" }), rules = h("div", { className: "stack" }), agree = h("div"), bar = h("div", { className: "stack", style: { gap: "7px" }, role: "status", hidden: true });
  const make = h("button", { className: "btn hot big", type: "submit" }, "Create server");
  const paint = () => { picture.src = `art/${spec.cover}.webp`; title.textContent = spec.name || idea; under.textContent = spec.packName || `${picked().name}${/^(latest|custom|)$/.test(spec.version) ? "" : " " + spec.version}`; };
  function ready() { make.disabled = !(spec.kind === "pack" ? spec.pack : picked().own ? spec.jar : spec.version) || (picked().eula && !spec.agreeEula); paint(); }

  function pick(id) {
    if (busyNow) return;
    spec.kind = id; Object.assign(spec, { version: "", pack: "", packName: "", jar: null });
    const k = picked();
    for (const b of list.querySelectorAll(".egg")) b.setAttribute("aria-pressed", String($("b", b).textContent === k.name));
    if (id === "pack") drawPacks();
    else if (k.own) {
      const b = h("button", { type: "button", className: "btn", onclick: async () => { const [f] = await call("pick", { what: "jar" }).catch((e) => (oops(e), [])); if (f) { spec.jar = f; spec.version = "custom"; b.textContent = f.split(/[\\/]/).pop(); ready(); } } }, icon("file"), "Pick a .jar file");
      if (wish.jar) { spec.jar = wish.jar; b.textContent = wish.jar.split(/[\\/]/).pop(); wish.jar = null; }
      spec.version = "custom";
      fill(source, h("div", { className: "field" }, "Server program", b, h("small", {}, "Only run files from makers you trust.")));
    } else { fill(source, h("label", { className: "field" }, "Version", versions.el, versions.again, k.builds && h("small", {}, "SpigotMC doesn't allow ready-made downloads, so Kiln builds it here. That takes 5 to 15 minutes."), k.id.startsWith("snapshot") || k.id.endsWith("preview") ? h("small", {}, "Test versions can damage worlds. Use a new one.") : null)); versions.load(id); }
    const bedrock = k.family === "bedrock";
    rules.hidden = !k.props || id === "pack" || k.own;
    fill(rules, h("div", { className: "field" }, "Game mode", segment([["survival", "Survival"], ["creative", "Creative"], ["adventure", "Adventure"]], spec.gamemode, (v) => (spec.gamemode = v), "Game mode")),
      h("div", { className: "field" }, "Difficulty", segment([["peaceful", "Peaceful"], ["easy", "Easy"], ["normal", "Normal"], ["hard", "Hard"]], spec.difficulty, (v) => (spec.difficulty = v), "Difficulty")),
      h("label", { className: "field" }, "World seed", h("input", { type: "text", maxLength: 80, placeholder: "Leave empty for a surprise", value: spec.seed, oninput: (e) => (spec.seed = e.target.value) })),
      !bedrock && bring("world", "Use a world I have", "Pick the folder with level.dat in it. Your original is left alone."));
    fill(agree, k.eula && agreeBox((on) => { spec.agreeEula = on; ready(); }, spec.agreeEula));
    ready();
  }
  const bring = (key, text, hint) => {
    const what = h("small", {}, spec[key] ? spec[key].split(/[\\/]/).pop() : hint);
    return h("div", { className: "field" }, h("button", { type: "button", className: "btn", onclick: async () => { const [f] = await call("pick", { what: key }).catch((e) => (oops(e), [])); if (f) { spec[key] = f; what.textContent = `Bringing in ${f.split(/[\\/]/).pop()}`; } } }, icon("folder"), text), what);
  };

  function drawPacks() {
    const found = h("div", { className: "list", style: { "max-height": "300px", "overflow-y": "auto" } }), box = h("div");
    let wait, turn = 0;
    const search = async (q) => {
      const me = ++turn;
      fill(found, h("p", { className: "blank small" }, "Looking on Modrinth…"));
      try {
        const hits = await call("pack_search", { query: q });
        if (me !== turn) return;
        fill(found, hits.length ? hits.map((p) => h("button", { type: "button", className: "item nav", style: { "border-radius": 0 }, onclick: () => choosePack(p) }, picture2(p.icon, p.title), h("span", { className: "grow" }, h("b", { className: "cut" }, p.title), h("span", { className: "small soft cut" }, p.about)))) : h("p", { className: "blank small" }, "No modpack matches that."));
      } catch (e) { if (me === turn) fill(found, h("p", { className: "blank small" }, String(e))); }
    };
    const choosePack = async (p) => {
      fill(box, h("p", { className: "small soft" }, "Loading its versions…"));
      try {
        const vs = await call("pack_versions", { project: p.project });
        if (!vs.length) throw "That modpack has no versions to install.";
        const set = (id) => { spec.pack = id; spec.packName = p.title; ready(); };
        fill(box, h("label", { className: "field" }, `${p.title} version`, choose(vs.map((v) => [v.id, `${v.name} for ${v.game.join(", ")}${v.type === "release" ? "" : ` (${v.type})`}`]), vs[0].id, set)), h("button", { type: "button", className: "link small", style: { "margin-top": "10px" }, onclick: () => { spec.pack = spec.packName = ""; drawPacks(); ready(); } }, "Pick another modpack"));
        set(vs[0].id);
      } catch (e) { oops(e); drawPacks(); }
    };
    fill(box, h("div", { className: "stack", style: { gap: "10px" } }, h("input", { type: "search", placeholder: "Search modpacks", "aria-label": "Search modpacks", oninput: (e) => { clearTimeout(wait); wait = setTimeout(() => search(e.target.value.trim()), 350); } }), found));
    fill(source, box); search("");
  }

  let busyNow = false;
  const covers = h("div", { className: "covers", role: "group", "aria-label": "Picture" }, COVERS.map((c) => h("button", { type: "button", "aria-pressed": String(c === spec.cover), "aria-label": c, onclick: (e) => { spec.cover = c; for (const b of covers.children) b.setAttribute("aria-pressed", String(b === e.currentTarget)); paint(); } }, h("img", { src: `art/${c}-s.webp`, alt: "" }))));
  const form = h("form", { className: "spec", onsubmit: async (e) => {
    e.preventDefault();
    busyNow = true;
    guard.check = async () => (toast("Kiln is still making the server. Give it a moment."), false);
    const s = await busy(make, "Creating…", () => follow(bar, () => call("create", { spec: { ...spec, kind: spec.kind === "pack" ? "" : spec.kind, name: spec.name.trim() || idea } })));
    busyNow = false; guard.check = null;
    if (s) { put(s); beginGuide(s.id); toast(`${s.name} is ready.`); go("server", s.id); }
  } },
    h("div", { className: "scroll" }, h("div", { className: "shot", style: { padding: 0, display: "block" } }, picture, h("div", { className: "grow" }, title, under)),
      h("div", {}, h("label", { className: "field" }, "Name", h("input", { type: "text", maxLength: 40, placeholder: idea, oninput: (e) => { spec.name = e.target.value; paint(); } })), source, memorySlider(S.about.totalMb, spec.memoryMb, (v) => (spec.memoryMb = v)),
        h("details", { open: !!(spec.world || spec.folder) }, h("summary", {}, icon("next"), "More choices"), h("div", {}, rules, bring("folder", "Use a server folder I have", "Its files are copied in. Pick the matching software and version above."), h("div", { className: "field" }, "Picture", covers))))),
    h("div", { className: "foot" }, S.about.freeDisk < 3e9 && h("p", { className: "small", style: { color: "var(--warn)" } }, `Only ${size(S.about.freeDisk)} is free. A server needs about 1 GB to begin with.`), agree, bar, make));
  const tabs = segment([["", "All"], ...[...new Set(all.map((k) => k.group))].map((g) => [g, g])], "", (g) => { group = g; draw(); }, "Kinds of server");
  tabs.classList.add("chips");
  fill($("#main"), h("div", { className: "make" }, h("div", { className: "pickers" }, h("div", { className: "head" }, h("div", {}, h("h1", {}, "New server"), h("p", {}, "Choose what it runs. You can change the version or the software later.")), find), tabs, list), form));
  draw(); pick(wish.kind || "vanilla");
  if (wish.kind) list.querySelector(".egg[aria-pressed=true]")?.scrollIntoView({ block: "nearest" });
}
export const picture2 = (url, title) => (url && url.startsWith("https://cdn.modrinth.com/") ? h("img", { src: url, alt: "", loading: "lazy" }) : h("span", { className: "pic", "aria-hidden": "true" }, (title || "?")[0].toUpperCase()));
