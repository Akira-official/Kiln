// Themes, colours, comfort, and which Windows notifications to show.
import { $, busy, call, flip, h, oops, segment } from "./kit.js";

export const look = window.look;
const COLOURS = [["#e8783a", "Kiln orange"], ["#e0525c", "Red"], ["#d868a4", "Pink"], ["#9274dd", "Violet"], ["#4d8fe0", "Blue"], ["#2fa7a0", "Teal"], ["#58a65c", "Green"], ["#c79a35", "Gold"], ["#8a9099", "Graphite"]];
const { theme } = look, KEEP = ["theme", "accent", "covers", "size", "room", "motion", "glass"];

/** Windows' own parts: the frame's theme, the see-through material behind the side, and the text size. */
async function native() {
  const on = await call("look", { theme: look.theme === "system" ? "system" : look.shown(), dark: look.shown() !== "light", glass: look.glass && look.shown() !== "black", zoom: look.size }).catch(() => false);
  document.documentElement.classList.toggle("glass", on === true);
}
export function setLook(x) {
  const paint = () => { Object.assign(look, x); look.paint(); };
  const colours = "theme" in x || "accent" in x || "glass" in x;
  if (colours && !look.still() && document.startViewTransition) document.startViewTransition(paint); else paint();
  localStorage.look = JSON.stringify(Object.fromEntries(KEEP.map((k) => [k, look[k]])));
  if ("theme" in x || "glass" in x || "size" in x) native();
}
look.dark.addEventListener("change", () => { look.paint(); native(); }); look.stillness.addEventListener("change", look.paint);
native();

// ---- a server's own colour --------------------------------------------------------

const tints = JSON.parse(localStorage.tints || "{}");
/** The strongest colour in a picture. It only ever looks at a tiny copy. */
function strongest(img) {
  const n = 28, c = new OffscreenCanvas(n, n).getContext("2d", { willReadFrequently: true });
  c.drawImage(img, 0, 0, n, n);
  const d = c.getImageData(0, 0, n, n).data, bins = Array.from({ length: 24 }, () => [0, 0, 0, 0]);
  for (let i = 0; i < d.length; i += 4) {
    const [r, g, b] = [d[i], d[i + 1], d[i + 2]], hi = Math.max(r, g, b), lo = Math.min(r, g, b), w = hi - lo;
    if (w < 24 || hi < 40) continue;
    const hue = (hi === r ? ((g - b) / w + 6) % 6 : hi === g ? (b - r) / w + 2 : (r - g) / w + 4) * 4, x = bins[hue % 24 | 0], k = (w / hi) * w;
    x[0] += k; x[1] += r * k; x[2] += g * k; x[3] += b * k;
  }
  const [k, r, g, b] = bins.sort((a, z) => z[0] - a[0])[0];
  return k < 900 ? "" : "#" + [r, g, b].map((v) => Math.round(v / k).toString(16).padStart(2, "0")).join("");
}
export async function tint(box, img, name) {
  if (!look.covers) return;
  const use = (c) => { if (c) { box.classList.add("tint"); box.style.setProperty("--accent", c); } };
  if (name in tints) return use(tints[name]);
  try { if (!img.complete || !img.naturalWidth) await new Promise((r) => img.addEventListener("load", r, { once: true })); const c = strongest(img); if (name !== "own") { tints[name] = c; localStorage.tints = JSON.stringify(tints); } if (box.isConnected || !box.parentNode) use(c); } catch { /* a picture that will not open has no colour */ }
}

// ---- in Kiln settings ------------------------------------------------------------------

