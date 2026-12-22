// Small helpers every page uses.
const { core, event, window: tauriWindow } = window.__TAURI__;
export const call = (name, args) => core.invoke(name, args);
export const listen = event.listen, frame = () => tauriWindow.getCurrentWindow();
export const $ = (s, from = document) => from.querySelector(s);

/** Build an element. Text is always set as text, never as markup. */
export function h(tag, props, ...kids) {
  const el = document.createElement(tag);
  for (const [k, v] of Object.entries(props || {})) {
    if (v == null || v === false) continue;
    if (k.startsWith("on")) el.addEventListener(k.slice(2), v);
    else if (k === "style") for (const [n, x] of Object.entries(v)) el.style.setProperty(n, x);
    else if (k in el && k !== "list" && k !== "form") el[k] = v;
    else el.setAttribute(k, v === true ? "" : v);
  }
  el.append(...real(kids));
  return el;
}
const real = (kids) => kids.flat(9).filter((x) => x != null && x !== false);
/** Replace what is inside an element, leaving out parts that are switched off. */
export const fill = (el, ...kids) => (el.replaceChildren(...real(kids)), el);

const ICONS = {
  map: "M4 6.5l5-2 6 2.5 5-2v12.5l-5 2-6-2.500-5 2zM9 4.500v12.500M15 7v12.500", pin: "M12 20.5s6.500-5.700 6.500-10.500a6.500 6.500 0 0 0-13 0c0 4.800 6.500 10.500 6.500 10.500M12 12.300a2.300 2.300 0 1 0 0-4.600 2.300 2.300 0 0 0 0 4.600", minus: "M5 12h14", grow: "M4.500 9.500v-5h5M19.500 9.500v-5h-5M4.500 14.500v5h5M19.500 14.500v5h-5", photo: "M4 7.500h4l1.500-2.500h5L16 7.500h4v11H4zM12 16a3.200 3.200 0 1 0 0-6.400 3.200 3.200 0 0 0 0 6.400", sun: "M12 16a4 4 0 1 0 0-8 4 4 0 0 0 0 8M12 2.500v2.500M12 19v2.500M2.500 12h2.500M19 12h2.500M5.300 5.300l1.800 1.800M16.900 16.900l1.800 1.800M18.700 5.300l-1.800 1.800M7.100 16.900l-1.800 1.800", flag: "M6 21V4.500M6 5h11.500l-2.500 4 2.500 4H6",
  fly: "M3.5 11.5L20.500 4 14 20.500l-3-6.500zM11 14l9.500-10",
  home: "M4 5h7v6H4zM13 5h7v6h-7zM4 13h7v6H4zM13 13h7v6h-7z", plus: "M12 5v14M5 12h14", link: "M10 14a4 4 0 0 0 5.7 0l3-3A4 4 0 0 0 13 5.3l-1 1M14 10a4 4 0 0 0-5.7 0l-3 3A4 4 0 0 0 11 18.7l1-1",
  gear: "M4 7h9M17 7h3M4 17h3M11 17h9M15 4.5v5M9 14.5v5", play: "M8 5.5v13l10.5-6.5z", stop: "M7 7h10v10H7z", redo: "M19 12a7 7 0 1 1-2.2-5.1M19 4v4h-4", copy: "M9 9h10v10H9zM15 9V5H5v10h4", folder: "M3.5 18.5v-13h6l2 2.5h9v10.5z",
  people: "M9 11a3.5 3.5 0 1 0 0-7 3.5 3.5 0 0 0 0 7M2.5 20c0-3.6 2.9-6 6.5-6s6.5 2.4 6.5 6M16 4.3a3.5 3.5 0 0 1 0 6.4M18 14.4c2.100.8 3.5 2.9 3.5 5.6", phone: "M7.5 3h9v18h-9zM11 18h2", spark: "M12 4v5M12 15v5M4 12h5M15 12h5",
  file: "M6 3.5h8l4 4v13H6zM14 3.5v4h4", pen: "M5 19l1-4L16.5 4.5l3 3L9 18zM14 7l3 3", bin: "M5 7h14M9.5 7V4.5h5V7M7 7l1 12.5h8L17 7", next: "M9.5 6l6 6-6 6", up: "M12 19V5M6 11l6-6 6 6", box: "M4 8l8-4 8 4v8l-8 4-8-4zM4 8l8 4 8-4M12 12v8", close: "M6 6l12 12M18 6L6 18", find: "M10.5 17a6.5 6.5 0 1 0 0-13 6.5 6.5 0 0 0 0 13M15.5 15.5L20 20", cloud: "M7 18.5a4.5 4.5 0 0 1-.4-9A6 6 0 0 1 18 8.8a4.9 4.9 0 0 1-.8 9.7z", tick: "M5 12.5l4.5 4.5L19 7.5", look: "M12 3.5a8.5 8.5 0 1 0 0 17c1.5 0 2-1 1.7-2.2-.5-1.900.6-3.3 2.4-3.3H18a2.5 2.5 0 0 0 2.5-2.700C20.2 7.3 16.5 3.5 12 3.5M8 11.5h.01M11 7.8h.01M15.5 8.8h.01", crown: "M4 17.5l-1-9 5 3.5 4-6.5 4 6.5 5-3.5-1 9z", out: "M14 5h5v14h-5M10 8l-4 4 4 4M6 12h9", cog: "M4 7h9M17 7h3", term: "M5 7l5 5-5 5M12.5 17H19", bell: "M6 16.5V11a6 6 0 0 1 12 0v5.5l1.5 1.5h-15zM10 20.5h4", down: "M12 4v12M6.5 11l5.5 5.5 5.5-5.5M5 20h14",
};
export function icon(name) {
  const s = document.createElementNS("http://www.w3.org/2000/svg", "svg"), p = document.createElementNS(s.namespaceURI, "path");
  s.setAttribute("viewBox", "0 0 24 24"); s.setAttribute("class", "ico"); s.setAttribute("aria-hidden", "true"); p.setAttribute("d", ICONS[name]); s.append(p);
  return s;
}

