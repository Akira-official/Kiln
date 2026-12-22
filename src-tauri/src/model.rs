//! The exact shape and pictures of every block, worked out from the recipes in the copy of the game on this PC.
//! A recipe says which boxes a block is made of, which picture goes on which side, and how it is turned.
use crate::paint::{Paint, RANDOM, TINTED, TOPPED};
use serde_json::Value;

type V3 = [f32; 3];
/// One side as it is drawn: a corner, its two edges, and where the picture lies on it. Sixteenths of a block.
#[derive(Clone, Debug, PartialEq)]
pub struct Quad {
    pub p: V3, pub u: V3, pub v: V3,
    /// Which way it looks: east, west, up, down, south, north, or 6 when it is slanted.
    pub dir: u8,
    /// It lies on the outside of the block's space, and fills it.
    pub edge: bool, pub full: bool,
    pub skin: u32, pub clear: bool,
    /// How much of the picture it shows, in halves.
    pub shown: [u8; 2],
    /// It fits the small form: whole sixteenths, straight, and the picture at its own size.
    pub small: bool,
}

const NAMES: [&str; 6] = ["east", "west", "up", "down", "south", "north"];
pub const OUT: [V3; 6] = [[1., 0., 0.], [-1., 0., 0.], [0., 1., 0.], [0., -1., 0.], [0., 0., 1.], [0., 0., -1.]];
fn dot(a: V3, b: V3) -> f32 { a[0] * b[0] + a[1] * b[1] + a[2] * b[2] }
fn cross(a: V3, b: V3) -> V3 { [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]] }
fn sub(a: V3, b: V3) -> V3 { std::array::from_fn(|i| a[i] - b[i]) }
fn turn(p: V3, axis: usize, deg: f32, o: V3) -> V3 {
    let (s, c) = match deg.rem_euclid(360.) as i32 { 0 if deg % 90. == 0. => (0., 1.), 90 if deg % 90. == 0. => (1., 0.), 180 if deg % 90. == 0. => (0., -1.), 270 if deg % 90. == 0. => (-1., 0.), _ => deg.to_radians().sin_cos() };
    let q = sub(p, o); let (a, b) = ((axis + 1) % 3, (axis + 2) % 3);
    let mut r = q; r[a] = q[a] * c - q[b] * s; r[b] = q[a] * s + q[b] * c;
    std::array::from_fn(|i| r[i] + o[i])
}
/// Where a spot on a side sits on the picture when nothing else is said.
fn lay(d: usize, p: V3) -> [f32; 2] { match d { 0 => [16. - p[2], 16. - p[1]], 1 => [p[2], 16. - p[1]], 2 => [p[0], p[2]], 3 => [p[0], 16. - p[2]], 4 => [p[0], 16. - p[1]], _ => [16. - p[0], 16. - p[1]] } }
fn unlay(d: usize, t: [f32; 2]) -> V3 { let [u, v] = t; match d { 0 => [16., 16. - v, 16. - u], 1 => [0., 16. - v, u], 2 => [u, 16., v], 3 => [u, 0., 16. - v], 4 => [u, 16. - v, 16.], _ => [16. - u, 16. - v, 0.] } }
/// The corners of one side of a box, as its picture sees them: top left, bottom left, bottom right, top right.
fn corners(d: usize, a: V3, b: V3) -> [V3; 4] {
    let [x0, y0, z0] = a; let [x1, y1, z1] = b;
    match d { 0 => [[x1, y1, z1], [x1, y0, z1], [x1, y0, z0], [x1, y1, z0]], 1 => [[x0, y1, z0], [x0, y0, z0], [x0, y0, z1], [x0, y1, z1]], 2 => [[x0, y1, z0], [x0, y1, z1], [x1, y1, z1], [x1, y1, z0]], 3 => [[x0, y0, z1], [x0, y0, z0], [x1, y0, z0], [x1, y0, z1]], 4 => [[x0, y1, z1], [x0, y0, z1], [x1, y0, z1], [x1, y1, z1]], _ => [[x1, y1, z0], [x1, y0, z0], [x0, y0, z0], [x0, y1, z0]] }
}
fn facing(n: V3) -> u8 { let l = dot(n, n).sqrt().max(1e-6); (0..6).find(|k| dot(OUT[*k], n) / l > 0.9999).map_or(6, |k| k as u8) }
/// The way the 3D view walks over a side: along, then up. Its core and its shader agree on these.
const ALONG: [(V3, V3); 6] = [([0., 0., -1.], [0., 1., 0.]), ([0., 0., 1.], [0., 1., 0.]), ([1., 0., 0.], [0., 0., -1.]), ([1., 0., 0.], [0., 0., 1.]), ([1., 0., 0.], [0., 1., 0.]), ([-1., 0., 0.], [0., 1., 0.])];

