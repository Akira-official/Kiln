// Runs before anything is drawn, so the window never flashes the wrong theme. The rest is in look.js.
(() => {
  const root = document.documentElement, dark = matchMedia("(prefers-color-scheme: dark)"), still = matchMedia("(prefers-reduced-motion: reduce)");
  const look = { theme: "system", accent: "#e8783a", covers: true, size: 1, room: "roomy", motion: "full", glass: true };
  try { Object.assign(look, JSON.parse(localStorage.look || "{}")); } catch { /* start fresh */ }
  look.shown = () => (look.theme === "system" ? (dark.matches ? "dark" : "light") : look.theme);
  look.still = () => look.motion === "less" || still.matches;
  look.paint = () => {
    root.dataset.theme = look.shown(); root.dataset.room = look.room; root.dataset.motion = look.still() ? "less" : "full";
    root.style.setProperty("--accent", /^#[0-9a-f]{6}$/i.test(look.accent) ? look.accent : "#e8783a");
  };
  look.paint();
  window.look = look; look.dark = dark; look.stillness = still;
})();