export const plural = (n, one) => `${n} ${one}${n === 1 ? "" : "s"}`;
export const gb = (mb) => (mb < 1000 ? `${mb} MB` : `${+(mb / 1024).toFixed(1)} GB`);
export const size = (b) => (b >= 1e9 ? `${(b / 1e9).toFixed(1)} GB` : b >= 1e6 ? `${(b / 1e6).toFixed(b < 1e7 ? 1 : 0)} MB` : b >= 1e3 ? `${Math.round(b / 1e3)} KB` : `${b} B`);
export const when = (secs) => new Intl.DateTimeFormat(undefined, { weekday: "short", day: "numeric", month: "short", hour: "numeric", minute: "2-digit" }).format(secs * 1000);

let lastUndo = null;
/** A message at the top. `act` is [word, job] for something the user can still do about it. */
export function toast(text, bad, act) {
  const t = h("div", { className: "toast" + (bad ? " bad" : "") }, h("span", {}, String(text)));
  const bye = () => { if (lastUndo === run) lastUndo = null; clearTimeout(timer); t.classList.add("bye"); setTimeout(() => t.remove(), window.look.still() ? 0 : 170); };
  const run = act && (() => { bye(); Promise.resolve(act[1]()).catch(oops); });
  if (act) t.append(h("button", { className: "link", onclick: run }, act[0]));
  if (act?.[0] === "Undo") lastUndo = run;
  let timer = setTimeout(bye, bad || act ? 9000 : 4000);
  t.onpointerenter = () => clearTimeout(timer); t.onpointerleave = () => (timer = setTimeout(bye, 2500));
  $("#toasts").append(t);
  t.bye = bye;
  while ($("#toasts").childElementCount > 4) $("#toasts").firstChild.remove();
  return bye;
}
export const undone = (text, back) => toast(text, false, ["Undo", back]);
document.addEventListener("keydown", (e) => { if (e.ctrlKey && !e.shiftKey && e.key.toLowerCase() === "z" && lastUndo && !e.target.closest("input, textarea")) { e.preventDefault(); lastUndo(); } });
/** What went wrong lately, for a problem report. It stays in this window. */
export const faults = [];
const fault = (t) => { if (faults.push(String(t)) > 20) faults.shift(); };
addEventListener("error", (e) => fault(`${e.message} at ${String(e.filename).split("/").pop()}:${e.lineno}`)); addEventListener("unhandledrejection", (e) => fault(e.reason?.stack || e.reason));
export const oops = (e) => { fault(e?.stack || e); toast(e?.message || e, true); };
export const copy = async (text, said) => { try { await navigator.clipboard.writeText(text); toast(said); } catch { oops("Could not copy. Select the text and press Ctrl+C."); } };

