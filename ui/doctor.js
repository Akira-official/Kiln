// Why a server crashed, and the button that fixes it.
import { now, isUp } from "./app.js";
import { reportProblem } from "./report.js";
import { pickTab } from "./tabs.js";
import { ask, busy, call, copy, fill, h, icon, oops, sheet, toast, when } from "./kit.js";

const nth = (n) => (n > 1 ? `This happened ${n} times this week.` : "");

function proof(r) {
  const text = [r.title, r.why, ...r.changed, "", ...r.proof].join("\n");
  sheet("How Kiln knows", (end) => h("div", { className: "stack" },
    r.proof.length > 0 && h("div", {}, h("h3", {}, "What the server said"), h("pre", { className: "proof" }, r.proof.join("\n"))),
    r.changed.length > 0 && h("div", {}, h("h3", {}, "Changed since it last ran well"), h("ul", { className: "steps" }, r.changed.map((c) => h("li", {}, c)))),
    !r.proof.length && !r.changed.length && h("p", { className: "soft" }, "The server closed without leaving a message."),
    h("div", { className: "row end" }, h("button", { className: "btn", onclick: () => copy(text, "Copied. Check it for private details before you post it.") }, icon("copy"), "Copy"), h("button", { className: "btn hot", onclick: () => end() }, "Close"))), true);
}

/** Fills `el` with the newest crash, or with the fix that can still be taken back. */
export function drawDoctor(el) {
  const s = now(), d = s?.doctor || {}, r = d.report, up = isUp(s);
  const key = JSON.stringify([s?.id, up, d]);
  if (el.dataset.key === key) return;
  el.dataset.key = key;
  const undo = d.undo && h("button", { className: "btn bare slim", onclick: async (e) => {
    const b = e.currentTarget;
    if (up && !(await ask("Undo this?", `${s.name} is saved, stopped and started again.`, "Undo", "hot"))) return;
    busy(b, "Undoing…", async () => { await call("doctor_undo", { id: s.id }); toast("Undone."); });
  } }, "Undo");
  const close = h("button", { className: "btn bare slim", title: "Dismiss", "aria-label": "Dismiss", onclick: () => call("doctor_dismiss", { id: s.id }).catch(oops) }, icon("close"));
  el.hidden = !r && !undo;
  if (!r) return fill(el, undo && h("div", { className: "doc slim" }, h("p", { className: "grow" }, h("b", {}, "Fixed. "), `You chose: ${d.undo}.`), undo, close));
  if (up) return fill(el, h("div", { className: "doc slim" }, h("p", { className: "grow cut" }, h("b", {}, `Crashed ${when(r.time)}: `), r.title), h("button", { className: "btn bare slim", onclick: () => proof(r) }, "See why"), undo, close));
  const go = (f, n, hot) => h("button", { className: "btn" + (hot ? " hot" : ""), onclick: (e) => {
    if (f.go) return pickTab(f.go);
    busy(e.currentTarget, "Working on it…", () => call("doctor_fix", { id: s.id, time: r.time, n }));
  } }, f.label);
  const notAgreed = !s.agreed;
  fill(el, h("section", { className: "doc", "aria-label": "Crash doctor" }, h("div", { className: "row top" }, h("div", { className: "grow" }, h("h2", {}, r.title), h("p", { className: "soft" }, r.why, " ", nth(r.times)), r.tried && h("p", { className: "small", style: { color: "var(--warn)" } }, `You tried: ${r.tried}. It crashed again.`), !r.sure && h("p", { className: "small soft" }, "Kiln isn't certain about this one.")), close),
    h("div", { className: "row" }, notAgreed ? h("p", { className: "soft" }, "Press Start to agree to the Minecraft EULA first.") : r.fixes.slice(0, 3).map((f, n) => go(f, n, n === 0)), h("span", { className: "grow" }), undo, h("button", { className: "btn bare", onclick: () => reportProblem(s.id) }, "Report it"), h("button", { className: "btn bare", onclick: () => proof(r) }, "How Kiln knows"))));
}
