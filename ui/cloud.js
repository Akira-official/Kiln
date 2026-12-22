// Backups in the owner's own Google Drive.
import { S, go, isUp, put, reloadServers } from "./app.js";
import { $, ago, ask, busy, call, choose, copy, fill, flip, h, icon, listen, oops, plural, sheet, size, toast, undone, when } from "./kit.js";
import { follow } from "./make.js";

export const loadDrive = async () => { S.drive = await call("drive").catch(() => null); };
/** Google's sign-in for apps without a web address: a code to type at google.com/device. */
export async function codeSheet(title, text, start, poll, extra) {
  let on = true, won = null;
  const t = await call(start).catch((e) => (oops(e), null));
  if (!t) return null;
  await sheet(title, (end) => {
    (async () => {
      while (on) {
        await new Promise((r) => setTimeout(r, t.every * 1000 + 300));
        if (!on) return;
        try { const v = await call(poll, t.ticket ? { ticket: t.ticket } : {}); if (!v.wait) { on = false; won = v; end(); } } catch (e) { on = false; end(); oops(e); }
      }
    })();
    return [h("p", {}, text), h("ol", { className: "steps soft" }, h("li", {}, "Copy the code and open Google."), h("li", {}, "Paste it there and pick your account."), h("li", {}, extra || "Come back here. Kiln carries on by itself.")), h("div", { className: "code" }, t.code),
      h("div", { className: "ends" }, h("button", { className: "btn", onclick: () => end() }, "Cancel"), h("button", { className: "btn hot", onclick: async () => { await copy(t.code, "Code copied. Paste it at Google."); call("open_link", { which: "google" }).catch(oops); } }, icon("copy"), "Copy code and open Google"))];
  });
  on = false;
  return won;
}
export async function connect() {
  if (!(await codeSheet("Connect Google Drive", "Kiln can only see the files it puts there itself, never the rest of your Drive.", "drive_start", "drive_poll", "Leave the Google Drive box ticked, then come back here."))) return;
  await loadDrive(); S.space = S.cloud = null;
  toast("Google Drive is connected. The first copies are on their way.");
  if (S.page === "cloud") drawCloud(); else if (S.page === "home" || S.page === "people") go(S.page);
}
const drop = (c, then) => async () => { await call("drive_drop", { id: c.id, back: false }); await then(); undone("The copy is in your Google Drive's trash.", async () => { await call("drive_drop", { id: c.id, back: true }); await then(); }); };
const stage = (...kids) => h("section", { className: "stage" }, h("img", { src: "art/clay-shelf.webp", alt: "", decoding: "sync", style: { "object-position": "50% 72%" } }), h("div", {}, kids));

// ---- the page --------------------------------------------------------------------------