/** Run a job with its button switched off, and show any error. Gives undefined when it failed. */
export async function busy(btn, words, job) {
  const old = [...btn.childNodes];
  btn.disabled = true;
  if (words) btn.replaceChildren(words);
  try { return (await job()) ?? null; } catch (e) { oops(e); } finally { btn.disabled = false; if (words) btn.replaceChildren(...old); }
}

/** A dialog. `kids` gets a function that closes it with a result. */
export function sheet(title, kids, wide) {
  const d = $("#ask");
  return new Promise((done) => {
    let out;
    d.style.width = wide === true ? "min(620px, 92vw)" : wide || "";
    d.onclose = () => done(out);
    fill(d, h("h2", {}, title), kids((v) => { out = v; d.close(); }));
    d.showModal();
  });
}
export const ask = (title, text, yes, style = "bad") => sheet(title, (end) => [h("p", {}, text), h("div", { className: "ends" }, h("button", { className: "btn", onclick: () => end() }, "Cancel"), h("button", { className: "btn " + style, onclick: () => end(true) }, yes))]);
export const prompt = (title, label, value, yes) => sheet(title, (end) => {
  const i = h("input", { type: "text", value, spellcheck: false });
  return h("form", { className: "stack", onsubmit: (e) => { e.preventDefault(); if (i.value.trim()) end(i.value.trim()); } }, h("label", { className: "field" }, label, i), h("div", { className: "ends" }, h("button", { type: "button", className: "btn", onclick: () => end() }, "Cancel"), h("button", { className: "btn hot" }, yes)));
});

export const choose = (options, value, onpick, props) => h("select", { ...props, onchange: (e) => onpick?.(e.target.value, e.target) }, options.map(([v, t]) => h("option", { value: v, selected: String(v) === String(value) }, t)));
export const segment = (options, value, onpick, label) => {
  const box = h("div", { className: "seg", role: "group", "aria-label": label }, options.map(([v, t]) => h("button", { type: "button", "aria-pressed": String(v === value), onclick: (e) => { for (const b of box.children) b.setAttribute("aria-pressed", String(b === e.currentTarget)); glide(e.currentTarget, box); onpick(v); } }, t)));
  const now = [...box.children].find((b) => b.getAttribute("aria-pressed") === "true");
  if (now) now.prepend(h("i", { className: "glider" }));
  return box;
};
export const flip = (title, text, on, onset) => h("label", { className: "toggle" }, h("span", {}, h("b", {}, title), h("span", { className: "hint" }, text)), h("input", { type: "checkbox", className: "switch", checked: on, onchange: (e) => onset(e.target.checked, e.target) }));
export function memorySlider(total, value, onpick) {
  const max = Math.max(1024, Math.floor(((total || 8192) * 0.75) / 512) * 512), label = h("span", {}, gb(value));
  const paint = () => { el.style.setProperty("--v", ((el.value - 512) / Math.max(1, max - 512)) * 100 + "%"); label.textContent = gb(+el.value); };
  const el = h("input", { type: "range", min: 512, max, step: 256, "aria-label": "Memory", oninput: () => { paint(); onpick(+el.value); } });
  el.value = value; paint();
  return h("label", { className: "field" }, h("span", {}, "Memory: ", label), el, h("small", {}, `The most it may use. This PC has ${gb(Math.round((total || 0) / 1024) * 1024)}.`));
}

