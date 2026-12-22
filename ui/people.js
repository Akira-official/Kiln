// Friends: who may use these servers from elsewhere, and what each of them may do.
import { S, drawRail } from "./app.js";
import { codeSheet, connect } from "./cloud.js";
import { $, ago, ask, busy, call, copy, face, fill, h, icon, listen, menu, plural, segment, sheet, toast } from "./kit.js";

const ROLES = [["player", "Player", "Sees who is on and can start the server."], ["helper", "Helper", "Also stops it, reads the console, kicks and adds players."], ["manager", "Manager", "Also runs any command, so only for people you fully trust."], ["custom", "Custom", "Pick exactly what they can do."]];
const RIGHTS = [["start", "Start"], ["stop", "Stop and restart"], ["players", "Kick players and add to the guest list"], ["console", "Read the console, with addresses hidden"], ["commands", "Run any command"]];
export const peopleWaiting = () => S.people?.asks.length || 0;
export const loadPeople = async () => { S.people = await call("people").catch(() => null); drawRail(); };
const names = (f) => (f.all ? "All servers" : f.servers.map((id) => S.servers.find((s) => s.id === id)?.name).filter(Boolean).join(", ") || "No servers yet");

async function signIn() {
  const v = await codeSheet("Sign in with Google", "Kiln only learns your name and email address, and they stay on this PC.", "google_start", "google_poll");
  if (!v) return;
  toast(`Signed in as ${v.name}.`);
  if (S.drive?.available && !S.drive.on && (await ask("Keep backups in Google Drive too?", "Your worlds stay safe even if this PC breaks. Google asks once more, because this is a separate permission.", "Connect Drive", "hot"))) connect();
}

/** Add someone, change them, or answer a request. */
function edit(f, asked) {
  const p = S.people, v = { id: "", name: "", email: "", role: "player", can: ["start"], all: S.servers.length < 2, servers: [], link: !p.google, ...f };
  return sheet(f?.id ? `Change ${f.name}` : asked ? `Let ${f.name} in` : "Add a friend", (end) => {
    const name = h("input", { type: "text", value: v.name, maxLength: 24, placeholder: "Their username", autocomplete: "off", spellcheck: false });
    const email = h("input", { type: "email", value: v.email, placeholder: "friend@gmail.com", autocomplete: "off", disabled: !!asked });
    const way = h("div", { className: "stack", style: { gap: "10px" } }), rights = h("div", { className: "ticks" }), servers = h("div", { className: "ticks" });
    const tick = (label, on, set, off) => h("label", { className: "tick" }, h("input", { type: "checkbox", checked: on, disabled: off, onchange: (e) => set(e.target.checked) }), label);
    const drawWay = () => fill(way, asked ? h("p", { className: "small soft" }, `Signed in with Google as ${v.email}.`) : [p.google && segment([["google", "Google account"], ["link", "Personal link"]], v.link ? "link" : "google", (x) => { v.link = x === "link"; drawWay(); }, "How they get in"),
      v.link ? h("p", { className: "small soft" }, "You send them their own link. Whoever has it can do what you allow, so it should go to them only.") : [h("label", { className: "field" }, "Their Google address", email), h("p", { className: "small soft" }, "They sign in with Google on your friends page, on any phone. Nobody else can use their place.")]]);
    const drawRights = () => { rights.hidden = v.role !== "custom"; fill(rights, RIGHTS.map(([k, t]) => tick(t, v.can.includes(k) || (k === "console" && v.can.includes("commands")), (on) => { v.can = on ? [...v.can, k] : v.can.filter((x) => x !== k); drawRights(); }, k === "console" && v.can.includes("commands")))); };
    const drawServers = () => fill(servers, tick("All servers, also new ones", v.all, (on) => { v.all = on; drawServers(); }), !v.all && S.servers.map((s) => tick(s.name, v.servers.includes(s.id), (on) => { v.servers = on ? [...v.servers, s.id] : v.servers.filter((x) => x !== s.id); })));
    drawWay(); drawRights(); drawServers();
    return h("form", { className: "stack person", onsubmit: (e) => { e.preventDefault(); busy($(".hot", e.currentTarget), null, async () => {
        if (!v.all && !v.servers.length) throw "Pick at least one server.";
        await call("person_save", { spec: { id: v.id, name: name.value, email: v.link && !asked ? "" : email.value, role: v.role, can: v.can, all: v.all, servers: v.servers, link: asked ? false : v.link }, ask: asked || null });
        end(true); toast(f?.id ? "Saved." : `${name.value.trim()} is in.`);
      }); } }, h("label", { className: "field" }, "Username", name), way,
      h("fieldset", {}, h("legend", {}, "What they can do"), h("div", { className: "roles" }, ROLES.map(([k, t, d]) => h("label", {}, h("input", { type: "radio", name: "role", checked: v.role === k, onchange: () => { if (k === "custom" && v.role !== "custom") v.can = { player: ["start"], helper: ["start", "stop", "players", "console"], manager: RIGHTS.map((r) => r[0]) }[v.role]; v.role = k; drawRights(); } }), h("b", {}, t), h("span", {}, d)))), rights),
      h("fieldset", {}, h("legend", {}, "On which servers"), servers),
      h("p", { className: "small soft" }, "Nobody here can reach your files, settings or backups, or delete anything."),
      h("div", { className: "ends" }, h("button", { type: "button", className: "btn", onclick: () => end() }, "Cancel"), h("button", { className: "btn hot" }, f?.id ? "Save" : asked ? "Let them in" : "Add friend")));
  }, true);
}