/// Four corners and their places on the picture, made into a side that is drawn. `out` is the way it should look.
fn side(c: [V3; 4], t: [[f32; 2]; 4], out: V3, layer: u32, tint: bool, clear: bool) -> Option<Quad> {
    if layer == 0 { return None }
    let dir = facing(out);
    // Start at the corner that lies lowest along both of the view's own directions.
    let (au, av) = if dir < 6 { ALONG[dir as usize] } else { (sub(c[2], c[1]), sub(c[0], c[1])) };
    let s = if dir < 6 { (0..4).min_by(|a, b| (dot(c[*a], au) + dot(c[*a], av)).total_cmp(&(dot(c[*b], au) + dot(c[*b], av))))? } else { 1 };
    let (mut i, mut j) = ((s + 1) % 4, (s + 3) % 4);
    if dot(cross(sub(c[i], c[s]), sub(c[j], c[s])), out) < 0. { (i, j) = (j, i) }
    let (p, u, v) = (c[s], sub(c[i], c[s]), sub(c[j], c[s]));
    let (lu, lv) = (dot(u, u).sqrt(), dot(v, v).sqrt());
    if lu < 0.01 || lv < 0.01 { return None }
    let (tu, tv) = ([t[i][0] - t[s][0], t[i][1] - t[s][1]], [t[j][0] - t[s][0], t[j][1] - t[s][1]]);
    let swap = tu[1].abs() > tu[0].abs() || tv[0].abs() > tv[1].abs();
    let (du, dv) = if swap { (tu[1], tv[0]) } else { (tu[0], tv[1]) };
    let near = |a: f32, b: f32| (a - b).abs() < 0.02;
    let whole = |x: f32| near(x, x.round());
    let at = |x: f32| x.round().clamp(0., 16.) as u32;
    let skin = layer | if tint { TINTED } else { 0 } | (swap as u32) << 15 | ((du < 0.) as u32) << 16 | ((dv < 0.) as u32) << 17 | at(t[s][0]) << 18 | at(t[s][1]) << 23;
    let small = dir < 6 && p.iter().chain(&u).chain(&v).all(|x| whole(*x)) && near(du.abs(), lu) && near(dv.abs(), lv) && (0..3).all(|k| { let q = [p[k], p[k] + u[k] + v[k]]; q.iter().all(|x| (-0.02..16.02).contains(x)) }) && t.iter().flatten().all(|x| whole(*x));
    let edge = dir < 6 && { let (k, hi) = (dir as usize / 2, dir.is_multiple_of(2)); let k = [0, 1, 2][k]; near(p[k], if hi { 16. } else { 0. }) };
    Some(Quad { p, u, v, dir, edge, full: edge && near(lu, 16.) && near(lv, 16.), skin, clear, shown: [(du.abs() * 2.).round().min(63.) as u8, (dv.abs() * 2.).round().min(63.) as u8], small })
}

fn num(v: Option<&Value>) -> f32 { v.and_then(Value::as_f64).unwrap_or(0.) as f32 }
fn three(v: Option<&Value>, other: V3) -> V3 { match v.and_then(Value::as_array) { Some(a) if a.len() == 3 => std::array::from_fn(|i| num(a.get(i)).clamp(-48., 64.)), _ => other } }
pub fn plain(n: &str) -> &str { n.strip_prefix("minecraft:").unwrap_or(n) }