const AGO = new Intl.RelativeTimeFormat("en", { numeric: "auto" });
export function ago(secs) {
  const d = Date.now() / 1000 - secs;
  if (d < 60) return "just now";
  for (const [n, u] of [[86400, "day"], [3600, "hour"], [60, "minute"]]) if (d >= n) return d > 86400 * 30 ? new Intl.DateTimeFormat(undefined, { day: "numeric", month: "short", year: "numeric" }).format(secs * 1000) : AGO.format(-Math.floor(d / n), u);
}
export const face = (name) => h("div", { className: "face", "aria-hidden": "true", style: { "--h": [...name].reduce((a, c) => (a * 31 + c.codePointAt(0)) % 360, 7) } }, [...name][0]?.toUpperCase() || "?");

// ---- movement: only ever moves what is already there, so nothing waits for it ----

const SPRING = "linear(0, .012 2%, .05 4.2%, .212 9.2%, .598 18.8%, .778 24.2%, .908 29.8%, .984 35%, 1.022 40.8%, 1.034 47.5%, 1.028 55.5%, 1.006 74%, 1)", spots = {};
/** Slide the highlight of a group to its new place. `group` is the box it lives in, or a name when that box is redrawn. */
export function glide(el, group) {
  if (!el) return;
  const old = typeof group === "string" ? spots[group] : $(".glider", group)?.parentElement.getBoundingClientRect(), r = el.getBoundingClientRect(), g = h("i", { className: "glider" });
  if (typeof group === "string") spots[group] = r; else $(".glider", group)?.remove();
  $(":scope > .glider", el)?.remove(); el.prepend(g);
  if (!old || window.look.still() || (old.x === r.x && old.y === r.y) || !old.width) return;
  if (r.width < g.offsetWidth || !g.offsetWidth) return;
  const inset = r.width - g.offsetWidth, tall = g.offsetHeight > 8;
  g.animate([{ translate: `${old.x - r.x}px ${old.y - r.y}px`, width: Math.max(0, old.width - inset) + "px", ...(tall && { height: old.height + "px" }) }, { translate: "0 0", width: r.width - inset + "px", ...(tall && { height: r.height + "px" }) }], { duration: 480, easing: SPRING });
}
/** New content comes in from the side it belongs on. */
export function enter(el, dx, dy) {
  if (!el || window.look.still()) return;
  el.getAnimations().forEach((a) => a.cancel());
  el.animate([{ opacity: 0, translate: `${dx}px ${dy}px` }, { opacity: 1, offset: 0.45 }, { opacity: 1, translate: "0 0" }], { duration: 340, easing: "cubic-bezier(.2,.8,.2,1)" });
}