export async function drawPeople() {
  if (!S.people) await loadPeople();
  const ph = await call("phone").catch(() => null);
  if (S.page !== "people" || !S.people) return;
  S.phoneOn = !!ph?.on; S.phoneFixed = !!ph?.hostname; S.phoneAddress = ph || {};
  fill($("#main"), h("div", { className: "page wide", id: "people" })); paint();
}
function paint() {
  const box = $("#people"), p = S.people;
  if (!box || !p) return;
  const me = p.me, page = p.page;
  const user = h("input", { type: "text", value: me.name, maxLength: 24, placeholder: "Pick a username", "aria-label": "Your username", spellcheck: false });
  const turn = async (on) => { const a = S.phoneAddress; await call("phone_set", { on, hostname: a.hostname || "", token: null, port: a.bridgePort || 0 }); S.phoneOn = on; paint(); };
  const more = (e, f) => menu(e, [f.name, f.link && f.url && ["Copy link", "copy", () => copy(f.url, `${f.name}'s link copied. Send it only to them.`)], ["Change", "pen", () => edit(f)],
    [f.link ? "New link" : "Sign out their phones", "redo", async () => { if (await ask(f.link ? "Make a new link?" : "Sign out their phones?", f.link ? `${f.name}'s old link stops working at once.` : `${f.name} has to sign in again.`, f.link ? "New link" : "Sign out", "hot")) await call("person_renew", { id: f.id }); }], null,
    ["Remove…", "bin", async () => { if (await ask(`Remove ${f.name}?`, "They are locked out at once.", "Remove")) await call("person_remove", { id: f.id }); }, { bad: true }]]);
  const can = { player: ["start"], helper: ["start", "stop", "players", "console"], manager: RIGHTS.map((r) => r[0]) };
  fill(box, h("section", { className: "stage" + (p.friends.length ? " low" : "") }, h("img", { src: "art/clay-village.webp", alt: "", decoding: "sync", style: { "object-position": "50% 48%" } }), h("div", {}, h("h1", {}, p.friends.length ? "Friends" : "Run it together"), h("p", {}, "Let friends start and look after your servers from their phones, even when you're not at your PC. You decide what each one can do."),
      h("div", { className: "row" }, h("button", { className: "btn hot big", onclick: () => edit() }, icon("plus"), "Add a friend"), S.phoneOn && p.google && page && h("button", { className: "btn big", onclick: () => copy(page, "Address copied. It holds no secret, so you can post it.") }, icon("copy"), "Copy friends page address")))),
    h("div", { className: "cols" }, h("div", { className: "stack roomy" },
      p.asks.length > 0 && h("section", { className: "stack" }, h("h2", {}, "Waiting to be let in"), h("div", { className: "list" }, p.asks.map((a) => h("div", { className: "item" }, face(a.name), h("div", { className: "grow" }, h("b", {}, a.name), h("p", {}, a.email)), h("button", { className: "btn slim", onclick: (e) => busy(e.currentTarget, null, () => call("person_remove", { id: a.id })) }, "No"), h("button", { className: "btn hot slim", onclick: () => edit({ name: a.name, email: a.email }, a.id) }, "Let in"))))),
      p.friends.length > 0 && h("section", { className: "people" }, p.friends.map((f) => h("article", { className: "card friend", oncontextmenu: (e) => more(e, f) }, h("div", { className: "row" }, face(f.name), h("div", { className: "grow" }, h("h3", { className: "cut" }, f.name), h("p", { className: "small soft" }, ROLES.find((r) => r[0] === f.role)?.[1] || "Custom")), h("button", { className: "btn slim bare", "aria-label": `More for ${f.name}`, onclick: (e) => more(e, f) }, "More")),
        h("p", { className: "small soft cut" }, names(f)), h("div", { className: "row foot" }, h("span", { className: "small soft grow" }, f.seen ? `Here ${ago(f.seen)}` : "Not been here yet"), f.link ? h("button", { className: "btn slim", disabled: !f.url, title: f.url ? "" : "Turn the friends page on first", onclick: () => copy(f.url, `${f.name}'s link copied. Send it only to them.`) }, icon("copy"), "Copy link") : h("span", { className: "small soft cut" }, f.email))))),
      h("section", { className: "card stack" }, h("h2", {}, "What each role can do"), h("table", { className: "matrix" }, h("thead", {}, h("tr", {}, h("td", {}), ROLES.slice(0, 3).map((r) => h("th", { scope: "col" }, r[1])))), h("tbody", {}, h("tr", {}, h("th", { scope: "row" }, "See who is on"), [0, 1, 2].map(() => h("td", {}, icon("tick")))), RIGHTS.map(([k, t]) => h("tr", {}, h("th", { scope: "row" }, t), ROLES.slice(0, 3).map((r) => h("td", { "aria-label": can[r[0]].includes(k) ? "Yes" : "No" }, can[r[0]].includes(k) && icon("tick")))))))
        , h("p", { className: "small soft" }, "Or pick Custom and choose one by one. Nobody here can reach your files, settings or backups, or delete anything."))),
    h("aside", { className: "stack" },
      h("section", { className: "card stack" }, h("div", { className: "row", style: { "flex-wrap": "nowrap" } }, h("div", { className: "grow" }, h("h2", {}, "Friends page"), h("p", { className: "small soft" }, S.phoneOn ? "On. Friends can get in." : "Off. Nobody can get in.")), h("input", { type: "checkbox", className: "switch", checked: S.phoneOn, "aria-label": "Friends page", onchange: (e) => { const on = e.target.checked; turn(on).catch((x) => { toast(x, true); paint(); }); } })),
        S.phoneOn && p.google && page && h("p", { className: "mono cut copyable" }, page), h("p", { className: "small soft" }, "It is the same page as phone control, so turning it off locks your own phone out too.", S.phoneFixed || !S.phoneOn ? "" : " This address changes each time Kiln starts.")),
      h("section", { className: "card stack" }, h("div", { className: "row" }, face(me.name || "?"), h("div", { className: "grow" }, h("h2", {}, "You"), h("p", { className: "small soft cut" }, me.google ? me.email : "Friends see this name on invites."))),
        h("form", { className: "row", style: { "flex-wrap": "nowrap" }, onsubmit: (e) => { e.preventDefault(); busy($("button", e.currentTarget), null, async () => { await call("me_set", { name: user.value }); toast("Saved."); }); } }, user, h("button", { className: "btn" }, "Save")),
        p.google && h("div", { className: "links" }, h("div", { className: "row" }, icon("people"), h("span", { className: "grow" }, "Google account"), me.google ? h("button", { className: "btn slim", onclick: (e) => busy(e.currentTarget, null, () => call("me_out")) }, "Sign out") : h("button", { className: "btn slim", onclick: (e) => busy(e.currentTarget, null, signIn) }, "Sign in")),
          h("div", { className: "row" }, icon("cloud"), h("span", { className: "grow" }, "Google Drive backups"), S.drive?.on ? h("span", { className: "up1" }, icon("tick"), "On") : h("button", { className: "btn slim", onclick: (e) => busy(e.currentTarget, null, connect) }, "Connect"))),
        h("p", { className: "small soft" }, "There is no Kiln account server. Your name and your friends list are one file on this PC.")),
      h("section", { className: "card stack" }, h("h2", {}, "What friends did"), p.deeds.length ? h("ul", { className: "feed" }, p.deeds.slice(0, 12).map((d) => h("li", {}, h("span", { className: "grow" }, h("b", {}, d.who), ` ${d.what}`, d.server ? ` on ${d.server}` : ""), h("time", {}, ago(d.time))))) : h("p", { className: "small soft" }, "When a friend starts, stops or changes something, it shows here.")))));
}
listen("people", (e) => { S.people = e.payload; drawRail(); if (!$("#people")?.contains(document.activeElement) || document.activeElement.tagName !== "INPUT") paint(); });

