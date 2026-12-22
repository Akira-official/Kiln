// "Report a problem": puts the details together, shows every word, and lets the owner decide where it goes.
import { S, now } from "./app.js";
import { busy, call, choose, copy, faults, h, icon, oops, sheet, toast } from "./kit.js";

export function reportProblem(id = S.page === "server" ? now()?.id : "") {
  let about = "";
  const what = h("textarea", { rows: 3, placeholder: "I pressed Start, and it stopped after a few seconds.", "aria-label": "What happened", autofocus: true });
  const text = h("textarea", { className: "details", rows: 11, spellcheck: false, "aria-label": "Details" });
  const load = (k) => call("report_make", { id: k || null, faults: faults.map((f) => f.slice(0, 400)) }).then((r) => { about = r.about; text.value = r.details; }, oops);
  const whole = () => `What happened: ${what.value.trim() || "(not said)"}\n\n${text.value}`;
  const post = (end) => async () => {
    const cut = await call("report_open", { what: what.value.trim(), about, details: text.value });
    if (cut) await navigator.clipboard.writeText(text.value).catch(() => {});
    toast(cut ? "Opened in your browser. The details were too long to fit, so they are copied: paste them into Details." : "Opened in your browser. Check it, then press Create there.");
    end();
  };
  load(id);
  return sheet("Report a problem", (end) => h("div", { className: "stack" },
    h("p", { className: "soft" }, "Kiln fills in the details for you and hides links, addresses, passwords, emails, chat and names. Nothing is sent until you post it yourself."),
    h("label", { className: "field" }, "What happened?", what),
    h("label", { className: "field" }, "Which server?", choose([["", "None, it's about Kiln itself"], ...S.servers.map((s) => [s.id, s.name])], id || "", load)),
    h("label", { className: "field" }, "Details", h("small", {}, "Read it through. You can change or delete anything."), text),
    h("div", { className: "row end" }, h("button", { className: "btn", onclick: () => copy(whole(), "Report copied.") }, icon("copy"), "Copy"),
      h("button", { className: "btn hot", onclick: (e) => {
        if (!what.value.trim()) { what.focus(); return toast("Say what happened first. One sentence is enough.", true); }
        busy(e.currentTarget, "Opening…", post(end));
      } }, "Open on GitHub"))), true);
}
