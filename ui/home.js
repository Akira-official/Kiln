// The first page: what is going on, and everything one click away.
import { S, cover, go, isUp, kindOf, powerButton, state } from "./app.js";
import { backUp, openFind, serverMenu } from "./acts.js";
import { connect } from "./cloud.js";
import { $, ago, busy, call, copy, face, fill, gb, h, icon, listen, oops, plural, size, sortable } from "./kit.js";
import { block } from "./make.js";

const wish = (kind) => () => { S.wish = { kind }; go("make"); };
const START = [["vanilla", "Just Minecraft", "The official game, unchanged"], ["paper", "With plugins", "Friends join with normal Minecraft"], ["fabric", "With mods", "New blocks and creatures. Friends need the mods too"]];
const DID = { started: ["play", (e) => [h("b", {}, e.name), " started"]], stopped: ["stop", (e) => [h("b", {}, e.name), " stopped"]], crashed: ["close", (e) => [h("b", {}, e.name), " crashed"]], joined: ["people", (e) => [h("b", {}, e.who), ` joined ${e.name}`]], left: ["out", (e) => [h("b", {}, e.who), ` left ${e.name}`]], backup: ["box", (e) => [h("b", {}, e.name), " was backed up"]], cloud: ["cloud", (e) => [h("b", {}, e.name), " was copied to Google Drive"]] };
export async function loadFeed() { S.feed = await call("feed").catch(() => []); if (S.page === "home") side(); }
let late;
listen("feed", () => { clearTimeout(late); late = setTimeout(loadFeed, 200); });

const hail = () => { const t = new Date().getHours(), n = S.people?.me.name; return `Good ${t < 5 ? "evening" : t < 12 ? "morning" : t < 18 ? "afternoon" : "evening"}${n ? ", " + n : ""}`; };
/** The server to put first: one that is on, or the one played last. */
const star = () => [...S.servers].sort((a, b) => b.players.length - a.players.length || isUp(b) - isUp(a) || (b.lastStart || 0) - (a.lastStart || 0))[0];
const version = (s) => (["latest", "custom"].includes(s.version) ? "" : " " + s.version);

