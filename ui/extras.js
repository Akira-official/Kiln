// Phone control and Kiln's own updates.
import { S, cover, drawRail, go, guard, isUp, state } from "./app.js";
import { $, ask, busy, call, copy, fill, h, icon, listen, oops, segment, toast } from "./kit.js";

/** The fields for using one's own Cloudflare tunnel. `set` saves; `redraw` shows the page again. */
export function ownAddress(t, port, set, redraw) {
  const host = h("input", { type: "text", placeholder: "play.example.com", value: t.hostname, spellcheck: false }), token = h("input", { type: "password", placeholder: t.hasToken ? "Saved. Paste a new one to replace it" : "Paste the tunnel token", autocomplete: "off" }), p = h("input", { type: "number", min: 1024, max: 65535, value: t.bridgePort || port });
  return h("details", { className: "card", open: !!t.hostname }, h("summary", {}, icon("next"), "Use my own web address, for a link that never changes"), h("div", {}, h("p", { className: "small soft" }, "You need a domain on Cloudflare. Create a tunnel there, point its public hostname to http://127.0.0.1 with the port below, and paste its token here. ", h("button", { className: "link", onclick: () => call("open_link", { which: "cloudflare" }).catch(oops) }, "Open Cloudflare")),
    h("div", { className: "form" }, h("label", { className: "field" }, "Address", host), h("label", { className: "field" }, "Tunnel token", token, h("small", {}, "Encrypted with your Windows account")), h("label", { className: "field" }, "Port on this PC", p)),
    h("div", { className: "row" }, h("button", { className: "btn hot", onclick: (e) => busy(e.currentTarget, "Saving…", async () => { if (!host.value.trim()) throw "Type your address first."; await set(true, { hostname: host.value, token: token.value.trim() || null, port: +p.value }); toast("Saved."); redraw(); }) }, "Use this address"), t.hostname && h("button", { className: "btn", onclick: (e) => busy(e.currentTarget, null, async () => { await set(t.on, { hostname: "", token: "", port: 0 }); toast("Back to free links."); redraw(); }) }, "Go back to free links"))));
}
export const linkState = (l) => ({ downloading: `Getting Cloudflare's connector, ${l.percent}%`, starting: "Connecting to Cloudflare…", retrying: l.error || "Trying again…", failed: l.error, online: "Open" })[l.state] || "Off";

function qr(text) {
  const [n, d] = text.split(" "), ns = "http://www.w3.org/2000/svg", s = document.createElementNS(ns, "svg"), p = document.createElementNS(ns, "path");
  s.setAttribute("viewBox", `-3 -3 ${+n + 6} ${+n + 6}`); s.setAttribute("role", "img"); s.setAttribute("aria-label", "Code to scan with your phone"); s.setAttribute("class", "qr"); s.setAttribute("shape-rendering", "crispEdges"); p.setAttribute("d", d); s.append(p);
  return s;
}
let live;
export async function drawPhone() {
  const p = await call("phone").catch((e) => (oops(e), null));
  if (!p || S.page !== "phone") return;
  live = h("div");
  const set = (on, x = {}) => call("phone_set", { on, hostname: p.hostname, token: null, port: p.bridgePort, ...x });
  const flip = h("input", { type: "checkbox", className: "switch", checked: p.on, "aria-label": "Phone control", onchange: async (e) => { const on = e.target.checked; try { await set(on); } catch (x) { e.target.checked = !on; oops(x); } } });
  const yes = ["See who is playing", "Start, stop and restart", "Read the console", "Send commands"], no = ["Open files or settings", "Touch backups", "Delete anything"];
  const mock = h("div", { className: "handset", "aria-hidden": "true" }, h("div", { className: "screen" }, h("div", { className: "row" }, h("img", { src: "art/logo.webp", alt: "", width: 20, height: 20 }), h("b", {}, "Kiln")), S.servers.slice(0, 4).map((s) => h("div", { className: "mini" }, cover(s, true), h("div", { className: "row" }, h("div", { className: "grow" }, h("b", { className: "cut" }, s.name), state(s)), h("i", { className: "go" + (isUp(s) ? " on" : "") }, icon(isUp(s) ? "stop" : "play"))))), !S.servers.length && h("p", { className: "small soft" }, "Your servers show up here.")));
  fill($("#main"), h("div", { className: "page wide" }, h("div", { className: "handy" }, h("div", { className: "stack roomy" }, h("div", { className: "head" }, h("div", {}, h("h1", {}, "Your servers, in your pocket"), h("p", {}, "Start, stop and use the console from your phone, wherever you are. There is no app to install."))),
    h("section", { className: "card stack" }, h("div", { className: "row", style: { "flex-wrap": "nowrap", gap: "20px" } }, h("div", { className: "grow" }, h("h2", {}, "Let my phone in"), h("p", { className: "soft" }, "Kiln stays in the tray while this is on, and this PC has to be awake.")), flip), live),
    h("section", { className: "card halves" }, h("div", {}, h("h2", {}, "Your phone can"), h("ul", { className: "marks" }, yes.map((t) => h("li", {}, icon("tick"), t)))), h("div", {}, h("h2", {}, "It can never"), h("ul", { className: "marks no" }, no.map((t) => h("li", {}, icon("close"), t))))),
    ownAddress(p, 25590, set, drawPhone)), mock)));
  paint(p);
}
function paint(p) {
  if (S.page !== "phone" || !live) return;
  const l = p.live;
  live.hidden = !p.on;
  fill(live, l?.state === "online" ? h("div", { className: "scan" }, qr(p.qr), h("div", { className: "stack" }, h("h3", {}, "Point your phone's camera at the code"), h("p", { className: "soft" }, "Then add the page to your home screen to open it like an app."),
    h("div", { className: "row" }, h("button", { className: "btn", onclick: () => copy(l.link, "Link copied. Send it only to yourself.") }, icon("copy"), "Copy link"), h("button", { className: "btn", onclick: async (e) => { const b = e.currentTarget; if (await ask("Make a new link?", "Every phone with the old link is locked out at once.", "New link", "hot")) busy(b, null, () => call("phone_renew")); } }, "New link")),
    h("p", { className: "note" }, "Anyone with this link controls your servers. Never post it or show the code on a stream." + (p.hostname ? "" : " The free link changes each time Kiln starts, so scan again then."))))
    : h("p", { style: { color: "var(--warn)" } }, l ? linkState(l) : "Starting…"));
}
listen("phone", (e) => paint(e.payload));