/// Add one recipe's sides, turned the way the block stands.
fn add(g: &Paint, m: &Value, rolls: bool, o: &mut Vec<Quad>) {
    let mut name = m["model"].as_str().map(|n| plain(n).to_string());
    let (rx, ry, rz) = (num(m.get("x")), num(m.get("y")), num(m.get("z")));
    let lock = m["uvlock"].as_bool() == Some(true) && (rx, ry, rz) != (0., 0., 0.);
    let (mut pics, mut parts) = (vec![], None);
    for _ in 0..12 {
        let Some(v) = name.take().and_then(|n| g.recipe("models", &n)) else { break };
        if let Some(t) = v["textures"].as_object() { for (k, t) in t { if let Some(t) = t.as_str().or(t["sprite"].as_str()) { if !pics.iter().any(|(q, _): &(String, String)| q == k) { pics.push((k.clone(), t.to_string())) } } } }
        if parts.is_none() { parts = v["elements"].as_array().cloned() }
        name = v["parent"].as_str().map(|n| plain(n).to_string());
    }
    let pic = |r: &str| { let mut r = r.to_string(); for _ in 0..10 { let Some(k) = r.strip_prefix('#') else { return Some(r) }; r = pics.iter().find(|p| p.0 == k)?.1.clone() } None };
    let stand = |p: V3| { let c = [8.; 3]; turn(turn(turn(p, 2, -rz, c), 0, -rx, c), 1, -ry, c) };
    let way = |d: V3| sub(stand(d), stand([0.; 3]));
    for e in parts.iter().flatten().take(64) {
        let (a, b) = (three(e.get("from"), [0.; 3]), three(e.get("to"), [16.; 3]));
        let r = &e["rotation"];
        let lean = |p: V3| {
            if !r.is_object() { return p }
            let c = three(r.get("origin"), [8.; 3]);
            let Some(axis) = r["axis"].as_str().and_then(|a| "xyz".find(a)) else { return turn(turn(turn(p, 0, num(r.get("x")), c), 1, num(r.get("y")), c), 2, num(r.get("z")), c) };
            let deg = num(r.get("angle")); let mut p = p;
            if r["rescale"].as_bool() == Some(true) { let k = 1. / deg.to_radians().cos().abs().max(0.3); for i in (0..3).filter(|i| *i != axis) { p[i] = (p[i] - c[i]) * k + c[i] } }
            turn(p, axis, deg, c)
        };
        for (d, n) in NAMES.iter().enumerate() {
            let f = &e["faces"][n]; if !f.is_object() { continue }
            let Some(l) = f["texture"].as_str().and_then(&pic).map(|t| g.layer(plain(&t))) else { continue };
            let c = corners(d, a, b);
            let q: [f32; 4] = match f["uv"].as_array() { Some(u) if u.len() == 4 => std::array::from_fn(|i| num(u.get(i))), _ => { let (s, t) = (lay(d, c[0]), lay(d, c[2])); [s[0], s[1], t[0], t[1]] } };
            let by = (num(f.get("rotation")) / 90.) as usize;
            let mut t: [[f32; 2]; 4] = std::array::from_fn(|i| match (i + by) % 4 { 0 => [q[0], q[1]], 1 => [q[0], q[3]], 2 => [q[2], q[3]], _ => [q[2], q[1]] });
            let out = way(sub(lean(OUT[d]), lean([0.; 3])));
            if lock { let to = facing(way(OUT[d])); if to < 6 { t = t.map(|t| lay(to as usize, stand(unlay(d, t)))) } }
            let Some(mut s) = side(c.map(|p| stand(lean(p))), t, out, l, num(f.get("tintindex").or(Some(&Value::from(-1)))) >= 0., g.clear(l)) else { continue };
            if rolls && s.full && (s.dir == 2 || s.dir == 3) { s.skin |= RANDOM }
            // Two pictures in the same place, like the green edge on a grass block, become one side.
            if let Some(w) = o.iter_mut().find(|w| w.p == s.p && w.u == s.u && w.v == s.v) {
                if s.skin & 0xfff == (w.skin & 0xfff) + 1 && s.skin >> 15 == w.skin >> 15 { w.skin |= TOPPED; continue }
                for k in 0..3 { s.p[k] += OUT[(s.dir as usize).min(5)][k] * 0.04 } s.small = false;
            }
            o.push(s);
        }
    }
}