let aside;
export function drawHome(hold, reorder) {
  if (!S.servers.length) return fill($("#main"), h("section", { className: "welcome clay" }, h("img", { src: "art/clay-valley.webp", alt: "" }), h("h1", {}, "Your own Minecraft server, on this PC"),
    h("p", {}, "How do you want to play? Kiln downloads everything it needs, including the right Java, and shows you each step."), h("div", { className: "starts" }, START.map(([k, t, d]) => h("button", { onclick: wish(k) }, block(k), h("span", {}, h("b", {}, t), h("small", {}, d))))),
    h("div", { className: "row" }, h("button", { className: "btn", onclick: () => go("make") }, `See all ${Object.keys(S.kinds).length} kinds`), h("button", { className: "btn", onclick: () => go("join") }, icon("link"), "Join a friend instead"), h("button", { className: "btn", onclick: () => go("cloud") }, icon("cloud"), "Bring one back from Google Drive"))));
  const main = star(), rest = S.servers.filter((s) => s !== main), at = S.servers.indexOf(main), up = S.servers.filter(isUp).length, on = S.servers.reduce((a, s) => a + s.players.length, 0);
  aside = h("aside", { className: "stack" });
  const kept = $("#main")?.scrollTop;
  fill($("#main"), h("div", { className: "page wide" },
    h("div", { className: "head" }, h("div", {}, h("h1", {}, hail()), h("p", {}, up ? `${plural(up, "server")} running, ${on ? `${plural(on, "player")} on` : "nobody on right now"}.` : "Everything is off.")),
      h("div", { className: "row" }, h("button", { className: "btn", onclick: () => go("join") }, icon("link"), "Join a friend"), h("button", { className: "btn", onclick: openFind }, icon("find"), "Search"))),
    h("div", { className: "cols" }, h("div", { className: "stack roomy" }, feature(main),
      h("div", { className: "row" }, h("h2", { className: "grow" }, rest.length ? "Your other servers" : "Add another"), rest.length > 1 && h("span", { className: "small soft" }, "Drag to reorder")),
      sortable(h("div", { className: "shelf" }, rest.map((s) => h("article", { className: "tile", "data-id": s.id, oncontextmenu: (e) => serverMenu(e, s) },
        h("button", { className: "open", "aria-label": `Open ${s.name}`, onclick: () => go("server", s.id) }, cover(s, true, { className: "pict" + (isUp(s) ? "" : " off") }), h("div", { className: "under" }, h("b", { className: "cut" }, s.name), h("span", { className: "small soft cut" }, `${kindOf(s).name}${version(s)}`), state(s))), powerButton(s, true)))), hold,
        (kids) => { const ids = kids.map((k) => k.dataset.id); ids.splice(at, 0, main.id); reorder(ids); }),
      h("div", { className: "thirds" }, START.map(([k, t, d]) => h("button", { className: "egg", onclick: wish(k) }, block(k), h("span", {}, h("b", {}, t), h("small", {}, d)))))), aside)));
  if (kept) $("#main").scrollTop = kept;
  side();
  if (!S.feed) loadFeed();
}
function feature(s) {
  const run = s.phase === "running", link = s.tunnel.live?.state === "online" && s.tunnel.live.page, lan = `${S.about.lanIp || "localhost"}:${s.port}`;
  return h("article", { className: "feature tile", "data-id": s.id, oncontextmenu: (e) => serverMenu(e, s) }, cover(s, false, { className: "pict" + (isUp(s) ? "" : " off") }),
    h("button", { className: "over", "aria-label": `Open ${s.name}`, onclick: () => go("server", s.id) }),
    h("div", { className: "words" }, state(s), h("h2", {}, s.name), h("p", {}, `${kindOf(s).name}${version(s)}`, s.pack && `, ${s.pack}`, !run && s.lastStart ? `. Last on ${ago(s.lastStart)}` : ""),
      run && s.players.length > 0 && h("div", { className: "crowd" }, s.players.slice(0, 6).map((p) => face(p)), h("span", {}, s.players.length > 3 ? `${s.players.slice(0, 2).join(", ")} and ${s.players.length - 2} more` : s.players.join(", "))),
      h("div", { className: "row" }, powerButton(s), run && h("button", { className: "btn big", onclick: () => copy(link || lan, link ? "Link copied. Anyone who has it can try to join, so share it like a password." : "Address copied. It works for anyone on your home network.") }, icon(link ? "link" : "copy"), link ? "Copy join link" : "Copy home address"), h("button", { className: "btn big", onclick: () => go("server", s.id) }, "Open"))));
}
function side() {
  if (!aside?.isConnected && !aside) return;
  const a = S.about, used = a.totalMb - a.freeMb, up = S.servers.filter(isUp), d = S.drive, latest = S.servers.filter((s) => s.lastBackup).sort((x, y) => y.lastBackup - x.lastBackup)[0], never = S.servers.filter((s) => !s.lastBackup && s.lastStart).length;
  const meter = (t, v, pc, warn) => h("div", { className: "meter" }, h("div", { className: "gauge" }, h("span", { className: "soft small" }, t), h("span", { className: "small" }, v)), h("div", { className: "bar" + (warn ? " warn" : "") }, h("i", { style: { "--v": Math.min(100, pc) + "%" } })));
  fill(aside, h("section", { className: "card stack" }, h("h2", {}, "Backups"), h("p", { className: "soft" }, latest ? [h("b", { style: { color: "var(--ink)" } }, latest.name), ` was backed up ${ago(latest.lastBackup)}.`] : "Nothing is backed up yet.", never > 0 && latest ? ` ${plural(never, "server")} ${never === 1 ? "has" : "have"} no backup.` : ""),
      h("div", { className: "row" }, star().lastStart > 0 && h("button", { className: "btn slim", onclick: (e) => busy(e.currentTarget, "Backing up…", () => backUp(star())) }, `Back up ${star().name}`), d?.on ? h("button", { className: "btn slim bare", onclick: () => go("cloud") }, icon("cloud"), d.work ? "Copying to Drive…" : "In Google Drive") : d?.available && h("button", { className: "btn slim", onclick: (e) => busy(e.currentTarget, null, connect) }, icon("cloud"), "Connect Google Drive"))),
    h("section", { className: "card stack" }, h("h2", {}, "This PC"), meter("Memory", `${gb(a.freeMb)} free of ${gb(Math.round(a.totalMb / 1024) * 1024)}`, (used / a.totalMb) * 100, a.freeMb < 1500), up.length > 0 && h("p", { className: "small soft" }, `Your running servers may use up to ${gb(up.reduce((n, s) => n + s.memoryMb, 0))}.`), h("div", { className: "gauge" }, h("span", { className: "soft small" }, "Disk for servers"), h("span", { className: "small", style: a.freeDisk < 5e9 ? { color: "var(--warn)" } : {} }, `${size(a.freeDisk)} free`))),
    h("section", { className: "card stack" }, h("div", { className: "row" }, h("h2", { className: "grow" }, "What happened"), S.feed?.length > 0 && h("button", { className: "btn bare slim", onclick: () => call("feed_clear").then(loadFeed, oops) }, "Clear")),
      S.feed?.length ? h("ul", { className: "feed" }, S.feed.slice(0, 12).map((e) => { const [i, w] = DID[e.what] || ["next", () => e.what]; return h("li", { className: e.what }, icon(i), h("span", { className: "grow" }, w(e)), h("time", { title: new Date(e.time * 1000).toLocaleString() }, ago(e.time))); })) : h("p", { className: "soft small" }, "Joins, starts, crashes and backups show up here.")));
}
export const homeSide = () => S.page === "home" && S.servers.length && side();