let box;
export async function drawCloud() {
  box = h("div", { className: "page wide" });
  if (!S.drive) await loadDrive();
  if (S.page !== "cloud") return;
  fill($("#main"), box); paint();
  if (S.drive?.on) load();
}
async function load() {
  const [space, all] = await Promise.all([call("drive_space").catch(() => null), call("drive_all").catch((e) => ({ error: String(e) }))]);
  S.space = space; S.cloud = all;
  if (S.page === "cloud") paint();
}
function working(d) {
  const w = d.work;
  if (!w) return null;
  const pc = w.total ? Math.floor((w.done * 100) / w.total) : 0;
  return h("section", { className: "card stack", role: "status" }, h("div", { className: "row" }, icon("cloud"), h("div", { className: "grow" }, h("b", {}, w.down ? `Getting ${w.name} from Google Drive` : `Copying ${w.name} to Google Drive`), h("p", { className: "small soft" }, `${size(w.done)} of ${size(w.total)}${d.waiting.length ? `, ${plural(d.waiting.length, "more")} waiting` : ""}`)), !w.down && h("button", { className: "btn slim", onclick: () => call("drive_stop").catch(oops) }, "Stop")), h("div", { className: "bar" }, h("i", { style: { "--v": pc + "%" } })));
}
function paint() {
  const d = S.drive;
  if (!box || !d) return;
  if (!d.on) return fill(box, stage(h("h1", {}, "Your worlds, safe even if this PC isn't"), h("p", {}, "Kiln copies your backups to your own Google Drive. Lose the PC, and you can bring every server back on a new one."),
      d.available ? h("div", { className: "row" }, h("button", { className: "btn hot big", onclick: (e) => busy(e.currentTarget, null, connect) }, icon("cloud"), "Connect Google Drive")) : h("p", { className: "small" }, "This copy of Kiln was built without Google sign-in.")),
    d.error && h("p", { className: "note" }, d.error),
    h("div", { className: "thirds" }, [["box", "Copies itself", "Each new backup goes up a moment after it is made, and is checked on arrival."], ["people", "Only Kiln's own files", "Google keeps everything else in your Drive hidden from Kiln."], ["redo", "Brings the whole server back", "World, mods, plugins and settings, on any PC with Kiln."]].map(([i, t, x]) => h("section", { className: "card fact" }, icon(i), h("h2", {}, t), h("p", { className: "soft" }, x)))),
    h("p", { className: "small soft" }, "Copies hold your server's own settings files, and some plugins keep passwords in theirs. They are as private as your Google account."));
  const all = Array.isArray(S.cloud) ? S.cloud : [], here = all.filter((c) => c.here), away = all.filter((c) => !c.here), sp = S.space;
  const save = (x) => call("drive_choose", { auto: d.auto, keep: d.keep, limit: d.limit, off: d.off, ...x }).catch(oops), mine = all.reduce((a, c) => a + c.copies.reduce((b, x) => b + x.size, 0), 0);
  const copies = (c, go) => h("details", {}, h("summary", {}, icon("next"), `${plural(c.copies.length, "copy").replace("copys", "copies")} in Drive`), h("div", { className: "list flat" }, c.copies.map((x) => h("div", { className: "item" }, h("div", { className: "grow" }, h("b", {}, when(x.at)), h("p", {}, `${x.auto ? "Automatic" : "Made by you"}, ${size(x.size)}`)), h("button", { className: "btn slim", onclick: (e) => go(e.currentTarget, x) }, c.here ? "Go back to this" : "Bring this back"), h("button", { className: "btn slim bare", onclick: (e) => busy(e.currentTarget, null, drop(x, load)) }, "Delete")))));
  fill(box, h("div", { className: "head" }, h("div", {}, h("h1", {}, "Cloud backups"), h("p", {}, `Connected to Google Drive as ${d.email}.`)), h("button", { className: "btn", onclick: async (e) => { const b = e.currentTarget; if (await ask("Disconnect Google Drive?", "Kiln forgets the connection and stops copying. What is already in your Drive stays there.", "Disconnect", "hot")) busy(b, null, async () => { await call("drive_leave"); await loadDrive(); drawCloud(); }); } }, "Disconnect")),
    d.error && h("section", { className: "note row" }, h("span", { className: "grow" }, d.error), h("button", { className: "btn slim", onclick: (e) => busy(e.currentTarget, null, () => save({})) }, "Try now")), working(d),
    h("div", { className: "cols" }, h("div", { className: "stack" },
      h("h2", {}, "On this PC"), S.servers.length ? h("div", { className: "list" }, S.servers.map((s) => {
        const c = here.find((x) => x.here === s.id), last = c?.copies[0], off = d.off.includes(s.id);
        return h("div", { className: "cloudrow" }, h("div", { className: "row" }, h("img", { className: "thumb", src: S.thumb(s), alt: "" }), h("div", { className: "grow" }, h("b", {}, s.name), h("p", { className: "small soft" }, off ? "Kept off Google Drive" : last ? `Last copy ${ago(last.at)}, ${size(last.size)}` : S.cloud ? "No copy yet" : "Checking…")),
          h("button", { className: "btn slim", disabled: !!d.work, onclick: (e) => busy(e.currentTarget, "Backing up…", async () => { const file = await call("backup_now", { id: s.id }); await call("drive_push", { id: s.id, file }); }) }, icon("cloud"), "Copy now"), h("input", { type: "checkbox", className: "switch", checked: !off, "aria-label": `Copy ${s.name} by itself`, title: "Copy by itself", onchange: (e) => save({ off: e.target.checked ? d.off.filter((x) => x !== s.id) : [...d.off, s.id] }) })),
          c?.copies.length > 0 && copies(c, (b, x) => back(b, s, x)));
      })) : h("p", { className: "soft" }, "No servers on this PC yet."),
      S.cloud?.error && h("p", { className: "note" }, S.cloud.error),
      away.length > 0 && [h("h2", {}, "Only in Google Drive"), h("p", { className: "soft small" }, "From another PC, or deleted here. Kiln makes the server again with its world, mods and settings."), h("div", { className: "list" }, away.map((c) => h("div", { className: "cloudrow" }, h("div", { className: "row" }, h("span", { className: "pic" }, icon("cloud")), h("div", { className: "grow" }, h("b", {}, c.name), h("p", { className: "small soft" }, `${S.kinds[c.kind]?.name || c.kind} ${c.version}, last copy ${ago(c.copies[0].at)}`)), h("button", { className: "btn hot slim", onclick: () => revive(c, c.copies[0]) }, "Bring it back")), copies(c, (b, x) => revive(c, x)))))]),
    h("aside", { className: "stack" }, h("section", { className: "card stack" }, h("h2", {}, "Space"), sp ? [h("p", { className: "big" }, size(mine)), h("p", { className: "small soft" }, "used by Kiln"), sp.total ? [h("div", { className: "bar quota" }, h("i", { style: { "--v": Math.min(100, (sp.used / sp.total) * 100) + "%" } })), h("p", { className: "small soft" }, `${size(sp.total - sp.used)} free of ${size(sp.total)}`)] : null] : h("p", { className: "soft" }, "Checking…")),
      h("section", { className: "card stack" }, h("h2", {}, "How it copies"), flip("Copy new backups by itself", "A moment after each one is made", d.auto, (auto) => save({ auto })), h("label", { className: "field" }, "Automatic copies to keep, per server", choose([3, 5, 10, 20].map((n) => [n, `Newest ${n}`]), d.keep, (v) => save({ keep: +v })), h("small", {}, "Older ones are deleted. The ones you make yourself stay.")), h("label", { className: "field" }, "Upload speed", choose([[0, "As fast as it goes"], [1, "Gentle, 1 MB a second"], [3, "3 MB a second"], [8, "8 MB a second"]], d.limit, (v) => save({ limit: +v })), h("small", {}, "Pick a slower one if friends lag while a copy goes up."))))));
}
async function back(btn, s, c) {
  if (isUp(s)) return oops("Stop the server first.");
  if (await ask(`Go back to ${when(c.at)}?`, `${s.name}'s world is replaced with this copy. Kiln backs up the current one first.`, "Go back", "hot")) await busy(btn, "Getting it…", async () => { await call("drive_restore", { id: s.id, copy: c.id }); toast(`${s.name} is back to ${when(c.at)}.`); });
}
async function revive(c, x) {
  if (!(await ask(`Bring back ${c.name}?`, `Kiln downloads the server again, then its world from ${when(x.at)}, ${size(x.size)}.`, "Bring it back", "hot"))) return;
  const spot = h("div"); fill(box, h("section", { className: "card stack" }, h("h2", {}, `Bringing back ${c.name}`), spot));
  try { const s = await follow(spot, () => call("drive_revive", { folder: c.folder, copy: x.id })); if (s?.id) { put(s); toast(`${c.name} is back.`); return go("server", s.id); } } catch (e) { oops(e); }
  await reloadServers(); drawCloud();
}
listen("drive", (e) => {
  const was = S.drive; S.drive = e.payload;
  if (S.page === "cloud") { if (was?.work && !e.payload.work && e.payload.on) load(); else if (!box?.contains(document.activeElement) || document.activeElement.tagName !== "SELECT") paint(); }
  bits.live?.(e.payload);
});