/// Worlds of older versions leave things out: this is what they meant.
fn usual(k: &str, v: &str) -> bool { matches!(v, "false" | "none" | "0" | "north" | "bottom" | "lower" | "y" | "straight" | "floor" | "single" | "left" | "north_south" | "compare" | "save" | "foot") || (k == "layers" || k == "eggs" || k == "candles" || k == "pickles" || k == "flower_amount" || k == "segment_amount") && v == "1" }
type State<'a> = &'a [(&'a str, &'a str)];
fn fits(s: State, k: &str, want: &Value) -> bool {
    let w = match want { Value::String(s) => s.clone(), v => v.to_string() };
    let (no, w) = match w.strip_prefix('!') { Some(r) => (true, r), None => (false, w.as_str()) };
    w.split('|').any(|w| match s.iter().find(|p| p.0 == k) { Some(p) => p.1 == w, None => usual(k, w) }) != no
}
fn when(s: State, w: &Value) -> bool {
    match w.as_object() { None => true, Some(o) => o.iter().all(|(k, v)| match (k.as_str(), v.as_array()) { ("OR", Some(l)) => l.iter().any(|w| when(s, w)), ("AND", Some(l)) => l.iter().all(|w| when(s, w)), _ => fits(s, k, v) }) }
}
fn renamed(n: &str) -> &str { match n { "grass" => "short_grass", "grass_path" => "dirt_path", "sign" => "oak_sign", "wall_sign" => "oak_wall_sign", "chain" => "iron_chain", _ => n } }

/// Every side of one state of one block. Nothing when the game is not here, or does not know the block.
pub fn quads(g: &Paint, name: &str, s: State) -> Vec<Quad> {
    let mut o = vec![];
    let Some(v) = g.recipe("blockstates", renamed(name)).or_else(|| g.recipe("blockstates", name)) else { return o };
    let mut one = |a: &Value| match a.as_array() {
        // The game picks one of these at random for every spot. The view turns the picture itself where all four ways are allowed.
        Some(l) => { let rolls = l.len() > 3 && [90., 180., 270.].iter().all(|y| l.iter().any(|m| num(m.get("y")) == *y && m["model"] == l[0]["model"])); if let Some(m) = l.first() { add(g, m, rolls, &mut o) } }
        None => add(g, a, false, &mut o),
    };
    if let Some(l) = v["variants"].as_object() {
        let best = l.iter().filter_map(|(k, a)| { let mut n = 0; for q in k.split(',').filter(|q| !q.is_empty()) { let (k, v) = q.split_once('=')?; match s.iter().find(|p| p.0 == k) { Some(p) if p.1 == v => n += 100, Some(_) => return None, None => n += usual(k, v) as i32 } } Some((n, a)) }).max_by_key(|b| b.0);
        if let Some((_, a)) = best { one(a) }
    }
    for p in v["multipart"].as_array().into_iter().flatten() { if when(s, &p["when"]) { one(&p["apply"]) } }
    crafted(g, renamed(name), s, &mut o);
    o
}
/// The same picture on every side of a plain box, for lava.
pub fn block(layer: u32, high: u8) -> Vec<Quad> {
    let b = [16., high as f32, 16.];
    (0..6).filter_map(|d| { let c = corners(d, [0.; 3], b); side(c, c.map(|p| lay(d, p)), OUT[d], layer, false, false) }).collect()
}
/// A plant drawn as a plain cross. The view has a smaller form for those, as there are so many.
pub fn is_cross(q: &[Quad]) -> Option<u32> {
    (q.len() == 4 && q.iter().all(|q| q.dir == 6 && q.p[1].abs() < 0.1 && q.u[1].abs() < 0.01 && (q.v[1] - 16.).abs() < 0.1 && q.v[0].abs() < 0.01 && q.shown == [32, 32]) && q.iter().all(|w| w.skin & 0x1fff == q[0].skin & 0x1fff)).then(|| q[0].skin & 0x1fff | crate::paint::UPRIGHT)
}

// ---- blocks the game builds in its own code: chests, beds, heads, signs and banners ----

