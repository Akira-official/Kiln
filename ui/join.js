// Joining a friend's server.
import { S } from "./app.js";
import { $, ago, busy, call, copy, fill, h, icon, oops, toast } from "./kit.js";
import { readyMods } from "./people.js";

const past = () => { try { return JSON.parse(localStorage.joined || "[]"); } catch { return []; } };
const keep = (x) => (localStorage.joined = JSON.stringify([x, ...past().filter((p) => p.link !== x.link && !(x.name && p.name === x.name && p.host === x.host))].slice(0, 6)));

export async function drawJoin() {
  const now = h("div", { className: "stack" }), before = h("div", { className: "stack" }), hint = h("div", { role: "status" }), offer = h("div");
  const link = h("input", { type: "text", placeholder: "Paste the link here", "aria-label": "Join link", spellcheck: false, autocomplete: "off" }), btn = h("button", { className: "btn hot big" }, "Connect");
  const show = (all) => fill(now, all.length > 0 && [h("h2", {}, "Connected now"), all.map((j) => { const p = past().find((x) => x.link === j.link); return h("section", { className: "card row live" }, h("i", { className: "dot" }), h("div", { className: "grow" }, h("h3", {}, p?.name || "A friend's server"), h("p", { className: "soft small" }, "In Minecraft: Multiplayer, Direct Connection"), h("p", { className: "big copyable" }, `127.0.0.1:${j.port}`)),
    h("button", { className: "btn hot", onclick: () => copy(`127.0.0.1:${j.port}`, "Address copied. Paste it in Minecraft.") }, icon("copy"), "Copy address"), h("button", { className: "btn", onclick: () => call("join_close", { port: j.port }).then(show, oops) }, "Disconnect")); })]);
  const recents = () => { const l = past(); fill(before, l.length > 0 && [h("div", { className: "row" }, h("h2", { className: "grow" }, "Joined before"), h("button", { className: "btn bare slim", onclick: () => { localStorage.removeItem("joined"); recents(); } }, "Clear")), h("div", { className: "list" }, l.map((p) => h("div", { className: "item" }, h("span", { className: "pic" }, icon("link")), h("div", { className: "grow" }, h("b", {}, p.name || "A friend's server"), h("p", {}, `${p.host ? p.host + ", " : ""}${p.game ? "Minecraft " + p.game + ", " : ""}${ago(p.at)}`)), h("button", { className: "btn slim", onclick: () => connect(p.link) }, "Join again")))), h("p", { className: "small soft" }, "Free links change when your friend restarts Kiln. If one stops working, ask for the new one.")]); };
  async function connect(text) {
    text = text.trim();
    if (!text) return link.focus();
    const all = await busy(btn, "Connecting…", () => call("join_open", { link: text }));
    if (!all) return;
    link.value = ""; fill(offer); S.profile = "";
    const port = all.at(-1).port, l = all.at(-1).link, need = await busy(btn, "Checking mods…", () => call("join_look", { link: text }));
    keep({ link: l, name: need?.name || "", host: need?.host || "", game: need?.game || "", at: Math.floor(Date.now() / 1000) }); show(all); recents();
    if (need?.game) fill(hint, h("p", { className: "note calm" }, `Use Minecraft ${need.game}.`));
    await readyMods(text, need, port);
    if (S.profile || (need?.loader && need.state === "ready")) fill(hint, h("p", { className: "note calm" }, h("b", {}, "Now: "), `restart the Minecraft Launcher, pick "${S.profile || need.name + " (Kiln)"}", press Play, then join ${need.name} from Multiplayer. If it isn't listed, use Direct Connection with the address above.`));
    else toast("Connected. Join from Minecraft with the address below.");
  }
  fill($("#main"), h("div", { className: "page wide" }, h("section", { className: "stage" }, h("img", { src: "art/clay-bridge.webp", alt: "", decoding: "sync", style: { "object-position": "50% 66%" } }), h("div", {}, h("h1", {}, "Join a friend's server"), h("p", {}, "Paste the link they sent you. If the server has mods, Kiln sets those up too."),
      h("form", { className: "paste", onsubmit: (e) => { e.preventDefault(); connect(link.value); } }, link, btn), offer)),
    hint, h("div", { className: "cols" }, h("div", { className: "stack roomy" }, now, before,
      h("div", { className: "thirds" }, [["1", "Your friend sends a link", "They copy it from their server's Network tab. It starts with https:// or mclink://."], ["2", "Kiln connects you", "It opens a safe path to their server and gets the right mods from Modrinth."], ["3", "Play", "Join from Multiplayer in Minecraft. Keep Kiln running until you're done."]].map(([n, t, x]) => h("section", { className: "card fact" }, h("span", { className: "num" }, n), h("h2", {}, t), h("p", { className: "soft" }, x))))),
    h("aside", { className: "stack" }, h("section", { className: "card stack" }, h("h2", {}, "If it doesn't work"), h("ul", { className: "steps soft" }, h("li", {}, "Check that your friend's server is on."), h("li", {}, "Ask for a fresh link. Free ones change often."), h("li", {}, "Use the same Minecraft version as the server."), h("li", {}, "Playing on the same Wi-Fi? Ask for the home address instead, it's faster."))), h("section", { className: "card stack" }, h("h2", {}, "Is it safe?"), h("p", { className: "soft" }, "The link only opens a path to that one server. Your friend can't see your PC or your files, and mods come from Modrinth, not from them."), h("p", { className: "small soft" }, "Links work with Kiln and with the TunnelCraft mod."))))));
  recents();
  const [all, clip] = await Promise.all([call("join_list").catch(() => []), call("clip_link").catch(() => null)]);
  show(all);
  if (clip && !all.some((j) => j.link === clip) && !link.value) fill(offer, h("button", { className: "btn", onclick: () => connect(clip) }, icon("copy"), "Use the link you just copied"));
}