// ---- mods for friends ----------------------------------------------------------

/** On a modded server's Network tab: what friends will need. */
export async function packCard(s, el) {
  fill(el, h("h2", {}, "Mods for friends"), h("p", { className: "soft" }, "Checking which mods they need…"));
  const n = await call("pack_need", { id: s.id }).catch((e) => ({ error: e }));
  if (!el.isConnected) return;
  fill(el, h("div", { className: "row" }, h("div", { className: "grow" }, h("h2", {}, "Mods for friends"), n.error ? h("p", { style: { color: "var(--warn)" } }, String(n.error)) : h("p", { className: "soft" }, n.pack_name ? `Your link sets up ${n.pack_name}${n.mods.length ? ` and ${plural(n.mods.length, "more mod")}` : ""} for them.` : `Your link sets up ${plural(n.mods.length, "mod")} for them. Mods only the server needs are left out.`)),
      !n.error && h("button", { className: "btn", onclick: (e) => busy(e.currentTarget, "Making the pack…", async () => { if (await call("pack_save", { id: s.id })) toast("Saved. Friends can open it in the Modrinth App or Prism Launcher."); }) }, icon("down"), "Save mod pack")),
    n.by_hand?.length > 0 && h("p", { className: "note" }, `Not on Modrinth, so friends have to get these themselves: ${n.by_hand.join(", ")}.`));
}