/// A picture sheet, and how large it is meant to be.
struct Sheet<'a> { g: &'a Paint, name: String, tone: bool }
impl Sheet<'_> {
    /// A box whose six sides lie unfolded on the sheet, starting at `at`. `put` moves its corners to where they belong.
    fn cube(&self, o: &mut Vec<Quad>, at: [i32; 2], a: V3, size: V3, only: &[usize], put: &dyn Fn(V3) -> V3) {
        let [w, h, d] = size.map(|x| x as i32); let [u, v] = at;
        let [x0, y0, z0] = a; let [x1, y1, z1] = std::array::from_fn(|i| a[i] + size[i]);
        let c = [[x0, y0, z0], [x1, y0, z0], [x1, y1, z0], [x0, y1, z0], [x0, y0, z1], [x1, y0, z1], [x1, y1, z1], [x0, y1, z1]];
        for (d_, k, [u0, v0, w_, h_], over) in [(3, [5, 4, 0, 1], [u + d, v, w, d], false), (2, [2, 3, 7, 6], [u + d + w, v, w, d], true), (1, [0, 4, 7, 3], [u, v + d, d, h], false), (5, [1, 0, 3, 2], [u + d, v + d, w, h], false), (0, [5, 1, 2, 6], [u + d + w, v + d, d, h], false), (4, [4, 5, 6, 7], [u + d + w + d, v + d, w, h], false)] {
            if w_ < 1 || h_ < 1 || !(only.is_empty() || only.contains(&d_)) { continue }
            let l = self.g.piece(&self.name, [u0, v0, w_, h_]);
            let (r, b) = ((w_ as f32).min(16.), (h_ as f32).min(16.));
            let (top, low) = if over { (b, 0.) } else { (0., b) };
            let p = k.map(|i: usize| put(c[i]));
            if let Some(q) = side([p[1], p[2], p[3], p[0]], [[0., top], [0., low], [r, low], [r, top]], sub(put(OUT[d_]), put([0.; 3])), l, self.tone, false) { o.push(q) }
        }
    }
}
/// Every piece of a sheet the shapes below use, so it is cut out once, when the game's pictures are read.
pub fn pieces(g: &mut Paint) {
    let g2 = &*g;
    let mut o = vec![];
    for n in ["chest", "trapped_chest", "ender_chest", "copper_chest", "exposed_copper_chest", "weathered_copper_chest", "oxidized_copper_chest"] { for t in ["single", "left", "right"] { crafted(g2, n, &[("type", t)], &mut o) } }
    for c in DYES { for n in ["shulker_box", "banner", "wall_banner"] { crafted(g2, &format!("{c}_{n}"), &[], &mut o) } for p in ["head", "foot"] { crafted(g2, &format!("{c}_bed"), &[("part", p)], &mut o) } }
    for n in ["shulker_box", "skeleton_skull", "wither_skeleton_skull", "zombie_head", "creeper_head", "player_head", "piglin_head", "decorated_pot", "bell", "conduit"] { crafted(g2, n, &[], &mut o) }
    for w in WOODS { for n in ["sign", "wall_sign", "hanging_sign", "wall_hanging_sign"] { crafted(g2, &format!("{w}_{n}"), &[], &mut o) } }
    g.cut();
}
const DYES: [&str; 16] = ["white", "orange", "magenta", "light_blue", "yellow", "lime", "pink", "gray", "light_gray", "cyan", "purple", "blue", "brown", "green", "red", "black"];
const WOODS: [&str; 13] = ["oak", "spruce", "birch", "jungle", "acacia", "dark_oak", "mangrove", "cherry", "bamboo", "crimson", "warped", "pale_oak", "poplar"];

