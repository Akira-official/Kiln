// A server's world: a map from above that becomes a 3D view when you come close.
import { S, isUp, now, ui } from "./app.js";
import { ago, busy, call, choose, copy, fill, h, icon, menu, oops, prompt, segment, toast, undone } from "./kit.js";
import { avatar } from "./player.js";
import { distanceFor, make3d } from "./map3d.js";

const CLOSE = 6, AWAY = 420, still = () => window.look.still(), clamp = (v, a, b) => Math.min(b, Math.max(a, v));
const kept = JSON.parse(localStorage.map || "{}"), opt = { reach: 7, shadows: true, names: true, hour: 10, ...kept }, save = () => (localStorage.map = JSON.stringify(opt));
const seats = new Map();   // where each map was left
const pinsOf = (id) => JSON.parse(localStorage["pins." + id] || "[]");
const clock = (v) => `${String(Math.floor(v)).padStart(2, "0")}:${String(Math.round((v % 1) * 60)).padStart(2, "0")}`;

export function tabMap() {
  const id = now().id, on = () => S.page === "server" && S.open === id && S.tab === "map" && root.isConnected;
  const flat = h("canvas", { className: "flat", tabIndex: 0, "aria-label": "World map. Drag to move, scroll to zoom, arrow keys to move." }), deep = h("canvas", { className: "deep", hidden: true, tabIndex: 0, "aria-label": "World in 3D. Drag to move, right-drag to turn, scroll to zoom." });
  const labels = h("div", { className: "labels" }), read = h("div", { className: "read", role: "status" }), top = h("div", { className: "mtop" }), list = h("aside", { className: "mlist" }), tools = h("div", { className: "mtools" }), sun = h("div", { className: "msun", hidden: true }), note = h("div", { className: "mnote", hidden: true }), hint = h("div", { className: "mhint", role: "status", hidden: true });
  const root = h("div", { className: "map" }, flat, deep, labels, top, list, tools, sun, read, hint, note);
  fill(ui.body, root); ui.body.className = "mapbody";
  const c = flat.getContext("2d", { alpha: false });
  let data = null, world = null, three = null, mode = "2d", swap = 0, W = 1, H = 1, D = 1, frame = 0, last = 0, busyTiles = 0, view = { x: 0, z: 0, s: 1 }, want = { ...view }, fling = null, marks = [], tint = {}, no3d = false, spotAt = 0;
  const tiles = new Map(), regions = new Set(), key = (step, x, z) => `${step}/${x},${z}`;
  const invoke = (n, a) => call(n, { id, ...a });

  // ---- the flat map ----
  const colours = () => { const s = getComputedStyle(root); tint = { bg: s.getPropertyValue("--well").trim(), line: s.getPropertyValue("--line").trim() }; };
  const wake = () => { if (!frame && mode === "2d") { last = 0; frame = requestAnimationFrame(tick); } };
  const stepFor = (s) => (s < .09 ? 16 : s < .35 ? 4 : 1);
  function tick(t) {
    frame = 0; if (!on() || mode !== "2d") return;
    const dt = last ? Math.min(.05, (t - last) / 1000) : .016; last = t; let moving = false;
    if (fling) { want.x += fling.x * dt; want.z += fling.z * dt; const k = Math.exp(-dt * 5); fling.x *= k; fling.z *= k; if (Math.hypot(fling.x, fling.z) * view.s < 8) fling = null; view.x = want.x; view.z = want.z; moving = true; }
    const k = still() ? 1 : 1 - Math.exp(-dt * 16), r = want.s / view.s;
    if (Math.abs(Math.log(r)) > .001) { view.s *= Math.pow(r, k); moving = true; } else view.s = want.s;
    // Zooming keeps the spot under the pointer where it is.
    if (hold) { view.x = want.x = hold.x - (hold.px - W / 2) / view.s; view.z = want.z = hold.z - (hold.py - H / 2) / view.s; if (view.s === want.s) hold = null; }
    else { for (const n of ["x", "z"]) { const d = want[n] - view[n]; if (Math.abs(d) * view.s > .3) { view[n] += d * k; moving = true; } else view[n] = want[n]; } }
    chase() && (moving = true); const fresh = paint(t); walk(dt) && (moving = true); place();
    if (moving || fresh) frame = requestAnimationFrame(tick);
  }
  let hold = null;
  function paint(t) {
    const s = view.s, step = stepFor(s), size = 512 * s, x0 = view.x - W / 2 / s, z0 = view.z - H / 2 / s, a = Math.floor(x0 / 512), b = Math.floor(z0 / 512), e = Math.floor((x0 + W / s) / 512), f = Math.floor((z0 + H / s) / 512); let fresh = false;
    c.setTransform(D, 0, 0, D, 0, 0); c.fillStyle = tint.bg; c.fillRect(0, 0, W, H);
    // A quiet grid, so empty space still feels like a place.
    const g = s < .02 ? 8192 : s < .09 ? 2048 : s < .5 ? 512 : 128; c.strokeStyle = tint.line; c.lineWidth = 1; c.beginPath();
    for (let x = Math.ceil(x0 / g) * g; x < x0 + W / s; x += g) { const p = Math.round((x - x0) * s) + .5; c.moveTo(p, 0); c.lineTo(p, H); } for (let z = Math.ceil(z0 / g) * g; z < z0 + H / s; z += g) { const p = Math.round((z - z0) * s) + .5; c.moveTo(0, p); c.lineTo(W, p); } c.stroke();
    c.imageSmoothingEnabled = s * D * step < 1; c.imageSmoothingQuality = "high"; const need = [];
    const one = (x, z) => {
      if (!regions.has(`${x},${z}`)) return;
      const k = key(step, x, z), l = Math.round((x * 512 - x0) * s * D) / D, u = Math.round((z * 512 - z0) * s * D) / D, r = Math.round(((x + 1) * 512 - x0) * s * D) / D, d = Math.round(((z + 1) * 512 - z0) * s * D) / D; let m = tiles.get(k);
      if (!m) tiles.set(k, (m = { step, x, z, bad: 0 }));
      m.used = t; if (!m.busy && (!m.pic || m.stale) && m.bad < 3) need.push([Math.hypot((x + .5) * 512 - view.x, (z + .5) * 512 - view.z) + (m.pic ? 1e6 : 0), m]);
      const show = (p, o) => { if (p?.pic) { c.globalAlpha = o; c.drawImage(p.pic, l, u, r - l, d - u); } }, age = m.pic ? Math.min(1, (t - m.born) / 220) : 0;
      if (age < 1) { fresh ||= !!m.pic; const other = [4, 16, 1].map((q) => q !== step && tiles.get(key(q, x, z))).find((q) => q?.pic); if (other) show(other, 1); }
      show(m, still() ? 1 : age); c.globalAlpha = 1;
    };
    if ((e - a) * (f - b) < regions.size * 2) for (let z = b; z <= f; z++) for (let x = a; x <= e; x++) one(x, z); else for (const r of regions) { const [x, z] = r.split(",").map(Number); if (x >= a && x <= e && z >= b && z <= f) one(x, z); }
    need.sort((p, q) => p[0] - q[0]); for (const [, m] of need.slice(0, 4 - busyTiles)) load(m);
    return fresh;
  }
  async function load(m) {
    m.busy = true; busyTiles++; const from = world;
    try { const n = 512 / m.step, b = await invoke("map_tile", { world: from.key, x: m.x, z: m.z, step: m.step }), pic = await createImageBitmap(new ImageData(new Uint8ClampedArray(b), n, n)); if (from !== world && from.key !== world?.key) return pic.close(); { let n = 0; const q = new Uint8Array(b); for (let i = 3; i < q.length; i += 4) if (q[i]) n++; m.land = n * m.step * m.step; } m.pic?.close(); if (!m.pic) m.born = performance.now(); m.pic = pic; m.stale = false; }
    catch { m.bad++; } finally {
      m.busy = false; busyTiles--;
      // Keep what is near; let go of the rest.
      const max = { 1: 36, 4: 260, 16: 2400 }[m.step], same = [...tiles].filter(([, q]) => q.step === m.step && q.pic); if (same.length > max) for (const [k, q] of same.sort((a, b) => a[1].used - b[1].used).slice(0, same.length - max)) { q.pic.close(); tiles.delete(k); }
      wake(); sparse();
    }
  }
  /** A new world is mostly unmade. Say so, or it looks broken. */
  function sparse() {
    const seen = new Map(); for (const m of tiles.values()) if (m.pic) seen.set(`${m.x},${m.z}`, m.land);
    let n = 0; for (const v of seen.values()) n += v;
    const g = data?.growing?.world === world?.key ? data?.growing : null, up = now()?.phase === "running";
    hint.hidden = !world || (!g && (mode === "3d" || seen.size < regions.size || n > 200 * 256)); if (hint.hidden) return;
    const can = up && world.key.includes(":") && !world.key.startsWith("folder:"), what = g ? "g" + g.done + g.stopping : String(can); if (hint.dataset.what === what) return; hint.dataset.what = what;
    if (g) return fill(hint, h("span", {}, g.stopping ? "Stopping…" : g.of ? `Making land: ${Math.round(g.done / g.of * 100)}%` : `Making land: ${g.done.toLocaleString()} chunks so far`), g.of > 0 && h("progress", { max: g.of, value: g.done, "aria-label": "Land made" }), !g.stopping && h("button", { className: "btn", onclick: (e) => busy(e.currentTarget, "Stopping…", async () => { await call("map_halt", { id }); await refresh(); }) }, "Stop"));
    return fill(hint, h("span", {}, can ? "Minecraft has only made a small part of this world so far." : "Minecraft has only made a small part of this world so far. Start the server to make more."), can && h("button", { className: "btn hot", onclick: (e) => busy(e.currentTarget, "Starting…", () => more(1)) }, "Fill in around the start"));
  }
  /** Has Minecraft make more land, around the start or a chosen place. No rings at all means: until told to stop. */
  async function more(rings, place = null) { await call("map_grow", { id, world: world.key, place, rings }); await refresh(); if (!place && mode === "2d" && rings !== 1) { const c = centre(); want = { x: c.x, z: c.z, s: Math.min(W, H) / (512 * (rings || 3)) * .9 }; wake(); } }
  const makes = () => world && world.key.includes(":") && !world.key.startsWith("folder:");
  const growMenu = (e) => now()?.phase !== "running" ? toast("Start the server first. Minecraft itself makes the land.") : data.growing ? toast("It is already making land. Stop that first.") : menu(e, ["Make more land around the start",
    ["500 blocks across, about 25 MB", "next", () => more(1)], ["1,000 blocks across, about 90 MB", "next", () => more(2)], ["2,000 blocks across, about 350 MB", "next", () => more(4)], ["4,000 blocks across, about 1.5 GB", "next", () => more(8)], null, ["Keep going while the map is open", "map", () => more(0)]]);

  // ---- people, the start point and pins ----
  function build() {
    if (!world) return;
    const was = new Map(marks.map((m) => [m.id, m])), out = [];
    const add = (m, pic, sub) => { const o = was.get(m.id); if (o) { was.delete(m.id); Object.assign(o, { tx: m.x, ty: m.y, tz: m.z, on: m.on, name: m.name }); if (Math.hypot(o.x - m.x, o.z - m.z) > 60) Object.assign(o, m); o.el.className = "mark " + m.kind + (m.on === false ? " off" : ""); out.push(o); return; }
      out.push({ ...m, tx: m.x, ty: m.y, tz: m.z, el: h("button", { className: "mark " + m.kind + (m.on === false ? " off" : ""), title: sub || m.name, onclick: () => fly(m.id), oncontextmenu: (e) => m.kind === "pin" ? pinMenu(e, m) : spotMenu(e, { x: Math.floor(m.x), y: Math.floor(m.y), z: Math.floor(m.z) }, m) }, pic, h("span", {}, m.name)) }); labels.append(out.at(-1).el); };
    if (data.spawn && world.key === data.worlds[0]?.key) add({ id: "spawn", kind: "spawn", name: "Spawn", x: data.spawn[0] + .5, y: data.spawn[1], z: data.spawn[2] + .5 }, icon("flag"), "Where new players start");
    for (const p of data.players) if (p.world === world.key) add({ id: "p:" + p.name, kind: "who", name: p.name, on: p.on, x: p.at[0], y: p.at[1], z: p.at[2] }, avatar(id, p.name, 26), p.on ? `${p.name} is here now` : `${p.name} left from here ${ago(p.seen)}`);
    pinsOf(id).forEach((p) => p.world === world.key && add({ id: "n:" + p.key, kind: "pin", name: p.name, x: p.x + .5, y: p.y, z: p.z + .5, key: p.key }, icon("pin")));
    for (const o of was.values()) o.el.remove();
    marks = out; folk(); drawList(); place();
  }
  let folkKey = "";
  function folk() { if (!three) return; const who = marks.filter((m) => m.kind === "who" && m.on !== false), k = world.key + who.map((m) => m.name).join("|"); if (k !== folkKey) { folkKey = k; three.folk(who); } else three.wake(); }
  function walk(dt) { let any = false; for (const m of marks) { const d = Math.hypot(m.tx - m.x, m.ty - m.y, m.tz - m.z); if (d < .02) continue; const k = still() ? 1 : 1 - Math.exp(-dt * 3); m.x += (m.tx - m.x) * k; m.y += (m.ty - m.y) * k; m.z += (m.tz - m.z) * k; any = true; } return any; }
  function place() {
    for (const m of marks) {
      let x, y, z = 1; if (mode === "2d") { x = (m.x - view.x) * view.s + W / 2; y = (m.z - view.z) * view.s + H / 2; } else { const p = three.project(m.x, m.y + (m.kind === "who" ? 2.3 : 1.5), m.z); if (p) { x = p[0] * W; y = p[1] * H; z = p[2]; } else x = -999; }
      const seen = x > -80 && y > -30 && x < W + 80 && y < H + 40 && (opt.names || m.kind === "who") && z < 900; if (m.seen !== seen) { m.seen = seen; m.el.hidden = !seen; }
      if (seen) { m.el.style.transform = `translate(${x.toFixed(1)}px, ${y.toFixed(1)}px)`; if (mode === "3d") m.el.style.zIndex = Math.max(1, 900 - z | 0); }
    }
  }
  function drawList() {
    const row = (m, sub) => h("button", { className: "mrow" + (m.on === false ? " off" : ""), "aria-current": String(after === m.id), title: m.kind === "who" && m.on !== false ? "Click to follow" : "Go there", onclick: () => (m.kind === "who" && m.on !== false ? follow(m.id) : fly(m.id)) }, m.kind === "who" ? avatar(id, m.name, 22) : icon(m.kind === "pin" ? "pin" : "flag"), h("span", { className: "grow cut" }, m.name), h("small", {}, sub));
    const at = (m) => `${Math.floor(m.tx)}, ${Math.floor(m.tz)}`, who = marks.filter((m) => m.kind === "who"), here = who.filter((m) => m.on !== false), gone = who.filter((m) => m.on === false), pins = marks.filter((m) => m.kind !== "who");
    const other = data.players.filter((p) => p.on && p.world !== world.key), k = JSON.stringify([marks.map((m) => [m.id, m.on, at(m)]), other, after]); if (list.dataset.k === k) return; list.dataset.k = k;
    fill(list, here.length > 0 && h("h3", {}, "Playing now"), here.map((m) => row(m, at(m))), other.map((p) => h("button", { className: "mrow", onclick: () => { pick(p.world, p.at); } }, avatar(id, p.name, 22), h("span", { className: "grow cut" }, p.name), h("small", {}, data.worlds.find((w) => w.key === p.world)?.name || ""))),
      pins.length > 0 && h("h3", {}, "Places"), pins.map((m) => row(m, at(m))), gone.length > 0 && h("h3", {}, "Last seen"), gone.slice(0, 12).map((m) => row(m, at(m)))); list.hidden = !list.children.length;
  }
  function fly(k) { const m = marks.find((m) => m.id === k); if (!m) return; fling = hold = null; if (mode === "3d") three.jump(m.tx, m.tz, { dist: Math.min(three.goal.dist, 90) }); else { want = { x: m.tx, z: m.tz, s: Math.max(want.s, 1.5) }; wake(); } }
  const keepPins = (p) => { localStorage["pins." + id] = JSON.stringify(p); build(); wake(); three?.wake(); };
  async function addPin(p) { const name = await prompt("Name this place", "Name", "", "Add"); if (name) keepPins([...pinsOf(id), { key: Date.now().toString(36), name: name.slice(0, 40), world: world.key, x: p.x, y: p.y ?? 64, z: p.z }]); }
  const pinMenu = (e, m) => menu(e, [m.name, ["Rename", "pen", async () => { const n = await prompt("Rename this place", "Name", m.name, "Save"); if (n) { m.el.remove(); marks = marks.filter((x) => x !== m); keepPins(pinsOf(id).map((p) => (p.key === m.key ? { ...p, name: n.slice(0, 40) } : p))); } }], ["Copy coordinates", "copy", () => copy(`${Math.floor(m.x)} ${m.y} ${Math.floor(m.z)}`, "Coordinates copied.")], null, ["Remove", "bin", () => { const was = pinsOf(id); keepPins(was.filter((p) => p.key !== m.key)); undone(`${m.name} removed.`, () => keepPins(was)); }, { bad: true }]]);
  function spotMenu(e, p, who) {
    const up = now()?.phase === "running", players = data.players.filter((x) => x.on);
    const bring = (n) => async () => { const y = p.y ?? (await invoke("map_spot", { world: world.key, x: p.x, z: p.z }))?.y; if (y == null) throw "Nobody has been there yet, so there may be no ground."; await call("send", { id, command: `execute in ${world.key} run tp ${n} ${p.x + .5} ${y + 1} ${p.z + .5}` }); toast(`Moving ${n} there.`); };
    menu(e, [who ? who.name : `${p.x}, ${p.y ?? "?"}, ${p.z}`, ["Copy coordinates", "copy", () => copy([p.x, p.y, p.z].filter((v) => v != null).join(" "), "Coordinates copied.")], ["Mark this place", "pin", () => addPin(p)], up && makes() && !data.growing && ["Make land around here", "map", () => more(1, [Math.floor(p.x), Math.floor(p.z)])], mode === "2d" && !no3d && ["See it in 3D", "box", () => dive(p.x, p.z)],
      up && !world.roof && world.key.includes(":") && players.length > 0 && null, ...(up && !world.roof && world.key.includes(":") ? players.filter((x) => x.name !== who?.name).slice(0, 8).map((x) => [`Bring ${x.name} here`, "next", bring(x.name)]) : [])].filter((x) => x !== false && x !== 0));
  }

  // ---- close up ----
  const land = () => ({ regions, patch: (x, z) => invoke("map_patch", { world: world.key, x, z }), far: (x, z) => invoke("map_far", { world: world.key, x, z }) });
  const mood = () => (world.key.includes("nether") ? 1 : world.key.includes("end") && !world.key.includes("overworld") ? 2 : 0);
  function dive(x = view.x, z = view.z) {
    if (mode === "3d" || no3d || !world) return;
    try { three ||= make3d(deep, land(), { still, moved: () => { needle.style.rotate = `${three.cam.yaw}rad`; }, drawn: () => { const t = performance.now(), dt = Math.min(.1, (t - was3) / 1000); was3 = t; if (walk(dt)) three.wake(); chase(); place(); }, loading: (v) => root.classList.toggle("busy", v), lost: () => { three = null; folkKey = ""; no3d = true; mode = "3d"; rising = false; surface(); toast("The 3D view stopped, because the graphics card was reset. The map still works.", true); } }); }
    catch (e) { no3d = true; tool(); return oops(e); }
    mode = "3d"; fling = hold = null; deep.hidden = false; three.set.mood = mood(); three.set.reach = opt.reach; three.set.shadows = opt.shadows; three.set.hour = opt.hour; three.set.grid = opt.grid || 0; three.set.skins = opt.skins !== false; if (three.dressed == null) { const t = three; t.dressed = false; invoke("map_paint").then((b) => { t.dressed = t.dress(b); }).catch(() => {}); } three.world(land(), three.for !== world.key); three.for = world.key; folkKey = "";
    Object.assign(three.goal, { x: view.x, z: view.z, yaw: 0, pitch: 1.5, dist: distanceFor(view.s, H) }); three.start(); three.snap(); folk(); tool();
    // Wait for the first blocks, then sink into the picture.
    const from = performance.now(), my = ++swap, go = () => {
      if (my !== swap || !on() || mode !== "3d") return;
      const ready = [...three.patches.values()].filter((p) => p.ready).length; if (ready < 9 && performance.now() - from < 1200) return setTimeout(go, 40);
      deep.classList.add("on"); three.snap(); three.jump(x, z, { pitch: .78, yaw: .6, dist: clamp(distanceFor(Math.max(view.s, CLOSE), H), 60, 150) });
    }; go();
  }
  let was3 = 0, after = "", rising = false;
  function follow(n) { after = after === n ? "" : n; if (after) { fly(n); toast(`Following ${after.slice(2)}. Drag the map to stop.`); } drawList(); }
  function chase() { const m = after && marks.find((m) => m.id === after && m.on !== false); if (!m || drag) return false; if (mode === "3d") { if (!three.set.fly && Math.hypot(three.goal.x - m.x, three.goal.z - m.z) > .05) three.jump(m.x, m.z); } else if (!hold && Math.hypot(want.x - m.x, want.z - m.z) > .05) { want.x = m.x; want.z = m.z; return true; } return false; }
  /** Fly through the world at eye level: the mouse looks around, the keys move. */
  function flight(on) {
    if (!three || three.set.fly === on) return; const g = three.goal;
    if (on) { after = ""; const y = (three.ground(Math.floor(g.x), Math.floor(g.z)) ?? g.y) + 9; three.set.fly = true; Object.assign(g, { y, pitch: .16 }); toast("Flying. Move with W A S D, look with the mouse, Space goes up, Shift goes down, Esc lands."); deep.focus({ preventScroll: true }); Promise.resolve(deep.requestPointerLock()).catch(() => {}); }
    else { keys.clear(); document.exitPointerLock?.(); const d = 70; g.x -= Math.sin(g.yaw) * d * .6; g.z -= Math.cos(g.yaw) * d * .6; three.cam.dist = d; three.set.fly = false; g.pitch = .78; g.dist = d; }
    three.wake(400); tool();
  }
  function surface(s) {
    if (mode !== "3d" || rising) return; rising = true; flight(false); const my = ++swap;
    if (three) { view = { x: three.goal.x, z: three.goal.z, s: s || clamp(H / (2 * Math.tan(.4) * three.goal.dist), .4, CLOSE * .7) }; three.jump(view.x, view.z, { pitch: 1.5, yaw: Math.round(three.goal.yaw / (2 * Math.PI)) * 2 * Math.PI, dist: distanceFor(view.s, H) }); }
    want = { ...view }; const end = () => { rising = false; if (my !== swap) return; mode = "2d"; deep.classList.remove("on"); for (const m of marks) m.el.style.zIndex = ""; tool(); wake(); setTimeout(() => { if (mode === "2d" && my === swap) { three?.stop(); deep.hidden = true; } }, 340); };
    three && !still() ? setTimeout(end, 320) : end();
  }

  // ---- hands ----
  const spot2 = (e) => { const r = root.getBoundingClientRect(); return [e.clientX - r.left, e.clientY - r.top]; };
  const under = (e, level) => { const [px, py] = spot2(e); if (mode === "2d") return { x: Math.floor(view.x + (px - W / 2) / view.s), z: Math.floor(view.z + (py - H / 2) / view.s) }; const p = three.hit(px / W * 2 - 1, 1 - py / H * 2, level); return p && { x: Math.floor(p[0]), z: Math.floor(p[2]) }; };
  /** What is under the pointer. In 3D the first look is rough, so it looks again at the height it found. */
  async function look(e) { let p = under(e); if (!p) return null; let s = await invoke("map_spot", { world: world.key, x: p.x, z: p.z }).catch(() => null); if (mode === "3d" && s?.y != null) { const q = under(e, s.y + 1); if (q && (q.x !== p.x || q.z !== p.z)) { const t = await invoke("map_spot", { world: world.key, x: q.x, z: q.z }).catch(() => null); if (t?.y != null && Math.abs(t.y - s.y) < 3) { p = q; s = t; } } } return { ...p, ...s }; }
  let hover = 0;
  function reading(e) {
    if (!world) return; const p = under(e); if (!p) { read.hidden = true; return; } read.hidden = false; const n = ++spotAt; fill(read, h("b", {}, `${p.x}, ${p.z}`));
    clearTimeout(hover); hover = setTimeout(async () => { const s = await look(e); if (n === spotAt && s?.block) fill(read, h("b", {}, `${s.x}, ${s.y}, ${s.z}`), h("span", {}, s.block), h("span", { className: "soft" }, s.biome)); }, 90);
  }
  const fingers = new Map(); let drag = null;
  for (const el of [flat, deep]) {
    el.addEventListener("pointerdown", (e) => { if (e.button > 2 || !world) return; el.focus({ preventScroll: true }); el.setPointerCapture(e.pointerId); fingers.set(e.pointerId, [e.clientX, e.clientY]); fling = hold = null; want.x = view.x; want.z = view.z; drag = { fly: mode === "3d" && three.set.fly, turn: mode === "3d" && (e.button > 0 || e.shiftKey || e.ctrlKey), x: e.clientX, y: e.clientY, far: 0, trail: [] }; root.classList.add("grab"); });
    el.addEventListener("pointermove", (e) => {
      if (document.pointerLockElement === deep) return turn(e.movementX, e.movementY);
      if (!drag || !fingers.has(e.pointerId)) return mode === "3d" && three.set.fly ? null : reading(e);
      if (fingers.size === 2) { const [a, b] = [...fingers.values()], was = Math.hypot(a[0] - b[0], a[1] - b[1]); fingers.set(e.pointerId, [e.clientX, e.clientY]); const [p, q] = [...fingers.values()]; zoom(Math.hypot(p[0] - q[0], p[1] - q[1]) / (was || 1), { clientX: (p[0] + q[0]) / 2, clientY: (p[1] + q[1]) / 2 }); return; }
      fingers.set(e.pointerId, [e.clientX, e.clientY]); const dx = e.clientX - drag.x, dy = e.clientY - drag.y; drag.x = e.clientX; drag.y = e.clientY; drag.far += Math.abs(dx) + Math.abs(dy); if (after && drag.far > 6 && !drag.turn) { after = ""; list.dataset.k = ""; drawList(); }
      if (mode === "2d") { view.x = want.x -= dx / view.s; view.z = want.z -= dy / view.s; drag.trail.push([e.timeStamp, dx, dy]); wake(); }
      else if (drag.fly) turn(dx, dy); else if (drag.turn) { three.jump(three.goal.x, three.goal.z, { yaw: three.goal.yaw - dx * .0055, pitch: clamp(three.goal.pitch + dy * .0045, .1, 1.54) }); }
      else push(-dx, -dy);
    });
    const up = (e) => { fingers.delete(e.pointerId); if (!drag || fingers.size) return; root.classList.remove("grab"); const now = e.timeStamp, t = drag.trail.filter((q) => now - q[0] < 90); if (mode === "2d" && t.length > 1 && !still()) { const span = Math.max(16, now - t[0][0]) / 1000; fling = { x: -t.reduce((a, q) => a + q[1], 0) / span / view.s, z: -t.reduce((a, q) => a + q[2], 0) / span / view.s }; wake(); } moved = drag.far; drag = null; };
    el.addEventListener("pointerup", up); el.addEventListener("pointercancel", up); el.addEventListener("pointerleave", () => { spotAt++; clearTimeout(hover); read.hidden = true; });
    el.addEventListener("wheel", (e) => { e.preventDefault(); if (world) zoom(Math.exp(-clamp(e.deltaY * (e.deltaMode ? 30 : 1), -240, 240) * (e.ctrlKey ? .009 : .0022)), e); }, { passive: false });
    el.addEventListener("dblclick", (e) => world && zoom(2, e));
    el.addEventListener("contextmenu", async (e) => { e.preventDefault(); e.stopPropagation(); if (!world || (mode === "3d" && moved > 5)) return; const at = { clientX: e.clientX, clientY: e.clientY, target: el, preventDefault() {}, stopPropagation() {} }, p = await look(e); if (p) spotMenu(at, p); });
    el.addEventListener("keydown", (e) => { const k = e.code; if (e.ctrlKey || e.altKey || e.metaKey) return; if (k === "Escape" && mode === "3d" && three.set.fly) return flight(false); if (k === "KeyF" && mode === "3d") return flight(!three.set.fly); if (k === "Escape" && ui.body.parentElement.classList.contains("mapwide")) return wide(); if (k === "Equal" || k === "NumpadAdd") return zoom(1.6); if (k === "Minus" || k === "NumpadSubtract") return zoom(1 / 1.6); if (!KEYS[k]) return; e.preventDefault(); e.stopPropagation(); if (!keys.size) { keyAt = performance.now(); requestAnimationFrame(steer); } keys.add(k); });
    el.addEventListener("keyup", (e) => keys.delete(e.code)); el.addEventListener("blur", () => keys.clear());
  }
  const turn = (dx, dy) => three.jump(three.goal.x, three.goal.z, { yaw: three.goal.yaw - dx * .0028, pitch: clamp(three.goal.pitch + dy * .0028, -1.5, 1.54) });
  const landed = () => { if (document.pointerLockElement !== deep && mode === "3d" && three?.set.fly && on()) flight(false); }; document.addEventListener("pointerlockchange", landed);
  let moved = 0, keyAt = 0; const keys = new Set(), KEYS = { KeyW: [0, -1], ArrowUp: [0, -1], KeyS: [0, 1], ArrowDown: [0, 1], KeyA: [-1, 0], ArrowLeft: [-1, 0], KeyD: [1, 0], ArrowRight: [1, 0], KeyQ: [0, 0, 1], KeyE: [0, 0, -1], Space: [0, 0, 0, 1], ShiftLeft: [0, 0, 0, -1], ShiftRight: [0, 0, 0, -1] };
  function steer(t) { if (!keys.size || !on()) return; const dt = Math.min(.05, Math.max(.001, (t - keyAt) / 1000)); keyAt = t; let x = 0, y = 0, r = 0, u = 0; for (const k of keys) { const v = KEYS[k]; x += v[0]; y += v[1]; r += v[2] || 0; u += v[3] || 0; } if (after && (x || y)) after = "";
    if (mode === "3d" && three.set.fly) { const g = three.goal, s = 26 * dt, c = Math.cos(g.pitch), a = Math.sin(g.yaw), b = Math.cos(g.yaw); three.jump(g.x + (b * x + a * c * y) * s, g.z + (-a * x + b * c * y) * s, { y: clamp(g.y + (u + Math.sin(g.pitch) * y) * s, -100, 500), yaw: g.yaw + r * 1.7 * dt }); return void requestAnimationFrame(steer); } if (mode === "2d") { want.x += x * 700 * dt / view.s; want.z += y * 700 * dt / view.s; hold = null; wake(); } else { push(x * 620 * dt, y * 620 * dt); if (r) three.jump(three.goal.x, three.goal.z, { yaw: three.goal.yaw + r * 1.7 * dt }); } requestAnimationFrame(steer); }
  /** Slide the 3D view by so many screen points, along the ground. */
  function push(dx, dy) { const u = 2 * Math.tan(.4) * three.goal.dist / H, y = three.goal.yaw, fwd = -dy * u / Math.max(.4, Math.sin(three.goal.pitch)), sx = dx * u; three.jump(three.goal.x + Math.cos(y) * sx - Math.sin(y) * fwd, three.goal.z - Math.sin(y) * sx - Math.cos(y) * fwd); }
  function zoom(k, e) {
    const [px, py] = e ? spot2(e) : [W / 2, H / 2];
    if (mode === "2d") {
      if (k > 1 && !no3d && want.s * k > CLOSE) { const p = { x: view.x + (px - W / 2) / view.s, z: view.z + (py - H / 2) / view.s }; view = { x: want.x, z: want.z, s: view.s }; return dive(p.x, p.z); }
      fling = null; hold = { px, py, x: view.x + (px - W / 2) / view.s, z: view.z + (py - H / 2) / view.s }; want.s = clamp(want.s * k, .008, no3d ? 24 : CLOSE); return wake();
    }
    if (!deep.classList.contains("on") || three.set.fly || rising) return;
    const g = three.goal, d = g.dist / k; if (d > AWAY && k < 1) return surface(); const p = k > 1 && three.hit(px / W * 2 - 1, 1 - py / H * 2), n = clamp(d, 9, AWAY + 60), f = 1 - n / g.dist;
    three.jump(p ? g.x + (p[0] - g.x) * f : g.x, p ? g.z + (p[2] - g.z) * f : g.z, { dist: n });
  }

  // ---- buttons ----
  const needle = h("i", { className: "needle" }), btn = (i, t, job, on) => h("button", { className: "btn sq", title: t, "aria-label": t, ...(on == null ? {} : { "aria-pressed": String(on) }), onclick: job }, icon(i));
  function tool() { queueMicrotask(sparse);
    if (!world) return; const three2 = mode === "3d";
    const ways = data.worlds.map((w) => [w.key, w.name]);
    fill(top, ways.length > 1 && (ways.length < 5 ? segment(ways, world.key, (k) => pick(k), "World") : choose(ways, world.key, (k) => pick(k), { "aria-label": "World" })), !no3d && segment([["2d", "Map"], ["3d", "3D"]], mode, (m) => (m === "3d" ? dive() : surface(2)), "View"), h("i", { className: "spin" }));
    fill(tools, btn("grow", "Fill the window", () => wide()), three2 && btn("fly", "Fly through it (F)", () => flight(!three.set.fly), three.set.fly), makes() && btn("map", "Make more land", growMenu), btn("photo", "Save a picture", (e) => picture(e.currentTarget)), btn("gear", "Map options", options), h("span", { className: "gap" }), three2 && h("button", { className: "btn sq", title: "Face north", "aria-label": "Face north", onclick: () => three.jump(three.goal.x, three.goal.z, { yaw: Math.round(three.goal.yaw / (2 * Math.PI)) * 2 * Math.PI }) }, needle), btn("plus", "Zoom in", () => zoom(1.7)), btn("minus", "Zoom out", () => zoom(1 / 1.7)));
    sun.hidden = !three2 || mood() !== 0; const t = h("b", {}, clock(opt.hour)), r = h("input", { type: "range", min: 0, max: 24, step: .25, value: opt.hour, "aria-label": "Time of day", oninput: (e) => { opt.hour = +e.target.value % 24; e.target.style.setProperty("--v", e.target.value / 24 * 100 + "%"); t.textContent = clock(opt.hour); three?.change({ hour: opt.hour }); }, onchange: save }); r.style.setProperty("--v", opt.hour / 24 * 100 + "%"); fill(sun, icon("sun"), r, t);
  }
  const options = (e) => menu(e, ["How far 3D reaches", ...[[4, "Near, for slower PCs"], [7, "Normal"], [11, "Far, for fast PCs"]].map(([n, t]) => [t, opt.reach === n ? "tick" : "next", () => { opt.reach = n; save(); three?.change({ reach: n }); }]), null, [opt.shadows ? "Turn shadows off" : "Turn shadows on", "sun", () => { opt.shadows = !opt.shadows; save(); three?.change({ shadows: opt.shadows }); }], mode === "3d" && three.dressed && [opt.skins !== false ? "Use Kiln's plain look" : "Use Minecraft's textures", "photo", () => { opt.skins = opt.skins === false; save(); three.change({ skins: opt.skins }); }], mode === "3d" && [opt.grid ? "Hide chunk borders" : "Show chunk borders", "map", () => { opt.grid = opt.grid ? 0 : 1; save(); three.change({ grid: opt.grid }); }], [opt.names ? "Hide places" : "Show places", "pin", () => { opt.names = !opt.names; save(); wake(); three?.wake(); }]]);
  function wide() { ui.body.parentElement.classList.toggle("mapwide"); measure(); (mode === "2d" ? flat : deep).focus({ preventScroll: true }); }
  const picture = (b) => busy(b, null, async () => {
    if (mode === "2d") paint(performance.now()); const blob = mode === "3d" ? await three.picture() : await new Promise((r) => flat.toBlob(r, "image/png"));
    const f = await window.__TAURI__.core.invoke("map_keep", new Uint8Array(await blob.arrayBuffer()), { headers: { server: id } }); toast(`Saved in your Pictures folder: ${String(f).split("\\").pop()}`);
  });

  // ---- keeping up ----
  function setWorld(k) {
    const w = data.worlds.find((x) => x.key === k) || data.worlds[0], same = world?.key === w?.key, old = same ? new Map(world.regions.map((r) => [r[0] + "," + r[1], r[2]])) : null; world = w; if (!w) return;
    regions.clear(); const newer = new Set(); for (const [x, z, t] of w.regions) { const r = `${x},${z}`; regions.add(r); if (old && old.get(r) !== t) newer.add(r); }
    if (!same) { for (const m of tiles.values()) m.pic?.close(); tiles.clear(); } else if (newer.size) { for (const m of tiles.values()) if (newer.has(`${m.x},${m.z}`)) { m.stale = true; m.bad = 0; } three?.stale(newer); }
    if (newer.size || !same) wake();
  }
  function centre() {
    const on = data.players.find((p) => p.on && p.world === world.key), at = on?.at || (world.key === data.worlds[0].key && data.spawn);
    if (at && regions.has(`${at[0] >> 9},${at[2] >> 9}`)) return { x: at[0], z: at[2], s: 1.4 };
    const n = world.regions.length || 1; return { x: world.regions.reduce((a, r) => a + r[0], 0) / n * 512 + 256, z: world.regions.reduce((a, r) => a + r[1], 0) / n * 512 + 256, s: 1 };
  }
  function pick(k, at) {
    if (k === world?.key && !at) return; if (world) seats.set(id + world.key, { ...(mode === "3d" ? { x: three.goal.x, z: three.goal.z, s: 2 } : view) }); const deepNow = mode === "3d"; setWorld(k); opt["w" + id] = k; save(); view = seats.get(id + k) || centre(); if (at) view = { x: at[0], z: at[2], s: Math.max(1.5, view.s) }; want = { ...view }; hold = fling = null; build();
    if (deepNow) { three.for = k; three.change({ mood: mood() }); three.world(land(), true); Object.assign(three.goal, { x: view.x, z: view.z }); three.snap(); } tool(); wake();
  }
  async function refresh() {
    const v = await invoke("map_view"); if (!on()) return; const first = !world; data = v; queueMicrotask(sparse); data.worlds = v.worlds.filter((w) => w.regions.length || w === v.worlds[0]);
    const empty = !data.worlds.some((w) => w.regions.length); note.hidden = !empty; root.classList.toggle("none", empty);
    if (empty) { world = null; return fill(note, icon("map"), h("h2", {}, "No world here yet"), h("p", { className: "soft" }, isUp(now()) ? "The map fills in as the server saves the places people visit. That can take a few minutes." : "Start the server once. Its world appears here after the first save.")); }
    const names = data.worlds.map((w) => w.key).join(); setWorld(world?.key || opt["w" + id]);
    const to = S.spot?.id === id && S.spot; if (to) S.spot = null; if (first && to && data.worlds.some((w) => w.key === to.world)) setWorld(to.world);
    if (first) { view = seats.get(id + world.key) || centre(); if (to && world.key === to.world) view = { x: to.at[0], z: to.at[2], s: 3 }; want = { ...view }; tool(); wake(); } else if (names !== root.dataset.names) tool(); root.dataset.names = names; build(); wake();
  }
  function measure() { const r = root.getBoundingClientRect(); if (!r.width) return; W = r.width; H = r.height; D = Math.min(devicePixelRatio || 1, 2); flat.width = Math.round(W * D); flat.height = Math.round(H * D); if (mode === "2d") paint(performance.now()), place(); else three?.size(); three?.running && three.size(); }
  const eyes = new ResizeObserver(measure); eyes.observe(root); colours(); measure();
  const paintAgain = new MutationObserver(() => { colours(); wake(); }); paintAgain.observe(document.documentElement, { attributes: true, attributeFilter: ["data-theme"] });
  let beat = 0; const timer = setInterval(async () => {
    if (!on()) { clearInterval(timer); eyes.disconnect(); paintAgain.disconnect(); document.removeEventListener("pointerlockchange", landed); if (world) seats.set(id + world.key, mode === "3d" && three ? { x: three.goal.x, z: three.goal.z, s: 2 } : { ...view }); ui.body.parentElement?.classList.remove("mapwide"); three?.end(); for (const m of tiles.values()) m.pic?.close(); tiles.clear(); call("map_rest").catch(() => {}); return; }
    if (document.hidden && !data?.growing) return; beat++; const busyNow = now()?.phase === "running" && now().players.length;
    if (busyNow) invoke("map_ask").catch(() => {}); if (busyNow || data?.growing || beat % 5 === 0) refresh().catch(() => {});
  }, 2000);
  root.classList.add("busy"); if (now()?.phase === "running") invoke("map_ask").catch(() => {});
  refresh().catch(oops).finally(() => root.classList.remove("busy"));
}