// ---- on a server's Backups tab ------------------------------------------------------------

const bits = { live: null };
export function cloudBits(s, still) {
  const card = h("section", { className: "card row" }), list = h("div", { className: "stack" });
  let only = [];
  const sent = (b) => S.drive?.sent?.[s.id]?.includes(b.file);
  const draw = () => {
    const d = S.drive;
    card.hidden = !d || (!d.on && !d.available);
    if (!d) return;
    const w = d.work?.id === s.id && d.work;
    fill(card, h("span", { className: "pic round" }, icon("cloud")), h("div", { className: "grow" }, h("b", {}, w ? (w.down ? "Getting a copy from Google Drive" : "Copying to Google Drive") : d.on ? "Also kept in Google Drive" : "Keep a copy in Google Drive"),
      h("p", { className: "small soft" }, w ? `${size(w.done)} of ${size(w.total)}` : !d.on ? "So your world is safe even if this PC breaks." : d.off.includes(s.id) ? "Turned off for this server." : d.error || (d.auto ? "New backups are copied by themselves." : "Copies are made only when you ask."))),
      h("button", { className: "btn slim", onclick: (e) => (d.on ? go("cloud") : busy(e.currentTarget, null, connect)) }, d.on ? "Manage" : "Connect"));
  };
  bits.live = () => (still() ? draw() : (bits.live = null));
  return { card, list,
    async load(all) {
      if (!S.drive) await loadDrive();
      draw(); fill(list);
      if (!S.drive?.on) return;
      call("drive_all").then((v) => {
        if (!still()) return;
        const have = new Set(all.map((b) => b.file));
        only = (v.find((c) => c.here === s.id)?.copies || []).filter((c) => !have.has(c.file));
        fill(list, only.length > 0 && [h("h2", {}, "Only in Google Drive"), h("div", { className: "list" }, only.map((c) => h("div", { className: "item" }, h("span", { className: "pic" }, icon("cloud")), h("div", { className: "grow" }, h("b", {}, when(c.at)), h("p", {}, size(c.size))), h("button", { className: "btn slim", onclick: (e) => back(e.currentTarget, s, c) }, "Go back to this"))))]);
      }, () => {});
    },
    mark: (b) => S.drive?.on && (sent(b) ? h("span", { className: "up1", title: "Also in Google Drive" }, icon("cloud"), "In Drive") : h("button", { className: "btn slim bare", onclick: (e) => busy(e.currentTarget, null, () => call("drive_push", { id: s.id, file: b.file })) }, icon("cloud"), "Copy to Drive")) };
}