fn crafted(g: &Paint, n: &str, s: State, o: &mut Vec<Quad>) {
    let get = |k: &str| s.iter().find(|p| p.0 == k).map(|p| p.1);
    let first = |l: &[String]| l.iter().find(|n| g.has(n)).cloned();
    let sheet = |l: &[String]| first(l).map(|name| Sheet { g, name, tone: false });
    // Degrees from south, the way the game counts, going by way of west.
    let yaw = |d: &str| match get("facing").unwrap_or(d) { "west" => 90., "north" => 180., "east" => 270., _ => 0. };
    let spin = get("rotation").and_then(|r| r.parse::<f32>().ok()).unwrap_or(0.) * 22.5;
    let mid = [8.; 3];
    let had = !o.is_empty();
    let n = n.strip_prefix("waxed_").unwrap_or(n);
    if let Some(kind) = n.strip_suffix("chest") {
        if had { return }
        let kind = match kind.trim_end_matches('_') { "" => "normal".into(), "trapped" => "trapped".into(), "ender" => "ender".into(), "copper" => "copper".into(), k => format!("copper_{}", k.trim_end_matches("_copper")) };
        let half = get("type").filter(|t| *t != "single" && kind != "ender");
        let Some(t) = sheet(&[format!("entity/chest/{kind}{}", half.map(|h| format!("_{h}")).unwrap_or_default())]) else { return };
        let a = yaw("north"); let put = move |p: V3| turn(p, 1, -a, mid);
        let (x, w, lx, lw) = match half { Some("left") => (0., 15., 0., 1.), Some("right") => (1., 15., 15., 1.), _ => (1., 14., 7., 2.) };
        t.cube(o, [0, 19], [x, 0., 1.], [w, 10., 14.], &[0, 1, 3, 4, 5], &put);
        t.cube(o, [0, 0], [x, 9., 1.], [w, 5., 14.], &[], &|p| { let q = put(p); std::array::from_fn(|i| if i == 1 { q[i] } else { 8. + (q[i] - 8.) * 1.004 }) });
        t.cube(o, [0, 0], [lx, 7., 15.], [lw, 4., 1.], &[], &put);
    } else if n.ends_with("shulker_box") {
        if had { return }
        let c = n.strip_suffix("_shulker_box");
        let Some(t) = sheet(&[c.map_or("entity/shulker/shulker".into(), |c| format!("entity/shulker/shulker_{c}"))]) else { return };
        let f = get("facing").unwrap_or("up").to_string();
        let put = move |k: f32| { let f = f.clone(); move |p: V3| { let q = [8. + p[0] * k, 24. - p[1], 8. - p[2] * k]; match f.as_str() { "down" => turn(q, 0, 180., mid), "north" => turn(turn(q, 0, 90., mid), 1, 180., mid), "south" => turn(q, 0, 90., mid), "west" => turn(turn(q, 0, 90., mid), 1, -90., mid), "east" => turn(turn(q, 0, 90., mid), 1, 90., mid), _ => q } } };
        t.cube(o, [0, 28], [-8., 16., -8.], [16., 8., 16.], &[0, 1, 2, 4, 5], &put(0.985));
        t.cube(o, [0, 0], [-8., 8., -8.], [16., 12., 16.], &[], &put(1.));
    } else if let Some(c) = n.strip_suffix("_bed") {
        if had { return }
        let Some(t) = sheet(&[format!("entity/bed/{c}")]) else { return };
        let a = yaw("north") + 180.; let foot = get("part") != Some("head");
        let put = move |p: V3| turn([p[0], 9. - p[2], p[1]], 1, -a, mid);
        t.cube(o, [0, if foot { 22 } else { 0 }], [0.; 3], [16., 16., 6.], &[], &put);
        let y = if foot { 13. } else { 0. };
        for (i, x) in [0., 13.].into_iter().enumerate() { t.cube(o, [50, if foot { 0 } else { 6 } + i as i32 * 12], [x, y, 6.], [3., 3., 3.], &[], &put) }
    } else if let Some(w) = n.strip_suffix("_wall_hanging_sign").or(n.strip_suffix("_hanging_sign")) {
        if had { return }
        let Some(t) = sheet(&[format!("entity/signs/hanging/{w}")]) else { return };
        let wall = n.contains("_wall_"); let a = if wall { yaw("north") } else { spin };
        let put = move |p: V3| turn([8. + p[0], 10. - p[1], 8. - p[2]], 1, -a, mid);
        t.cube(o, [0, 12], [-7., 0., -1.], [14., 10., 2.], &[], &put);
        if wall { t.cube(o, [0, 0], [-8., -6., -2.], [16., 2., 4.], &[], &put) }
        for x in [-5., 5.] { for (u, lean) in [(0, -45.), (6, 45.)] { t.cube(o, [u, 6], [-1.5, -6., 0.], [3., 6., 0.], &[4, 5], &|p| { let q = turn(p, 1, lean, [0.; 3]); put([q[0] + x, q[1], q[2]]) }) } }
    } else if let Some(w) = n.strip_suffix("_wall_sign").or(n.strip_suffix("_sign")) {
        if had { return }
        let Some(t) = sheet(&[format!("entity/signs/{w}")]) else { return };
        let wall = n.ends_with("_wall_sign"); let a = if wall { yaw("north") } else { spin };
        let put = move |p: V3| { let k = 2. / 3.; let q = [8. + p[0] * k, 8. - p[1] * k, 8. - p[2] * k]; turn(if wall { [q[0], q[1] - 5., q[2] - 7.] } else { q }, 1, -a, mid) };
        t.cube(o, [0, 0], [-12., -14., -1.], [24., 12., 2.], &[], &put);
        if !wall { t.cube(o, [0, 14], [-1., -2., -1.], [2., 14., 2.], &[0, 1, 4, 5], &put) }
    } else if n.ends_with("_banner") {
        if had { return }
        let Some(mut t) = sheet(&["entity/banner/banner_base".into(), "entity/banner_base".into()]) else { return };
        let wall = n.ends_with("_wall_banner"); let a = if wall { yaw("north") } else { spin };
        let put = move |p: V3| { let k = 2. / 3.; let q = [8. + p[0] * k, 8. - p[1] * k, 8. - p[2] * k]; turn(if wall { [q[0], q[1] - 15.67, q[2] - 7.] } else { q }, 1, -a, mid) };
        t.cube(o, [0, 42], [-10., -32., -1.], [20., 2., 2.], &[], &put);
        if !wall { t.cube(o, [44, 0], [-1., -30., -1.], [2., 42., 2.], &[0, 1, 4, 5], &put) }
        t.tone = true; t.cube(o, [0, 0], [-10., -32., -2.], [20., 40., 1.], &[], &put);
    } else if n.ends_with("_skull") || n.ends_with("_head") && n != "piston_head" {
        if had { return }
        let wall = n.contains("_wall_"); let n = n.replace("_wall", "");
        let l: &[&str] = match n.as_str() { "skeleton_skull" => &["entity/skeleton/skeleton"], "wither_skeleton_skull" => &["entity/skeleton/wither_skeleton"], "zombie_head" => &["entity/zombie/zombie"], "creeper_head" => &["entity/creeper/creeper"], "player_head" => &["entity/player/wide/steve", "entity/steve"], "piglin_head" => &["entity/piglin/piglin"], _ => return };
        let Some(t) = sheet(&l.iter().map(|s| s.to_string()).collect::<Vec<_>>()) else { return };
        let a = if wall { yaw("north") } else { spin + 180. };
        // On the wall it hangs a little higher, against the block behind it.
        let put = move |p: V3| turn([8. + p[0], if wall { 4. } else { 0. } - p[1], 8. - p[2] - if wall { 4. } else { 0. }], 1, -a, mid);
        let w = if n == "piglin_head" { 10. } else { 8. };
        t.cube(o, [0, 0], [-w / 2., -8., -4.], [w, 8., 8.], &[], &put);
    } else if n == "decorated_pot" {
        if had { return }
        let (Some(b), Some(f)) = (sheet(&["entity/decorated_pot/decorated_pot_base".into()]), sheet(&["entity/decorated_pot/decorated_pot_side".into()])) else { return };
        let id = |p: V3| p;
        for d in [0, 1, 4, 5] { let c = corners(d, [1., 0., 1.], [15., 16., 15.]); o.extend(side(c, [[1., 0.], [1., 16.], [15., 16.], [15., 0.]], OUT[d], g.piece(&f.name, [0, 0, 16, 16]), false, false)) }
        for (d, y) in [(2, 16.), (3, 0.)] { let c = corners(d, [1., y, 1.], [15., y, 15.]); o.extend(side(c, [[0., 0.], [0., 14.], [14., 14.], [14., 0.]], OUT[d], g.piece(&b.name, [0, 13, 14, 14]), false, false)) }
        b.cube(o, [0, 5], [5., 16., 5.], [6., 1., 6.], &[0, 1, 4, 5], &id); b.cube(o, [0, 0], [4., 17., 4.], [8., 3., 8.], &[], &id);
    } else if n == "bell" {
        let Some(t) = sheet(&["entity/bell/bell_body".into()]) else { return };
        t.cube(o, [0, 0], [5., 6., 5.], [6., 7., 6.], &[], &|p| p); t.cube(o, [0, 13], [4., 4., 4.], [8., 2., 8.], &[], &|p| p);
    } else if n == "conduit" {
        if had { return }
        let Some(t) = sheet(&["entity/conduit/base".into()]) else { return };
        t.cube(o, [0, 0], [5., 5., 5.], [6., 6., 6.], &[], &|p| p);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::paint::Paint;
    const CUBE: &str = r##"{"elements":[{"from":[0,0,0],"to":[16,16,16],"faces":{"up":{"texture":"#end"},"down":{"texture":"#end"},"north":{"texture":"#side"},"south":{"texture":"#side"},"east":{"texture":"#side"},"west":{"texture":"#side"}}}]}"##;
    fn game() -> Paint {
        Paint::sample(&["block/bark", "block/rings", "block/front", "block/leaf"], &[
            ("models/block/pillar", CUBE), ("models/block/log", r##"{"parent":"minecraft:block/pillar","textures":{"side":"minecraft:block/bark","end":{"sprite":"block/rings"}}}"##),
            ("blockstates/log", r#"{"variants":{"axis=y":{"model":"block/log"},"axis=x":{"model":"block/log","x":90,"y":90},"axis=z":{"model":"block/log","x":90}}}"#),
            ("models/block/oven", r##"{"elements":[{"from":[0,0,0],"to":[16,8,16],"faces":{"north":{"texture":"block/front"},"up":{"texture":"block/rings","tintindex":0}}}]}"##),
            ("blockstates/oven", r#"{"variants":{"facing=north":{"model":"block/oven"},"facing=east":{"model":"block/oven","y":90},"facing=south":{"model":"block/oven","y":180},"facing=west":{"model":"block/oven","y":270}}}"#),
            ("models/block/post", r##"{"elements":[{"from":[7,0,0],"to":[9,16,8],"rotation":{"origin":[8,8,8],"axis":"y","angle":45},"faces":{"up":{"texture":"block/bark"}}}]}"##),
            ("blockstates/fence", r#"{"multipart":[{"when":{"north":"true"},"apply":{"model":"block/post"}},{"when":{"OR":[{"east":"low|tall"},{"up":"true"}]},"apply":{"model":"block/log"}}]}"#),
        ])
    }
    fn on(q: &[Quad], d: u8) -> &Quad { q.iter().find(|q| q.dir == d).unwrap() }
    #[test]
    fn recipes_are_followed() {
        let g = game(); let l = |n: &str| g.layer(n);
        let y = quads(&g, "log", &[("axis", "y")]);
        assert!(y.len() == 6 && y.iter().all(|q| q.small && q.full));
        assert_eq!((on(&y, 2).skin & 0xfff, on(&y, 4).skin & 0xfff), (l("block/rings"), l("block/bark")));
        assert_eq!(on(&y, 4).skin >> 15, crate::paint::UPRIGHT >> 15, "a picture stands upright unless told otherwise");
        let x = quads(&g, "log", &[("axis", "x")]);
        assert!(on(&x, 0).skin & 0xfff == l("block/rings") && on(&x, 2).skin & 0xfff == l("block/bark"));
        assert!(on(&x, 2).skin >> 15 & 1 == 1, "the bark runs along the log");
        // A block that faces a way has its front there, for all four ways.
        for (f, d) in [("north", 5), ("east", 0), ("south", 4), ("west", 1)] { let q = quads(&g, "oven", &[("facing", f)]); assert_eq!(q.iter().find(|q| q.skin & 0xfff == l("block/front")).unwrap().dir, d, "{f}"); let t = on(&q, 2); assert!(!t.edge && t.p[1] == 8. && t.skin & TINTED > 0) }
        // An older world that says nothing about it gets the usual one.
        assert_eq!(quads(&g, "oven", &[]).len(), 2);
        assert_eq!((quads(&g, "fence", &[("north", "true"), ("up", "false")]).len(), quads(&g, "fence", &[("east", "tall")]).len(), quads(&g, "fence", &[]).len()), (1, 6, 0));
        let s = &quads(&g, "fence", &[("north", "true")])[0]; assert!(!s.small && s.dir == 2);
        assert!(quads(&g, "unknown", &[]).is_empty());
    }
}
