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
  home: "M4 5h7v6H4zM13 5h7v6h-7zM4 13h7v6H4zM13 13h7v6h-7z", plus: "M12 5v14M5 12h14", link: "M10 14a4 4 0 0 0 5.7 0l3-3A4 4 0 0 0 13 5.300l-1 1M14 10a4 4 0 0 0-5.700 0l-3 3A4 4 0 0 0 11 18.700l1-1",
  gear: "M4 7h9M17 7h3M4 17h3M11 17h9M15 4.500v5M9 14.500v5", play: "M8 5.500v13l10.500-6.500z", stop: "M7 7h10v10H7z", redo: "M19 12a7 7 0 1 1-2.200-5.100M19 4v4h-4", copy: "M9 9h10v10H9zM15 9V5H5v10h4", folder: "M3.500 18.500v-13h6l2 2.500h9v10.500z",
  people: "M9 11a3.500 3.500 0 1 0 0-7 3.500 3.500 0 0 0 0 7M2.500 20c0-3.600 2.900-6 6.500-6s6.500 2.400 6.500 6M16 4.300a3.500 3.500 0 0 1 0 6.400M18 14.400c2.100.8 3.500 2.900 3.500 5.600", phone: "M7.500 3h9v18h-9zM11 18h2", spark: "M12 4v5M12 15v5M4 12h5M15 12h5",
  file: "M6 3.500h8l4 4v13H6zM14 3.500v4h4", pen: "M5 19l1-4L16.500 4.500l3 3L9 18zM14 7l3 3", bin: "M5 7h14M9.500 7V4.500h5V7M7 7l1 12.500h8L17 7", next: "M9.500 6l6 6-6 6", up: "M12 19V5M6 11l6-6 6 6", box: "M4 8l8-4 8 4v8l-8 4-8-4zM4 8l8 4 8-4M12 12v8", close: "M6 6l12 12M18 6L6 18", down: "M12 4v12M6.500 11l5.500 5.500 5.500-5.500M5 20h14",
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

export function toast(text, bad) {
  const t = h("div", { className: "toast" + (bad ? " bad" : "") }, String(text));
  $("#toasts").append(t);
  setTimeout(() => t.remove(), bad ? 9000 : 4000);
}
export const oops = (e) => toast(e?.message || e, true);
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
    d.style.width = wide ? "min(620px, 92vw)" : "";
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

export const choose = (options, value, onpick, props) => h("select", { ...props, onchange: (e) => onpick?.(e.target.value) }, options.map(([v, t]) => h("option", { value: v, selected: String(v) === String(value) }, t)));
export const segment = (options, value, onpick, label) => {
  const box = h("div", { className: "seg", role: "group", "aria-label": label }, options.map(([v, t]) => h("button", { type: "button", "aria-pressed": String(v === value), onclick: (e) => { for (const b of box.children) b.setAttribute("aria-pressed", String(b === e.currentTarget)); onpick(v); } }, t)));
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