export function lookCard() {
  const pic = (a, b, c) => h("span", { "aria-hidden": "true" }, h("i", { style: { background: a } }), h("i", { style: { background: b, "--c": c } }));
  const both = h("span", { "aria-hidden": "true", style: { "grid-template-columns": "1fr 1fr" } }, h("i", { style: { background: "#f5f6f7", "--c": "#fff" } }), h("i", { style: { background: "#121314", "--c": "#26282b" } }));
  const themes = h("div", { className: "themes", role: "group", "aria-label": "Theme" }, [["system", "Match Windows", both], ["light", "Light", pic("#e2e4e7", "#f5f6f7", "#fff")], ["dark", "Dark", pic("#1c1d20", "#121314", "#26282b")], ["black", "Black, for OLED", pic("#0d0e0f", "#000", "#1b1c1f")]].map(([k, t, p]) =>
    h("button", { "aria-pressed": String(look.theme === k), onclick: (e) => { for (const b of themes.children) b.setAttribute("aria-pressed", String(b === e.currentTarget)); setLook({ theme: k }); } }, p, t)));
  const own = !COLOURS.some((c) => c[0] === look.accent), mark = (el) => { for (const b of dots.children) b.setAttribute("aria-pressed", String(b === el)); };
  const dots = h("div", { className: "dots", role: "group", "aria-label": "Colour" }, COLOURS.map(([c, t]) => h("button", { title: t, "aria-label": t, "aria-pressed": String(look.accent === c), style: { "--c": c }, onclick: (e) => { mark(e.currentTarget); setLook({ accent: c }); } })),
    h("label", { title: "Pick any colour", "aria-pressed": String(own) }, h("input", { type: "color", value: look.accent, "aria-label": "Pick any colour", oninput: (e) => { mark(e.target.parentElement); Object.assign(look, { accent: e.target.value }); look.paint(); }, onchange: (e) => setLook({ accent: e.target.value }) })));
  const field = (t, el, hint) => h("div", { className: "field" }, t, el, hint && h("small", {}, hint));
  return h("section", { className: "card stack", id: "look" }, h("h2", {}, "Look and feel"), themes, field("Colour", dots),
    h("div", { className: "form" }, field("Text size", segment([[0.9, "Small"], [1, "Normal"], [1.1, "Large"], [1.25, "Largest"]], look.size, (size) => setLook({ size }), "Text size")),
      field("Spacing", segment([["roomy", "Roomy"], ["compact", "Compact"]], look.room, (room) => setLook({ room }), "Spacing"))),
    h("div", {}, flip("Colour each server from its picture", "Buttons on a server's page take the strongest colour in its cover.", look.covers, (covers) => setLook({ covers })),
      flip("See-through side", "Lets your wallpaper shine through softly. Needs Windows 11. Turn it off on a slow PC.", look.glass, (glass) => setLook({ glass })),
      flip("Show players' skins", "Kiln asks Minecraft's own skin service for the skins of people who played on your servers.", localStorage.skins !== "off", (on) => (localStorage.skins = on ? "on" : "off")),
      flip("Less motion", "Things appear at once instead of sliding. Also follows Windows' own setting.", look.motion === "less", (on) => setLook({ motion: on ? "less" : "full" }))));
}

export function bellCard() {
  const box = h("section", { className: "card", hidden: true, style: { "padding-block": "8px" } });
  call("bell").then((b) => {
    const sw = (k, t, text) => flip(t, text, b[k], (on, el) => { b[k] = on; call("bell_set", { to: b }).catch((e) => { el.checked = b[k] = !on; oops(e); }); });
    box.hidden = false;
    box.append(h("div", { className: "row", style: { padding: "12px 0 4px" } }, h("h2", { className: "grow" }, "Windows notifications"), h("button", { className: "btn slim", onclick: (e) => busy(e.currentTarget, null, () => call("bell_test")) }, "Show me one")), h("p", { className: "small soft" }, "Only while Kiln's window is closed or behind something else."),
      sw("crashes", "Crashes", "Says what went wrong, when Kiln knows."), sw("joins", "Players joining", "One message for each friend who comes on."), sw("backups", "Backups", "When a backup or a Google Drive copy is finished, or could not be made."));
  }, () => {});
  return box;
}
