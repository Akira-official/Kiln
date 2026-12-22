// Descriptions from Modrinth, shown safely. They are Markdown mixed with HTML from strangers,
// so nothing of it is put on the page as it is: only known pieces are built again.
import { call, h, oops } from "./kit.js";

const esc = (s) => s.replace(/[&<>"]/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" })[c]);
const KEEP = { P: "p", H1: "h3", H2: "h3", H3: "h4", H4: "h4", H5: "h4", H6: "h4", UL: "ul", OL: "ol", LI: "li", B: "b", STRONG: "b", I: "i", EM: "i", U: "u", S: "s", DEL: "s", CODE: "code", PRE: "pre", BLOCKQUOTE: "blockquote", BR: "br", HR: "hr", TABLE: "table", THEAD: "thead", TBODY: "tbody", TR: "tr", TH: "th", TD: "td", DETAILS: "details", SUMMARY: "summary", KBD: "code" };
const DROP = new Set(["SCRIPT", "STYLE", "IFRAME", "OBJECT", "EMBED", "NOSCRIPT", "TEMPLATE", "FORM", "INPUT", "BUTTON", "TEXTAREA", "SELECT", "SVG", "MATH", "VIDEO", "AUDIO", "TITLE", "HEAD"]);

// People write things like <player> and mean just that. Only real HTML counts as HTML.
const HTML = new Set("a abbr b big blockquote br center code dd del details div dl dt em embed figure figcaption font form h1 h2 h3 h4 h5 h6 hr i iframe img input ins kbd li mark noscript object ol p picture pre q s script small source span strike strong style sub summary sup svg table tbody td tfoot th thead tr tt u ul video audio button select textarea template title".split(" "));
const plain = (s) => s.replace(/<(https:\/\/[^\s<>]{3,900})>/g, "$1").replace(/<(?!\/?([a-zA-Z][a-zA-Z0-9]*)(?=[\s/>]))/g, "&lt;").replace(/<(\/?)([a-zA-Z][a-zA-Z0-9]*)(?=[\s/>])/g, (m, _, t) => (HTML.has(t.toLowerCase()) ? m : "&lt;" + m.slice(1)));