/** A right-click menu. Items: [words, icon, job, { bad, off }], a string for a heading, or null for a line. */
export function menu(e, items) {
  e.preventDefault(); e.stopPropagation(); $(".menu")?.remove();
  const back = document.activeElement, close = () => { m.remove(); for (const [t, n] of ends) t.removeEventListener(n, stop, true); back?.focus?.({ preventScroll: true }); };
  const m = h("div", { className: "menu", role: "menu", tabIndex: -1, onkeydown: (k) => {
    const all = [...m.querySelectorAll("button:not(:disabled)")], i = all.indexOf(document.activeElement);
    if (k.key === "Escape" || k.key === "Tab") { k.preventDefault(); close(); } else if (k.key === "ArrowDown") all[(i + 1) % all.length].focus(); else if (k.key === "ArrowUp") all[(i - 1 + all.length) % all.length].focus(); else return;
    k.preventDefault(); k.stopPropagation();
  } }, real(items.map((x) => (x === null ? h("hr") : typeof x === "string" ? h("div", { className: "title cut" }, x) : x && h("button", { role: "menuitem", className: x[3]?.bad ? "bad" : "", disabled: !!x[3]?.off, onclick: () => { close(); Promise.resolve(x[2]()).catch(oops); } }, icon(x[1]), x[0]))).map((x) => x || false)));
  // Moving focus into the menu blurs what had it before: only the whole window losing focus counts.
  const stop = (k) => { if (k.type === "blur" ? k.target === window : !m.contains(k.target)) close(); }, ends = [[document, "pointerdown"], [window, "blur"], [document, "wheel"], [window, "resize"]];
  document.body.append(m);
  const at = e.clientX || e.clientY ? { x: e.clientX, y: e.clientY } : (() => { const r = e.target.getBoundingClientRect(); return { x: r.x + 20, y: r.y + 20 }; })();
  const right = at.x + m.offsetWidth > innerWidth - 6, up = at.y + m.offsetHeight > innerHeight - 6;
  m.style.left = Math.max(6, right ? at.x - m.offsetWidth : at.x) + "px"; m.style.top = Math.max(6, up ? Math.min(at.y, innerHeight - 6) - m.offsetHeight : at.y) + "px"; m.style.transformOrigin = `${right ? "right" : "left"} ${up ? "bottom" : "top"}`;
  for (const [t, n] of ends) t.addEventListener(n, stop, true);
  m.focus({ preventScroll: true });
}

/** Drag the children of `box` into another order. `hold(true)` runs while one is in the air. */
export function sortable(box, hold, done) {
  box.addEventListener("pointerdown", (e) => {
    const el = [...box.children].find((c) => c.contains(e.target));
    if (!el || e.button || box.childElementCount < 2 || e.target.closest(".btn")) return;
    const kids = [...box.children], from = kids.indexOf(el);
    let spot = null, to = from;
    const move = (m) => {
      const dx = m.clientX - e.clientX, dy = m.clientY - e.clientY;
      if (!spot) {
        if (Math.hypot(dx, dy) < 7) return;
        spot = kids.map((k) => k.getBoundingClientRect()); el.setPointerCapture(e.pointerId); hold(true); box.classList.add("shifting"); el.classList.add("moving"); el.style.position = "relative";
      }
      el.style.translate = `${dx}px ${dy}px`;
      const me = spot[from], x = me.x + dx + me.width / 2, y = me.y + dy + me.height / 2, far = (r) => Math.hypot(r.x + r.width / 2 - x, r.y + r.height / 2 - y);
      to = spot.reduce((b, r, i) => (far(r) < far(spot[b]) ? i : b), 0);
      kids.forEach((k, i) => { if (k === el) return; const j = i > from && i <= to ? i - 1 : i < from && i >= to ? i + 1 : i; k.style.translate = `${spot[j].x - spot[i].x}px ${spot[j].y - spot[i].y}px`; });
    };
    const drop = (u) => {
      for (const [n, f] of [["pointermove", move], ["pointerup", drop], ["pointercancel", drop]]) window.removeEventListener(n, f);
      if (!spot) return;
      window.addEventListener("click", (c) => { c.stopPropagation(); c.preventDefault(); }, { capture: true, once: true, signal: AbortSignal.timeout(60) });
      if (u.type === "pointercancel") to = from;
      const end = () => { for (const k of kids) k.style.translate = ""; el.style.position = ""; el.classList.remove("moving"); box.classList.remove("shifting"); hold(false); if (to !== from) { kids.splice(to, 0, ...kids.splice(from, 1)); done(kids); } };
      if (window.look.still()) return end();
      el.animate([{ translate: el.style.translate }, { translate: `${spot[to].x - spot[from].x}px ${spot[to].y - spot[from].y}px` }], { duration: 200, easing: "cubic-bezier(.2,.8,.2,1)", fill: "forwards" }).finished.then((a) => { a.cancel(); end(); });
    };
    for (const [n, f] of [["pointermove", move], ["pointerup", drop], ["pointercancel", drop]]) window.addEventListener(n, f);
  });
  return box;
}