const LOADER = { fabric: "Fabric", quilt: "Quilt", forge: "Forge", neoforge: "NeoForge" };
/** Offer to set up Minecraft before connecting. False means they changed their mind. */
export async function readyMods(link, n, port) {
  if (!n?.loader || n.state === "ready") return true;
  return !!(await sheet(n.state === "changed" ? `${n.name} changed its mods` : `Set up Minecraft for ${n.name}?`, (end) => {
    const line = h("p", { className: "small soft", role: "status" }), bar = h("div", { className: "bar", hidden: true }, h("i"));
    const go = h("button", { className: "btn hot", disabled: !n.launcher, onclick: async (e) => {
      const b = e.currentTarget, skip = b.previousSibling; skip.disabled = true; bar.hidden = false; ready.on = (p) => { bar.firstChild.style.setProperty("--v", p.percent + "%"); line.textContent = p.stage === "install" ? `Adding ${LOADER[n.loader]}. ${p.line}` : `Getting ${p.line || "mods"}`; };
      const r = await busy(b, "Setting up…", () => call("join_setup", { link, port }));
      ready.on = null; skip.disabled = false; bar.hidden = true; line.textContent = "";
      if (r) { S.profile = r.profile; end(true); }
    } }, n.state === "changed" ? "Update mods" : "Set up");
    return h("div", { className: "stack" }, h("p", {}, `${n.host ? n.host + " runs" : "It runs"} ${n.pack ? n.pack + " on " : ""}${LOADER[n.loader]} for Minecraft ${n.game}. Kiln gets the ${plural(n.mods.length, "mod")} from Modrinth and adds a profile to your Minecraft Launcher. Your other worlds and mods are not touched.`),
      h("details", {}, h("summary", {}, `See the ${plural(n.mods.length, "mod")}, ${(n.size / 1e6).toFixed(0)} MB`), h("p", { className: "small soft modlist" }, n.mods.join(", "))),
      n.byHand.length > 0 && h("p", { className: "note" }, `Ask the host for these, because Modrinth doesn't have them: ${n.byHand.join(", ")}.`),
      !n.launcher && h("p", { className: "note" }, "The Minecraft Launcher was not found. Install it from minecraft.net and open it once. If you use another launcher, open the link in your browser and save the mod pack there."),
      bar, line, h("div", { className: "ends" }, h("button", { className: "btn", onclick: () => end(true) }, "Only connect"), go));
  }, true));
}
const ready = { on: null };
listen("progress", (e) => ready.on?.(e.payload));
