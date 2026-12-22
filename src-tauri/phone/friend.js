"use strict";
const $ = (s) => document.querySelector(s), key = location.hash.slice(1), LOADER = { fabric: "Fabric", quilt: "Quilt", forge: "Forge", neoforge: "NeoForge" };
/** Text only ever goes in as text: names come from someone else. */
function h(tag, props, ...kids) { const e = document.createElement(tag); for (const [k, v] of Object.entries(props || {})) k.startsWith("on") ? e.addEventListener(k.slice(2), v) : k in e ? (e[k] = v) : e.setAttribute(k, v); e.append(...kids.flat().filter((x) => x != null && x !== false)); return e; }
/** Parts that do not apply are left out rather than shown as "false". */
const fill = (...kids) => $("#main").replaceChildren(...kids.flat().filter((x) => x != null && x !== false && x !== ""));
function toast(t) { const el = $("#toast"); el.textContent = t; el.classList.add("show"); clearTimeout(toast.t); toast.t = setTimeout(() => el.classList.remove("show"), 4000); }
const say = (t, ...more) => fill(h("div", { className: "wait" }, h("p", {}, t), ...more));
async function ask(path) {
  let r;
  try { r = await fetch(path, { headers: { Authorization: "Bearer " + key } }); } catch { throw new Error("The server did not answer. It may be off, or this link may have changed."); }
  if (!r.ok) throw new Error((await r.json().catch(() => ({}))).error || "The server did not answer. It may be off, or this link may have changed.");
  return r;
}
async function copy(b) {
  try { await navigator.clipboard.writeText(location.href); b.textContent = "Copied"; setTimeout(() => (b.textContent = "Copy this link"), 2500); } catch { toast("Copy the address from your browser's address bar."); }
}
async function save(b, name) {
  b.disabled = true; b.textContent = "Making the pack…";
  try {
    const url = URL.createObjectURL(await (await ask("/api/pack")).blob());
    h("a", { href: url, download: name.replace(/[\\/:*?"<>|]/g, "_") + ".mrpack" }).click();
    setTimeout(() => URL.revokeObjectURL(url), 60000); toast("Saved. Open it with the Modrinth App or Prism Launcher.");
  } catch (e) { toast(e.message); } finally { b.disabled = false; b.textContent = "Save the mod pack"; }
}
const step = (n, title, ...kids) => h("li", {}, h("i", {}, n), h("div", {}, h("b", {}, title), ...kids));
async function start() {
  let n;
  try { n = await (await ask("/api/need")).json(); } catch (e) { return say(e.message, h("button", { onclick: () => { say("Asking the server…"); start(); } }, "Try again")); }
  document.title = "Join " + n.name;
  const modded = !!n.loader, mods = n.mods.length;
  fill(h("div", { className: "invite" }, h("img", { src: "/icon.png", alt: "" }), h("p", { className: "soft" }, n.host ? `${n.host} invites you to` : "You are invited to"), h("h1", {}, n.name),
      h("p", { className: "tags" }, h("span", {}, "Minecraft Java Edition" + (n.game ? " " + n.game : "")), modded && h("span", {}, LOADER[n.loader]), modded && h("span", {}, n.pack_name || (mods === 1 ? "1 mod" : `${mods} mods`)))),
    h("ol", { className: "steps" },
      step(1, "Get Kiln", h("p", {}, "It is free and small, and it connects Minecraft to this server" + (modded ? " and sets up the mods for you." : ".")), h("a", { className: "btn", href: "https://github.com/Akira-official/Kiln/releases/latest", target: "_blank", rel: "noopener noreferrer" }, "Download Kiln for Windows")),
      step(2, "Paste this link", h("p", {}, "In Kiln, choose Join with a link."), h("button", { className: "hot", onclick: (e) => copy(e.currentTarget) }, "Copy this link")),
      step(3, "Play", h("p", {}, modded ? "Kiln adds a ready-made profile to your Minecraft Launcher. Pick it and join." : "Kiln shows the address to type under Direct Connection."))),
    modded && h("details", {}, h("summary", {}, "I use another launcher"), h("p", { className: "soft" }, "Save the mods as a pack for the Modrinth App or Prism Launcher. You still need Kiln, or the TunnelCraft mod, to connect."), h("button", { onclick: (e) => save(e.currentTarget, n.name) }, "Save the mod pack")),
    n.by_hand.length > 0 && h("div", { className: "why" }, h("b", {}, "Ask the host for these. "), "Kiln could not find them on Modrinth: " + n.by_hand.join(", ") + "."),
    h("p", { className: "soft foot" }, "Not an official Minecraft product. Not approved by or associated with Mojang or Microsoft."));
}
if (key) start(); else say("This link is incomplete. Copy the whole link and open it again.");