// ---- updates -----------------------------------------------------------------

let box;
const MODES = [["auto", "Automatic"], ["ask", "Ask me first"], ["off", "Off"]];
export async function loadUpdate() { S.update = await call("update").catch(() => null); drawRail(); }
export const updateWaiting = () => { const u = S.update; return u && u.mode !== "off" && !u.skipped && ["available", "downloading", "ready"].includes(u.state); };
export function updateCard() { box = h("section", { className: "card stack", id: "updates" }); paintUpdate(); return box; }
async function install(b) {
  const up = S.servers.filter((s) => ["running", "starting"].includes(s.phase)).length;
  if (up && !(await ask("Update now?", `Kiln saves and stops ${up === 1 ? "your running server" : `your ${up} running servers`}, updates, and starts ${up === 1 ? "it" : "them"} again. Players are disconnected for a minute or so.`, "Update now", "hot"))) return;
  if (guard.check && !(await guard.check())) return;
  busy(b, up ? "Saving your worlds…" : "Updating…", () => call("update_install"));
}
function paintUpdate() {
  const u = S.update;
  if (!box || !u) return;
  const act = (name, args) => (e) => busy(e.currentTarget, null, () => call(name, args));
  const words = { idle: `You have Kiln ${S.about.version}.`, checking: "Looking for a new version…", current: `Kiln ${S.about.version} is the newest version.`, available: `Kiln ${u.version} is out. You have ${S.about.version}.`, downloading: `Downloading Kiln ${u.version}, ${u.percent}%`, ready: `Kiln ${u.version} is ready to install.`, error: u.error, unset: "This copy of Kiln has no place to get updates from yet." };
  const fresh = ["available", "downloading", "ready"].includes(u.state);
  fill(box, h("div", { className: "row" }, h("div", { className: "grow" }, h("h2", {}, "Updates"), h("p", { className: "soft", role: "status" }, words[u.state])),
    ["idle", "current", "error"].includes(u.state) && h("button", { className: "btn", onclick: act("update_check") }, "Check now"),
    u.state === "available" && [!u.skipped && h("button", { className: "btn bare", onclick: act("update_choose", { skip: u.version }) }, "Skip this version"), h("button", { className: "btn hot", onclick: act("update_get") }, icon("down"), "Download")],
    u.state === "ready" && h("button", { className: "btn hot", onclick: (e) => install(e.currentTarget) }, "Update now")),
    u.state === "downloading" && h("div", { className: "bar" }, h("i", { style: { "--v": u.percent + "%" } })),
    fresh && u.notes && h("div", { className: "notes" }, h("h3", {}, `What's new in ${u.version}`), h("ul", {}, u.notes.split("\n").map((l) => l.replace(/^[-*]\s*/, "").trim()).filter(Boolean).map((l) => h("li", {}, l)))),
    u.state !== "unset" && h("div", { className: "field" }, "When there is a new version", segment(MODES, u.mode, (mode) => call("update_choose", { mode }).catch(oops), "Updates"), h("small", {}, { auto: "Downloads by itself and goes in the next time Kiln closes. Your servers are never interrupted.", ask: "Kiln tells you, and you decide when.", off: "Kiln never looks. You can still check here." }[u.mode])));
}
listen("update", (e) => { S.update = e.payload; paintUpdate(); drawRail(); });
export const showUpdate = async () => { await go("settings"); setTimeout(() => $("#updates")?.scrollIntoView({ block: "center" }), 150); };