function inline(s) {
  return s
    .replace(/!\[([^\]]{0,900})\]\(\s*<?([^\s)>]{1,6000})>?(?:\s+(?:"[^"\n]{0,300}"|'[^'\n]{0,300}'))?\s*\)/g, (_, a, u) => `<img alt="${esc(a.replace(/\s+/g, " "))}" src="${esc(u)}">`)
    .replace(/\[((?:[^[\]]|\[[^[\]\n]{0,200}\]){1,8000})\]\(\s*<?([^\s)>]{1,900})>?(?:\s+(?:"[^"\n]{0,300}"|'[^'\n]{0,300}'))?\s*\)/g, (_, t, u) => `<a href="${esc(u)}">${t}</a>`)
    .replace(/(^|[\s(])(https:\/\/[^\s<>()"']{3,500}[^\s<>()"'.,;:!?])/g, (_, a, u) => `${a}<a href="${esc(u)}">${esc(u)}</a>`)
    .replace(/\*\*\*([^*\n]{1,600})\*\*\*/g, "<b><i>$1</i></b>").replace(/\*\*([^]{1,900}?)\*\*/g, "<b>$1</b>").replace(/(^|\W)__([^_\n]{1,600})__(?=\W|$)/g, "$1<b>$2</b>")
    .replace(/(^|[^*\w])\*([^*\s][^*\n]{0,600})\*/g, "$1<i>$2</i>").replace(/(^|[\s(>])_([^_\s][^_\n]{0,600})_(?=[\s).,!?:;<]|$)/g, "$1<i>$2</i>").replace(/~~([^~\n]{1,600})~~/g, "<s>$1</s>")
    .replace(/\\([\\`*_{}[\]()#+\-.!|~>])/g, "$1");
}
function toHtml(text) {
  const code = [], hold = (html) => `\u0001${code.push(html) - 1}\u0002`;
  const lines = text.replace(/[\u0001\u0002]/g, "").replace(/\r\n?/g, "\n").replace(/<!--[\s\S]*?-->/g, "")
    .replace(/^[ \t]*(```+|~~~+)[^\n]*\n([\s\S]*?)(?:\n[ \t]*\1[^\n]*(?=\n|$)|$)/gm, (_, f, c) => "\n" + hold(`<pre>${esc(c)}</pre>`) + "\n").replace(/`([^`\n]{1,600})`/g, (_, c) => hold(`<code>${esc(c)}</code>`)).replace(/[^]+/, plain).split("\n");
  const out = [];
  let para = [];
  const lists = [];   // how deep each open list is, and its tag
  const flush = () => { if (para.length) { const t = inline(para.join("\n")); out.push(/^\s*\u0001\d+\u0002\s*$/.test(t) ? t : `<p>${t.replace(/ {2,}\n/g, "<br>")}</p>`); para = []; } };
  const close = (to = -1) => { while (lists.length && lists.at(-1).at > to) out.push(`</li></${lists.pop().tag}>`); };
  for (let i = 0; i < lines.length; i++) {
    const l = lines[i], t = l.trim();
    let m;
    if (!t) { flush(); if (!/^\s*(?:[-*+]|\d+[.)])\s|^\s{2,}\S/.test(lines[i + 1] || "")) close(); continue; }
    if ((m = /^(#{1,6})\s+(.*?)#*$/.exec(t))) { flush(); close(); out.push(`<h${m[1].length}>${inline(m[2])}</h${m[1].length}>`); continue; }
    if (/^([-*_])(?:\s*\1){2,}$/.test(t)) { flush(); close(); out.push("<hr>"); continue; }
    if (para.length === 1 && !lists.length && /^(=+|-+)$/.test(t) && !para[0].includes("|")) { out.push(`<h2>${inline(para[0])}</h2>`); para = []; continue; }
    if ((m = /^(\s*)([-*+]|\d+[.)])\s+(.*)$/.exec(l))) {
      flush();
      const at = m[1].replace(/\t/g, "    ").length, tag = /\d/.test(m[2]) ? "ol" : "ul", top = lists.at(-1);
      if (!top || at > top.at + 1) { lists.push({ at, tag }); out.push(`<${tag}><li>`); }
      else { close(at + 1); if (lists.length) out.push("</li><li>"); else { lists.push({ at, tag }); out.push(`<${tag}><li>`); } }
      out.push(inline(m[3].replace(/^#{1,6}\s+(.*?)#*$/, "**$1**"))); continue;
    }
    if (t[0] === ">") { flush(); close(); const q = [t]; while (/^\s*>/.test(lines[i + 1] || "")) q.push(lines[++i].trim()); out.push(`<blockquote>${inline(q.map((x) => x.replace(/^>\s?(\[!\w+\])?/, "").replace(/^\s*#{1,6}\s+(.*?)#*$/, "**$1**")).join("<br>"))}</blockquote>`); continue; }
    if (t.includes("|") && /^\|?\s*:?-+:?\s*(\|\s*:?-+:?\s*)+\|?$/.test((lines[i + 1] || "").trim())) {
      flush(); close();
      const row = (x, c) => `<tr>${x.trim().replace(/^\||\|$/g, "").split("|").map((v) => `<${c}>${inline(v.trim())}</${c}>`).join("")}</tr>`;
      let rows = row(t, "th"); i++;
      while ((lines[i + 1] || "").includes("|")) rows += row(lines[++i], "td");
      out.push(`<table>${rows}</table>`); continue;
    }
    if (lists.length && /^\s/.test(l)) { out.push(" " + inline(t)); continue; }
    close(); para.push(l.trimStart());
  }
  flush(); close();
  return out.join("\n").replace(/\u0001(\d+)\u0002/g, (_, n) => code[n]);
}
const web = (u) => { try { const x = new URL(u); return x.protocol === "https:" && !x.username ? x.href : null; } catch { return null; } };
export const goTo = (u) => call("open_web", { url: u }).catch(oops);
function build(from, into, deep) {
  for (const n of from.childNodes) {
    if (n.nodeType === 3) { into.append(n.data); continue; }
    if (n.nodeType !== 1 || DROP.has(n.tagName.toUpperCase()) || deep > 60) continue;
    if (n.tagName === "IMG") {
      const src = web(n.getAttribute("src"));
      if (src?.startsWith("https://cdn.modrinth.com/")) into.append(h("img", { src, alt: n.getAttribute("alt") || "", loading: "lazy", onerror: (e) => e.currentTarget.remove() }));
      continue;
    }
    if (n.tagName === "A") {
      const url = web(n.getAttribute("href")), a = h(url ? "a" : "span", url ? { role: "link", tabIndex: 0, title: url, onclick: () => goTo(url), onkeydown: (e) => { if (e.key === "Enter") goTo(url); } } : {});
      build(n, a, deep + 1); if (a.childNodes.length) into.append(a); continue;
    }
    const tag = KEEP[n.tagName];
    if (!tag) { build(n, into, deep + 1); if (n.tagName === "DIV" || n.tagName === "CENTER") into.append(h("br")); continue; }
    const el = h(tag, {});
    build(n, el, deep + 1);
    if (el.textContent.trim() || el.querySelector("img") || tag === "br" || tag === "hr") into.append(el);
  }
}
/** A description, ready to go on the page. */
export function mark(text) {
  const box = h("div", { className: "md" });
  try { build(new DOMParser().parseFromString(toHtml(text || ""), "text/html").body, box, 0); } catch { box.textContent = text; }
  return box;
}
