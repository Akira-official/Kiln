// The world in 3D, drawn straight on the graphics card. Every side of a block is 16 bytes from Kiln's core, or 32 when it is slanted;
// surfaces, light and shadows are worked out here.
const SHARED = `#version 300 es
precision highp float; precision highp int; precision highp sampler2DShadow;
uniform vec3 uSun, uSunCol, uAmb, uZenith, uHorizon, uGround; uniform float uNight; uniform int uMood;
vec3 lin(vec3 c) { return c * c * (c * .305 + .695) ; }
vec3 skyAt(vec3 d) {
  float h = d.y; vec3 c = mix(uHorizon, uZenith, pow(clamp(h, 0., 1.), .55));
  c = mix(c, uGround, smoothstep(0., -.55, h));
  float s = max(dot(d, uSun), 0.); return c + uSunCol * (pow(s, 6.) * .05 + pow(s, 48.) * .10) * step(uNight, .5);
}
vec3 show(vec3 c) { c *= .43; c = c * (2.51 * c + .03) / (c * (2.43 * c + .59) + .14); return pow(clamp(c, 0., 1.), vec3(1. / 2.2)); }`;
const SKY_V = `#version 300 es
out vec2 vP; void main() { vP = vec2(gl_VertexID == 1 ? 3. : -1., gl_VertexID == 2 ? 3. : -1.); gl_Position = vec4(vP, 1., 1.); }`;
const SKY_F = SHARED + `
in vec2 vP; out vec4 o; uniform vec3 uR, uU, uF; uniform vec2 uTan;
float hash(vec3 p) { p = fract(p * .3183099 + .1); p *= 17.; return fract(p.x * p.y * p.z * (p.x + p.y + p.z)); }
void main() {
  vec3 d = normalize(uF + uR * vP.x * uTan.x + uU * vP.y * uTan.y), c = skyAt(d);
  if (uMood == 0 && d.y > -.02) {
    vec3 a = abs(d - uSun); float sq = max(max(a.x, a.y), a.z);
    c += (uNight > .5 ? vec3(.8, .86, 1.) : vec3(4., 3.4, 2.4)) * smoothstep(.034, .031, sq);
  }
  if (uMood != 1 && (uNight > .02 || uMood == 2)) { vec3 g = floor(d * 170.); float s = hash(g); c += step(.9972, s) * (uMood == 2 ? .22 : uNight) * smoothstep(.02, .3, d.y + (uMood == 2 ? 1. : 0.)) * (.35 + hash(g + 3.)); }
  o = vec4(show(c), 1.);
}`;
const BLOCK_V = SHARED + `
layout(location = 0) in uvec4 q;
#ifdef ODD
layout(location = 1) in ivec4 e; float s16(int v) { return float(v << 16 >> 16) / 256.; } float s10(int v, int by) { return float(v << (22 - by) >> 22) / 32.; }
#endif
 uniform mat4 uCam, uShade; uniform vec3 uOff; uniform bool uDepth;
out vec3 vPos, vRel, vSun; out vec2 vPx; out float vAo; flat out vec3 vRgb, vN; flat out ivec4 vWhat; flat out ivec3 vCell; flat out uint vSkin;
const vec3 U[10] = vec3[10](vec3(0,0,-1), vec3(0,0,1), vec3(1,0,0), vec3(1,0,0), vec3(1,0,0), vec3(-1,0,0), vec3(1,0,1), vec3(-1,0,1), vec3(-1,0,-1), vec3(1,0,-1));
const vec3 V[10] = vec3[10](vec3(0,1,0), vec3(0,1,0), vec3(0,0,-1), vec3(0,0,1), vec3(0,1,0), vec3(0,1,0), vec3(0,1,0), vec3(0,1,0), vec3(0,1,0), vec3(0,1,0));
const vec3 N[10] = vec3[10](vec3(1,0,0), vec3(-1,0,0), vec3(0,1,0), vec3(0,-1,0), vec3(0,0,1), vec3(0,0,-1), vec3(0,1,0), vec3(0,1,0), vec3(0,1,0), vec3(0,1,0));
void main() {
  int dir = int(q.y >> 14 & 15u), i = gl_VertexID; vec4 ao = vec4(q.z >> 24 & 3u, q.z >> 26 & 3u, q.z >> 28 & 3u, q.z >> 30 & 3u);
  if (ao.x + ao.w < ao.y + ao.z) i = int[4](1, 3, 0, 2)[i];
  vec2 k = vec2(i & 1, i >> 1), s = vec2(q.x >> 20 & 63u, q.x >> 26 & 63u); if (dir > 9) { dir -= 10; s *= 16.; }
  vec3 base = vec3(q.x & 1023u, q.y & 16383u, q.x >> 10 & 1023u), p = base + U[dir] * k.x * s.x + V[dir] * k.y * s.y;
  vec3 nrm = N[dir];
#ifdef ODD
  // A side at any angle brings its own two edges, and says how much of its picture it shows.
  vec3 eu = vec3(s16(e.x), s16(e.x >> 16), s16(e.y)), ev = vec3(s16(e.y >> 16), s16(e.z), s16(e.z >> 16)); s *= .5; nrm = normalize(cross(eu, ev));
  p = base + vec3(s10(e.w, 0), s10(e.w, 10), s10(e.w, 20)) + eu * k.x + ev * k.y;
#endif
  vSkin = q.w; vPos = p / 16.; vRel = vPos + uOff; vPx = k * s; vN = nrm; vAo = ao[i];
  vCell = ivec3(floor((base + (U[dir] * s.x + V[dir] * s.y) * .5 - (dir < 6 ? N[dir] : vec3(0))) / 16.));
  vRgb = lin(vec3(q.z & 255u, q.z >> 8 & 255u, q.z >> 16 & 255u) / 255.);
  vWhat = ivec4(q.y >> 18 & 15u, q.y >> 22 & 15u, q.y >> 26 & 15u, dir);
  vSun = (uShade * vec4(vRel + vN * .09, 1.)).xyz * .5 + .5;
  gl_Position = (uDepth ? uShade : uCam) * vec4(vRel, 1.);
}`;
const BLOCK_F = SHARED + `
in vec3 vPos, vRel, vSun; in vec2 vPx; in float vAo; flat in vec3 vRgb, vN; flat in ivec4 vWhat; flat in ivec3 vCell; flat in uint vSkin; out vec4 o; uniform highp sampler2DArray uPics; uniform bool uSkins;
uniform sampler2DShadow uMap; uniform float uTime, uReach, uFade, uGrid; uniform bool uShadows, uDepth, uClear;
float h2(ivec2 p) { uint n = uint(p.x * 1597 + p.y * 51749 + 7) * 2654435761u; n ^= n >> 15; n *= 2246822519u; n ^= n >> 13; return float(n & 65535u) / 65535.; }
float h3(ivec3 p) { return h2(ivec2(p.x + p.z * 131, p.y * 57 + p.z)); }
float line(float v, float at) { return step(at, v) * step(v, at + 1.); }
void main() {
  int m = vWhat.x, dir = vWhat.w; ivec3 seed = dir > 5 ? vCell : ivec3(floor(vPos - vN * .01));
  vec2 t = dir < 2 ? vPos.zy : dir < 4 ? vPos.xz : dir < 6 ? vPos.xy : vPx / 16.; t *= 16.;
  vec2 l = mod(t, 16.); ivec2 px = ivec2(floor(t)); float grain = h2(px + seed.zx * 7), rnd = h3(seed);
  vec2 w = fwidth(t); float near = clamp(1.7 - max(w.x, w.y) * .85, 0., 1.);
  vec3 c = vRgb; float a = 1., k = 1., shine = 0.;
#ifndef ODD
  if (uDepth) { o = vec4(0.); return; }
#endif
  bool skin = uSkins && (vSkin & 4095u) > 0u;
  // The game's own picture of this side, lying the way its recipe says.
  uint lies = vSkin >> 15; vec2 along = vPx * vec2((lies & 2u) > 0u ? -1. : 1., (lies & 4u) > 0u ? -1. : 1.); if ((lies & 1u) > 0u) along = along.yx;
  vec2 st = (vec2(vSkin >> 18 & 31u, vSkin >> 23 & 31u) + along) / 16., gx = dFdx(st), gy = dFdy(st);
  // Up close every pixel of the picture is a clean square, with an edge one screen pixel soft. Some graphics cards blur them if left to it.
  { vec2 t = st * 16., w = max((abs(gx) + abs(gy)) * 16., vec2(1e-4)), e = floor(t + .5); if (max(w.x, w.y) < 1.) st = (e + clamp((t - e) / w, -.5, .5)) / 16.; }
  if ((vSkin & 8192u) > 0u) { int r = int(rnd * 3.999); st = r == 0 ? st : r == 1 ? vec2(st.y, -st.x) : r == 2 ? -st : vec2(-st.y, st.x); }
#ifdef ODD
  if (uDepth) { if (skin ? textureGrad(uPics, vec3(st, float(vSkin & 4095u)), gx, gy).a < .4 : m == 10 || m == 14) discard; o = vec4(0.); return; }
#endif
  if (skin) {
    float id = float(vSkin & 4095u); vec4 px4 = textureGrad(uPics, vec3(st, id), gx, gy); c = px4.rgb; vec3 tone = vRgb / (m == 2 ? .64 : .40);
    if ((vSkin & 4096u) > 0u) c *= tone;
    if ((vSkin & 16384u) > 0u) { vec4 top = textureGrad(uPics, vec3(st, id + 1.), gx, gy); c = mix(c, top.rgb * tone, top.a); }
    if (m == 8) { a = max(px4.a, .10); shine = .5; }
    else if (m == 2) c *= px4.a < .5 ? .30 : 1.;
    else if (px4.a < .4) discard;
    if (m == 13) shine = .2;
  } else {
#if defined(PLANTS) || defined(ODD)
  if (m == 10 || m == 14) {
    int x = int(vPx.x), y = int(vPx.y);
    if (m == 10) { float tall = 4. + h2(ivec2(x, int(rnd * 991.))) * 10.; bool hole = float(y) > tall || h2(ivec2(x / 2, int(rnd * 77.))) < .16; if (hole && near > .3) discard; k = .62 + .5 * float(y) / 14.; }
    else { bool stem = abs(x - 8) < 1 && y < 8, head = length(vec2(x, y) - vec2(7.5, 9.)) < 3.3, leaf = y < 4 && abs(x - 8) < 4 - y; if (!stem && !head && !leaf) discard; if (!head) c = lin(vec3(.30, .50, .20)); else k = .9 + .25 * h2(px); }
    k = mix(.85, k, near);
  }
#endif
#ifndef PLANTS
  if (m == 1) k = 1. + (grain - .5) * .26 * near + (h2(px / 3 + seed.xz) - .5) * .10 * near;
  else if (m == 2) { float g = h2(px / 2 + seed.yz * 3); k = mix(.86, (g < .24 ? .52 : .82 + g * .34) * (.9 + grain * .2), near); }
  else if (m == 4) k = 1. + (h2(px / 2 + seed.xy) - .5) * .30 * near;
  else if (m == 5) { float row = floor(l.y / 4.), seam = line(mod(l.y, 4.), 0.), end = line(mod(l.x + row * 6., 16.), 0.); k = 1. - max(seam, end) * .30 * near + (h2(ivec2(px.x / 5, px.y) + seed.xz) - .5) * .17 * near; }
  else if (m == 6) { float row = floor(l.y / 4.), seam = max(line(mod(l.y, 4.), 0.), line(mod(l.x + mod(row, 2.) * 4., 8.), 0.)); k = 1. - seam * .27 * near + (h2(ivec2((l.x + mod(row, 2.) * 4.) / 8., row) + seed.xz * 5) - .5) * .13 * near + (grain - .5) * .08 * near; }
  else if (m == 7) { float lip = 12.6 - floor(h2(ivec2(px.x, seed.y)) * 2.6); if (l.y < lip) c = lin(vec3(.53, .385, .27)); k = 1. + (grain - .5) * .26 * near; }
  else if (m == 8) { bool rim = min(l.x, l.y) < 1. || max(l.x, l.y) >= 15.; float glint = step(abs(l.x - l.y - 3.), 1.) * step(4., l.x) * step(l.x, 11.); a = rim ? .82 : .26 + glint * .3; shine = .5; }
  else if (m == 9) k = 1. + (h2(ivec2(px.x, px.y / 5) + seed.xz) - .5) * .42 * near;
  else if (m == 11) { float g = h2(px / 2 + seed.xy * 11); k = 1. + (grain - .5) * .2 * near; if (g > .8 && near > .4) { c = mix(c, vec3(.75, .72, .55), .55); } }
  else if (m == 12) k = 1. + (grain - .5) * .13 * near;
  else if (m == 13) { float rim = max(step(l.x, 1.), step(15., l.y)), low = max(step(15., l.x), step(l.y, 1.)); k = 1. + (rim * .10 - low * .14 + (grain - .5) * .05) * near; shine = .25; }
  else if (m == 15) { vec2 g = floor((l + vec2(mod(floor(l.y / 5.), 2.) * 3., 0.)) / 5.); vec2 f = mod(l + vec2(mod(floor(l.y / 5.), 2.) * 3., 0.), 5.); k = 1. + (h2(ivec2(g) + seed.xz * 3) - .5) * .30 * near - step(min(f.x, f.y), 1.) * .20 * near + (grain - .5) * .07 * near; }
  else if (m == 0) k = 1. + (grain - .5) * .05 * near;
#endif
  }
  k *= skin ? 1. : .965 + .05 * rnd;
  vec3 view = normalize(vRel), n = vN; float dist = length(vRel);
  float sky = float(vWhat.z) / 15., lamp = float(vWhat.y) / 15.; sky = sky * sky * .92 + sky * .08; lamp = lamp * lamp * (.35 + lamp * .65);
  if (m == 3 && dir == 2) { vec2 p = vPos.xz + uOffsetless(); float wv = sin(p.x * 1.7 + uTime * 1.3) + sin(p.y * 2.1 - uTime * 1.1) + sin((p.x + p.y) * 1.1 + uTime * .8); n = normalize(vec3(cos(p.x * 1.7 + uTime * 1.3) * .045, 1., cos(p.y * 2.1 - uTime * 1.1) * .045)); k = 1. + wv * .035 * clamp(1.4 - dist / 160., 0., 1.); }
  float face = max(dot(n, uSun), 0.), lit = vWhat.z >= 14 ? 1. : 0.;
  if (uShadows && face > 0.) {
    vec3 s = vSun; float e = max(abs(s.x - .5), abs(s.y - .5));
    if (e < .49 && s.z < 1.) { float v = 0.; for (int y = -1; y <= 1; y++) for (int x = -1; x <= 1; x++) v += texture(uMap, vec3(s.xy + vec2(x, y) * .00052, s.z - .0007)); lit = mix(v / 9., lit, smoothstep(.40, .49, e)); if (m == 3) lit = max(lit, .35); }
  }
  if (dir > 5) face = max(face, .45);
  float ao = 1. - vAo * .19; vec3 base = c * k, up = uAmb * (.62 + .38 * n.y + .10 * abs(n.x));
  vec3 col = base * (up * mix(sky, 1., .06) * ao + uSunCol * face * lit * sky + vec3(1.55, .88, .42) * lamp * (.55 + .45 * ao));
  if (m == 4) col = base * (1.15 + .35 * uNight) + base * base * .5;
  if (m == 3) {
    float fres = pow(1. - max(dot(-view, n), 0.), 4.); vec3 back = skyAt(reflect(view, n) * vec3(1., 1., 1.));
    col = mix(col * .92, back * mix(.25, 1., sky), .10 + fres * .62); col += uSunCol * pow(max(dot(reflect(view, n), uSun), 0.), 220.) * lit * 1.6; a = .74 + fres * .22;
  } else if (shine > 0.) { float f = pow(1. - max(dot(-view, n), 0.), 3.); col += skyAt(reflect(view, n)) * f * shine * sky * .5; }
  if (uGrid > .5 && dir == 2) { vec2 e = abs(fract(vPos.xz / 16. + .5) - .5) * 16., f = fwidth(vPos.xz) * .9 + .03; col = mix(col, vec3(1.9, .75, .2), .75 * max(smoothstep(f.x, 0., e.x), smoothstep(f.y, 0., e.y)) * clamp(1.3 - dist / 260., 0., 1.)); }
  float fog = smoothstep(uReach * .45, uReach, dist); col = mix(col, skyAt(normalize(vec3(view.x, max(view.y, .02), view.z))), fog * .96);
#ifdef FADES
  if (uFade < 1.) { ivec2 g = ivec2(gl_FragCoord.xy) & 3; float d = float((g.x * 5 + g.y * 11 + g.x * g.y * 3) & 15) / 16.; if (d >= uFade) discard; }
#endif
  o = vec4(show(col), a);
}`.replace("vec2 p = vPos.xz + uOffsetless()", "vec2 p = vPos.xz + uSeat").replace("uniform bool uShadows", "uniform vec2 uSeat; uniform bool uShadows");
const FAR_V = SHARED + `
uniform mat4 uCam; uniform vec3 uOff; uniform highp isampler2D uHigh; out vec3 vRel, vN; out vec2 vAt; out float vOk;
float at(ivec2 p) { int h = texelFetch(uHigh, clamp(p, ivec2(0), ivec2(128)), 0).r; return h < -30000 ? -999. : float(h); }
void main() {
  ivec2 p = ivec2(gl_VertexID % 129, gl_VertexID / 129); float h = at(p);
  float a = at(p + ivec2(1, 0)), b = at(p - ivec2(1, 0)), c = at(p + ivec2(0, 1)), d = at(p - ivec2(0, 1));
  vOk = h < -900. ? 0. : 1.; if (h < -900.) h = max(max(a, b), max(max(c, d), 40.)); if (a < -900.) a = h; if (b < -900.) b = h; if (c < -900.) c = h; if (d < -900.) d = h;
  vN = normalize(vec3(b - a, 7., d - c)); vAt = vec2(p); vRel = vec3(float(p.x) * 4., h - 1.5, float(p.y) * 4.) + uOff; gl_Position = uCam * vec4(vRel, 1.);
}`;
const FAR_F = SHARED + `
in vec3 vRel, vN; in vec2 vAt; in float vOk; out vec4 o; uniform sampler2D uPaint; uniform sampler2D uDone; uniform vec4 uDoneAt; uniform vec2 uHere; uniform float uReach; uniform bool uSkins;
void main() {
  vec4 p = texture(uPaint, vAt / 128.); if (p.a < .5 || vOk < .999) discard; // nothing reaches out to land that was never made
  vec2 cell = floor((uHere + vAt * 4.) / 32.) - uDoneAt.xy; if (all(greaterThanEqual(cell, vec2(0.))) && all(lessThan(cell, vec2(64.))) && texelFetch(uDone, ivec2(cell), 0).r > .5) discard;
  vec3 c = lin(p.rgb) * .80; c = mix(c, vec3(dot(c, vec3(.25, .6, .15))), .14);
  // The game's own grass and leaves are deeper than the flat map's, so far land follows them.
  if (uSkins) c *= mix(vec3(1.), vec3(.50, .56, .46), smoothstep(.0, .35, (c.g - max(c.r, c.b)) / max(c.g, .001))); vec3 n = normalize(vN), v = normalize(vRel);
  vec3 col = c * (uAmb * (.62 + .38 * n.y) + uSunCol * max(dot(n, uSun), 0.) * .94);
  float fog = smoothstep(uReach * .45, uReach, length(vRel)); o = vec4(show(mix(col, skyAt(normalize(vec3(v.x, max(v.y, .02), v.z))), fog * .96)), 1.);
}`;

const mul = (a, b) => { const o = new Float32Array(16); for (let c = 0; c < 4; c++) for (let r = 0; r < 4; r++) o[c * 4 + r] = a[r] * b[c * 4] + a[4 + r] * b[c * 4 + 1] + a[8 + r] * b[c * 4 + 2] + a[12 + r] * b[c * 4 + 3]; return o; };
const dot = (a, b) => a[0] * b[0] + a[1] * b[1] + a[2] * b[2], cross = (a, b) => [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
const unit = (v) => { const l = Math.hypot(...v) || 1; return v.map((x) => x / l); }, blend = (a, b, t) => a.map((x, i) => x + (b[i] - x) * t), clamp = (v, a, b) => Math.min(b, Math.max(a, v));
const FOV = 0.8, TAN = Math.tan(FOV / 2), EVERY = 32, SHADOW = 2048;
export const distanceFor = (scale, height) => height / (2 * TAN * scale);

/** `world`: { patch(x, z), far(x, z), regions: Set("x,z") }. Throws when this PC cannot draw it. */
export function make3d(canvas, world, on) {
  const gl = canvas.getContext("webgl2", { failIfMajorPerformanceCaveat: true, antialias: true, alpha: false, powerPreference: "high-performance" });
  if (!gl) throw new Error("This PC's graphics can't show the 3D view.");
  const program = (v, f) => {
    const p = gl.createProgram();
    for (const [t, s] of [[gl.VERTEX_SHADER, v], [gl.FRAGMENT_SHADER, f]]) { const x = gl.createShader(t); gl.shaderSource(x, s); gl.compileShader(x); gl.attachShader(p, x); if (!gl.getShaderParameter(x, gl.COMPILE_STATUS) && !gl.isContextLost()) throw new Error("3D view: " + gl.getShaderInfoLog(x)); }
    gl.linkProgram(p); if (!gl.getProgramParameter(p, gl.LINK_STATUS) && !gl.isContextLost()) throw new Error("3D view: " + gl.getProgramInfoLog(p));
    const u = {}; for (let i = gl.getProgramParameter(p, gl.ACTIVE_UNIFORMS); i--;) { const n = gl.getActiveUniform(p, i).name; u[n] = gl.getUniformLocation(p, n); } return { p, u };
  };
  const sky = program(SKY_V, SKY_F), block = program(BLOCK_V, BLOCK_F), with_ = (x) => program(BLOCK_V, BLOCK_F.replace("in vec3 vPos", x + "\nin vec3 vPos")), plant = with_("#define PLANTS"), fades = with_("#define FADES"), odd = program(BLOCK_V.replace("layout(location = 0)", "#define ODD\nlayout(location = 0)"), BLOCK_F.replace("in vec3 vPos", "#define ODD\nin vec3 vPos")), far = program(FAR_V, FAR_F), none = gl.createVertexArray();
  const texture = (unit, set) => { const t = gl.createTexture(); gl.activeTexture(gl.TEXTURE0 + unit); gl.bindTexture(gl.TEXTURE_2D, t); for (const k of [gl.TEXTURE_WRAP_S, gl.TEXTURE_WRAP_T]) gl.texParameteri(gl.TEXTURE_2D, k, gl.CLAMP_TO_EDGE); for (const k of [gl.TEXTURE_MIN_FILTER, gl.TEXTURE_MAG_FILTER]) gl.texParameteri(gl.TEXTURE_2D, k, set?.smooth ? gl.LINEAR : gl.NEAREST); return t; };
  const shade = texture(0, { smooth: true }); gl.texImage2D(gl.TEXTURE_2D, 0, gl.DEPTH_COMPONENT24, SHADOW, SHADOW, 0, gl.DEPTH_COMPONENT, gl.UNSIGNED_INT, null); gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_COMPARE_MODE, gl.COMPARE_REF_TO_TEXTURE);
  const shadeTo = gl.createFramebuffer(); gl.bindFramebuffer(gl.FRAMEBUFFER, shadeTo); gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.DEPTH_ATTACHMENT, gl.TEXTURE_2D, shade, 0); gl.drawBuffers([gl.NONE]); gl.bindFramebuffer(gl.FRAMEBUFFER, null);
  const done = texture(3), marks = new Uint8Array(4096); gl.pixelStorei(gl.UNPACK_ALIGNMENT, 1); gl.texImage2D(gl.TEXTURE_2D, 0, gl.R8, 64, 64, 0, gl.RED, gl.UNSIGNED_BYTE, marks);
  // The game's own pictures, one layer each. They wait in the graphics card's memory, 1 KB apiece.
  const pics = gl.createTexture(); let skinned = false; gl.activeTexture(gl.TEXTURE5); gl.bindTexture(gl.TEXTURE_2D_ARRAY, pics); gl.texImage3D(gl.TEXTURE_2D_ARRAY, 0, gl.SRGB8_ALPHA8, 1, 1, 1, 0, gl.RGBA, gl.UNSIGNED_BYTE, new Uint8Array(4));
  for (const b of [block, plant, fades, odd]) { gl.useProgram(b.p); gl.uniform1i(b.u.uPics, 5); }
  function dress(data) {
    const n = data?.byteLength > 4 ? new DataView(data).getUint32(0, true) : 0; if (n < 2 || n > gl.getParameter(gl.MAX_ARRAY_TEXTURE_LAYERS)) return false;
    gl.activeTexture(gl.TEXTURE5); gl.bindTexture(gl.TEXTURE_2D_ARRAY, pics); gl.texImage3D(gl.TEXTURE_2D_ARRAY, 0, gl.SRGB8_ALPHA8, 16, 16, n, 0, gl.RGBA, gl.UNSIGNED_BYTE, new Uint8Array(data, 4, n * 1024)); gl.generateMipmap(gl.TEXTURE_2D_ARRAY);
    const t = (k, v) => gl.texParameteri(gl.TEXTURE_2D_ARRAY, k, v), sharp = gl.getExtension("EXT_texture_filter_anisotropic");
    t(gl.TEXTURE_MIN_FILTER, gl.NEAREST_MIPMAP_LINEAR); t(gl.TEXTURE_MAG_FILTER, gl.LINEAR); t(gl.TEXTURE_WRAP_S, gl.REPEAT); t(gl.TEXTURE_WRAP_T, gl.REPEAT); if (sharp) gl.texParameterf(gl.TEXTURE_2D_ARRAY, sharp.TEXTURE_MAX_ANISOTROPY_EXT, 8);
    skinned = true; wake(200); return true;
  }
  const land = gl.createVertexArray(); gl.bindVertexArray(land);
  { const i = new Uint16Array(128 * 128 * 6); let n = 0; for (let z = 0; z < 128; z++) for (let x = 0; x < 128; x++) { const a = z * 129 + x; i.set([a, a + 129, a + 1, a + 1, a + 129, a + 130], n); n += 6; } gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER, gl.createBuffer()); gl.bufferData(gl.ELEMENT_ARRAY_BUFFER, i, gl.STATIC_DRAW); }
  gl.bindVertexArray(null); gl.enable(gl.DEPTH_TEST); gl.enable(gl.CULL_FACE); gl.depthFunc(gl.LEQUAL);

  const cam = { x: 0, y: 70, z: 0, yaw: 0, pitch: 1.5, dist: 200 }, goal = { ...cam }, set = { hour: 10, reach: 7, shadows: true, skins: true, mood: 0, grid: 0, fly: false };
  const patches = new Map(), lands = new Map(); let running = false, dirty = true, lively = 0, last = 0, shown = "", busyNow = 0, dead = false, folk = [], quality = 1, slow = [], W = 1, H = 1, eye = [0, 0, 0], R = [1, 0, 0], U = [0, 0, -1], F = [0, -1, 0], shadeKey = "", shadeM = new Float32Array(16), markKey = "", moved = 0, fresh = 0;

  // ---- land and patches come in from the core, nearest first ----
  const layer = (buffer, from) => { const v = gl.createVertexArray(); gl.bindVertexArray(v); gl.bindBuffer(gl.ARRAY_BUFFER, buffer); gl.enableVertexAttribArray(0); gl.vertexAttribIPointer(0, 4, gl.UNSIGNED_INT, 16, from); gl.vertexAttribDivisor(0, 1); gl.bindVertexArray(null); return v; };
  const slants = (buffer, from) => { const v = gl.createVertexArray(); gl.bindVertexArray(v); gl.bindBuffer(gl.ARRAY_BUFFER, buffer); for (const i of [0, 1]) { gl.enableVertexAttribArray(i); if (i) gl.vertexAttribIPointer(1, 4, gl.INT, 32, from + 16); else gl.vertexAttribIPointer(0, 4, gl.UNSIGNED_INT, 32, from); gl.vertexAttribDivisor(i, 1); } gl.bindVertexArray(null); return v; };
  const drop = (p) => { if (p.buffer) { gl.deleteVertexArray(p.slant); gl.deleteBuffer(p.buffer); gl.deleteVertexArray(p.solid); gl.deleteVertexArray(p.clear); gl.deleteVertexArray(p.green); p.buffer = null; } };
  function filled(key, p, data) {
    const [n, c, lo, s] = new Int32Array(data, 0, 4), old = !!p.buffer; drop(p); Object.assign(p, { n, c, lo, slants: s, ready: true, stale: false, born: old ? 0 : performance.now() });
    if (n + c + s) { const q = new Uint32Array(data, 16); let hi = 0, first = 0; for (let i = 1; i < (n + c) * 4; i += 4) { const y = q[i] & 16383; if (y > hi) hi = y; if (!first && i < n * 4 && (q[i] >>> 14 & 15) > 5 && (q[i] >>> 14 & 15) < 10) first = (i - 1) / 4; } p.blocks = first || n; p.plants = n - p.blocks; p.hi = lo + hi / 16 + 1; p.buffer = gl.createBuffer(); gl.bindBuffer(gl.ARRAY_BUFFER, p.buffer); gl.bufferData(gl.ARRAY_BUFFER, q, gl.STATIC_DRAW); p.solid = layer(p.buffer, 0); p.slant = slants(p.buffer, (n + c) * 16); p.green = layer(p.buffer, p.blocks * 16); p.clear = layer(p.buffer, n * 16); }
    fresh++; markKey = ""; wake(500);
  }
  function filledLand(key, l, data) {
    const paint = new Uint8Array(data, 0, 65536), small = new Int16Array(data, 65536, 16384), high = new Int16Array(129 * 129);
    for (let z = 0; z < 129; z++) for (let x = 0; x < 129; x++) high[z * 129 + x] = small[Math.min(z, 127) * 128 + Math.min(x, 127)];
    l.high = high; l.ready = true; l.stale = false;
    if (!l.paint) { l.paint = texture(1, { smooth: true }); l.tex = texture(2); }
    gl.activeTexture(gl.TEXTURE1); gl.bindTexture(gl.TEXTURE_2D, l.paint); gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, 128, 128, 0, gl.RGBA, gl.UNSIGNED_BYTE, paint);
    // Neighbours share an edge, so no gaps show between them.
    for (const [dx, dz] of [[0, 0], [-1, 0], [0, -1], [-1, -1]]) {
      const a = lands.get(`${l.x + dx},${l.z + dz}`); if (!a?.ready) continue;
      const e = lands.get(`${a.x + 1},${a.z}`), s = lands.get(`${a.x},${a.z + 1}`), d = lands.get(`${a.x + 1},${a.z + 1}`);
      for (let i = 0; i < 128; i++) { if (e?.ready && e.high[i * 129] > -30000) a.high[i * 129 + 128] = e.high[i * 129]; if (s?.ready && s.high[i] > -30000) a.high[128 * 129 + i] = s.high[i]; }
      if (d?.ready && d.high[0] > -30000) a.high[129 * 129 - 1] = d.high[0];
      gl.activeTexture(gl.TEXTURE2); gl.bindTexture(gl.TEXTURE_2D, a.tex); gl.pixelStorei(gl.UNPACK_ALIGNMENT, 2); gl.texImage2D(gl.TEXTURE_2D, 0, gl.R16I, 129, 129, 0, gl.RED_INTEGER, gl.SHORT, a.high); gl.pixelStorei(gl.UNPACK_ALIGNMENT, 1);
    }
    wake(300);
  }
  const ground = (x, z) => { const l = lands.get(`${x >> 9},${z >> 9}`); if (!l?.ready) return null; const h = l.high[((z & 511) >> 2) * 129 + ((x & 511) >> 2)]; return h < -30000 ? null : h; };
  function want() {
    if (dead || busyNow >= 4) return;
    const next = [], px = Math.floor(goal.x / EVERY), pz = Math.floor(goal.z / EVERY), rx = goal.x >> 9, rz = goal.z >> 9, r = set.reach;
    for (let z = rz - 2; z <= rz + 2; z++) for (let x = rx - 2; x <= rx + 2; x++) {
      const k = `${x},${z}`; if (!world.regions.has(k)) continue;
      const l = lands.get(k); if (l?.busy || (l?.ready && !l.stale) || l?.bad > 2) continue;
      const d = Math.hypot((x + .5) * 512 - goal.x, (z + .5) * 512 - goal.z); next.push([l?.stale ? 600 + d : d < 400 ? -1 : d * .5, "far", k, x, z, lands]);
    }
    for (let z = pz - r; z <= pz + r; z++) for (let x = px - r; x <= px + r; x++) {
      const d = Math.hypot(x + .5 - goal.x / EVERY, z + .5 - goal.z / EVERY); if (d > r + .3 || !world.regions.has(`${x >> 4},${z >> 4}`)) continue;
      const k = `${x},${z}`, p = patches.get(k); if (p?.busy || (p?.ready && !p.stale) || p?.bad > 2) continue;
      // What the camera looks at comes before what is behind it.
      const ahead = ((x + .5) * EVERY - goal.x) * F[0] + ((z + .5) * EVERY - goal.z) * F[2]; next.push([d * EVERY - ahead * .25 + (p?.stale ? 300 : 0), "patch", k, x, z, patches]);
    }
    next.sort((a, b) => a[0] - b[0]);
    for (const [, what, k, x, z, into] of next.slice(0, 4 - busyNow)) {
      const p = into.get(k) || { x, z, bad: 0 }; into.set(k, p); p.busy = true; busyNow++;
      const from = world;
      world[what](x, z).then((d) => { if (!dead && from === world && into.get(k) === p) (what === "far" ? filledLand : filled)(k, p, d); }, () => p.bad++).finally(() => { p.busy = false; busyNow--; want(); });
    }
    on.loading?.(next.some((n) => n[0] < 1e4 && !n[5].get(n[2])?.ready));
    for (const [k, p] of patches) if (!p.busy && Math.hypot(p.x + .5 - goal.x / EVERY, p.z + .5 - goal.z / EVERY) > r + 3) { drop(p); patches.delete(k); }
    for (const [k, l] of lands) if (!l.busy && Math.max(Math.abs(l.x - rx), Math.abs(l.z - rz)) > 3) { if (l.paint) { gl.deleteTexture(l.paint); gl.deleteTexture(l.tex); } lands.delete(k); }
  }

  // ---- light by the hour ----
  function weather() {
    const a = ((set.hour - 6) / 12) * Math.PI, up = Math.sin(a), night = clamp(-up * 4, 0, 1), dusk = clamp(1 - Math.abs(up) * 3.2, 0, 1), dayv = unit([Math.cos(a), up, .38]);
    if (set.mood === 1) return { sun: unit([.3, 1, .2]), sunCol: [.5, .2, .12], amb: [1.05, .62, .5], zenith: [.10, .02, .015], horizon: [.26, .055, .035], ground: [.07, .012, .01], night: 0 };
    if (set.mood === 2) return { sun: unit([.35, .9, .3]), sunCol: [.55, .5, .75], amb: [.62, .56, .78], zenith: [.012, .008, .025], horizon: [.05, .035, .085], ground: [.01, .006, .02], night: 0 };
    const sun = night > .5 ? unit([-dayv[0], Math.max(.25, -dayv[1]), .38]) : unit([dayv[0], Math.max(.06, dayv[1]), dayv[2]]);
    const sunCol = blend(blend([2.15, 1.98, 1.70], [2.3, 1.12, .50], dusk), [.20, .27, .48], night), fade = night > .5 ? clamp((night - .5) * 2, 0, 1) : clamp(1 - night * 2, 0, 1);
    return { sun, sunCol: sunCol.map((c) => c * fade), amb: blend(blend([.58, .65, .76], [.68, .58, .62], dusk), [.17, .215, .35], night), zenith: blend(blend([.10, .27, .68], [.13, .17, .42], dusk), [.004, .007, .022], night), horizon: blend(blend([.50, .68, .92], [.95, .45, .22], dusk), [.018, .028, .06], night), ground: blend(blend([.30, .42, .56], [.36, .22, .19], dusk), [.008, .012, .026], night), night };
  }
  const light = (p, w) => { gl.uniform3fv(p.u.uSun, w.sun); gl.uniform3fv(p.u.uSunCol, w.sunCol); gl.uniform3fv(p.u.uAmb, w.amb); gl.uniform3fv(p.u.uZenith, w.zenith); gl.uniform3fv(p.u.uHorizon, w.horizon); gl.uniform3fv(p.u.uGround, w.ground); gl.uniform1f(p.u.uNight, w.night); gl.uniform1i(p.u.uMood, set.mood); };

  // ---- one picture ----
  function place() {
    const cp = Math.cos(cam.pitch), sp = Math.sin(cam.pitch), sy = Math.sin(cam.yaw), cy = Math.cos(cam.yaw);
    F = [-sy * cp, -sp, -cy * cp]; R = [cy, 0, -sy]; U = cross(R, F);
    if (set.fly) { eye = [cam.x, cam.y, cam.z]; return; }
    eye = [cam.x - F[0] * cam.dist, cam.y - F[1] * cam.dist, cam.z - F[2] * cam.dist];
    // Never under the ground.
    const g = ground(Math.floor(eye[0]), Math.floor(eye[2])); if (g != null && eye[1] < g + 3) eye[1] = g + 3;
  }
  const seen = (p) => { const c = [(p.x + .5) * EVERY - eye[0], ((p.lo ?? 0) + (p.hi ?? 100)) / 2 - eye[1], (p.z + .5) * EVERY - eye[2]], r = Math.hypot(22.7, ((p.hi ?? 100) - (p.lo ?? 0)) / 2), z = dot(c, F); return z > -r && Math.abs(dot(c, R)) < z * TAN * W / H + r * 1.6 && Math.abs(dot(c, U)) < z * TAN + r * 1.4; };
  function draw(t) {
    place(); const w = weather(), wide = set.reach * EVERY, reach = Math.max(900, cam.dist * 3.2), n = Math.max(.3, cam.dist * .004), f = reach * 1.15 + cam.dist;
    const p = new Float32Array([H / (W * TAN), 0, 0, 0, 0, 1 / TAN, 0, 0, 0, 0, (f + n) / (n - f), -1, 0, 0, 2 * f * n / (n - f), 0]), view = new Float32Array([R[0], U[0], -F[0], 0, R[1], U[1], -F[1], 0, R[2], U[2], -F[2], 0, 0, 0, 0, 1]), M = mul(p, view);
    const all = [...patches.values()].filter((p) => p.buffer), here = (p) => [p.x * EVERY - eye[0], p.lo - eye[1], p.z * EVERY - eye[2]];
    // Shadows only change when the sun, the ground or the middle of the view does.
    const shadows = set.shadows && quality > .55 && set.mood !== 1 && Math.max(...w.sunCol) > .02, half = clamp(cam.dist * 1.15, 56, wide + 16), snap = half / 8, sx = Math.round(cam.x / snap) * snap, sy = Math.round(cam.y / snap) * snap, sz = Math.round(cam.z / snap) * snap, size = Math.round(half / 12) * 12;
    if (shadows) {
      const zv = w.sun, xv = unit(cross([0, 1, .001], zv)), yv = cross(zv, xv), d = 420, c = [sx - eye[0], sy - eye[1], sz - eye[2]];
      shadeM = new Float32Array([xv[0] / size, yv[0] / size, -zv[0] / d, 0, xv[1] / size, yv[1] / size, -zv[1] / d, 0, xv[2] / size, yv[2] / size, -zv[2] / d, 0, -dot(xv, c) / size, -dot(yv, c) / size, dot(zv, c) / d, 1]);
      const key = [sx, sy, sz, size, fresh, set.hour, set.mood].join();
      if (key !== shadeKey) {
        shadeKey = key; gl.bindFramebuffer(gl.FRAMEBUFFER, shadeTo); gl.viewport(0, 0, SHADOW, SHADOW); gl.clear(gl.DEPTH_BUFFER_BIT); gl.useProgram(block.p); gl.uniformMatrix4fv(block.u.uShade, false, shadeM); gl.uniform1i(block.u.uDepth, 1); gl.uniform1i(block.u.uMap, 4); const near = (p) => Math.max(Math.abs(p.x * EVERY + 16 - sx), Math.abs(p.z * EVERY + 16 - sz)) <= size * 1.5 + 60; gl.enable(gl.POLYGON_OFFSET_FILL); gl.polygonOffset(1.5, 2);
        for (const p of all) { if (!p.blocks || !near(p)) continue; gl.uniform3fv(block.u.uOff, here(p)); gl.bindVertexArray(p.solid); gl.drawArraysInstanced(gl.TRIANGLE_STRIP, 0, 4, p.blocks); }
        // Fences, torches and crops cast theirs too, as long as they are large enough to see.
        if (size < 170 && all.some((p) => p.slants)) { gl.useProgram(odd.p); gl.uniformMatrix4fv(odd.u.uShade, false, shadeM); gl.uniform1i(odd.u.uDepth, 1); gl.uniform1i(odd.u.uMap, 4); gl.uniform1i(odd.u.uSkins, skinned && set.skins ? 1 : 0); gl.disable(gl.CULL_FACE); for (const p of all) if (p.slants && near(p)) { gl.uniform3fv(odd.u.uOff, here(p)); gl.bindVertexArray(p.slant); gl.drawArraysInstanced(gl.TRIANGLE_STRIP, 0, 4, p.slants); } gl.enable(gl.CULL_FACE); }
        gl.disable(gl.POLYGON_OFFSET_FILL); gl.bindFramebuffer(gl.FRAMEBUFFER, null);
      }
    }
    gl.viewport(0, 0, W, H); gl.clear(gl.DEPTH_BUFFER_BIT);
    gl.useProgram(sky.p); light(sky, w); gl.uniform3fv(sky.u.uR, R); gl.uniform3fv(sky.u.uU, U); gl.uniform3fv(sky.u.uF, F); gl.uniform2f(sky.u.uTan, TAN * W / H, TAN); gl.bindVertexArray(none); gl.depthMask(false); gl.disable(gl.DEPTH_TEST); gl.drawArrays(gl.TRIANGLES, 0, 3); gl.depthMask(true); gl.enable(gl.DEPTH_TEST);
    // Nearby blocks first: whatever they hide costs nothing after.
    const ready = (b) => { gl.useProgram(b.p); light(b, w); gl.uniformMatrix4fv(b.u.uCam, false, M); gl.uniformMatrix4fv(b.u.uShade, false, shadeM); gl.uniform1i(b.u.uDepth, 0); gl.uniform1i(b.u.uShadows, shadows ? 1 : 0); gl.uniform1f(b.u.uTime, (t / 1000) % 1000); gl.uniform1f(b.u.uReach, reach); gl.uniform1f(b.u.uGrid, set.grid); gl.uniform1i(b.u.uMap, 0); gl.uniform1i(b.u.uSkins, skinned && set.skins ? 1 : 0); };
    ready(block);
    gl.activeTexture(gl.TEXTURE0); gl.bindTexture(gl.TEXTURE_2D, shade);
    const order = all.filter(seen).map((p) => [Math.hypot((p.x + .5) * EVERY - eye[0], (p.z + .5) * EVERY - eye[2]), p]).sort((a, b) => a[0] - b[0]); let sides = 0;
    const each = (p, b) => { gl.uniform3fv(b.u.uOff, here(p)); gl.uniform2f(b.u.uSeat, (p.x & 63) * EVERY, (p.z & 63) * EVERY); }, young = (p) => p.born && t - p.born < 320 && !on.still(), some = (b, v, n) => { gl.bindVertexArray(v); gl.drawArraysInstanced(gl.TRIANGLE_STRIP, 0, 4, n); sides += n; };
    for (const [, p] of order) if (p.blocks && !young(p)) { each(p, block); some(block, p.solid, p.blocks); }
    for (const f of folk) { if (!f.vao) { f.buffer = gl.createBuffer(); gl.bindBuffer(gl.ARRAY_BUFFER, f.buffer); gl.bufferData(gl.ARRAY_BUFFER, body(f.name), gl.STATIC_DRAW); f.vao = layer(f.buffer, 0); } gl.uniform3f(block.u.uOff, f.x - .5 - eye[0], f.y - eye[1], f.z - .5 - eye[2]); gl.bindVertexArray(f.vao); gl.drawArraysInstanced(gl.TRIANGLE_STRIP, 0, 4, 18); }
    // Pieces that just arrived fade in; grass and flowers have holes, so they come after what is solid.
    const arrivals = order.filter(([, p]) => p.blocks && young(p));
    if (arrivals.length) { ready(fades); for (const [, p] of arrivals) { each(p, fades); gl.uniform1f(fades.u.uFade, clamp((t - p.born) / 320, .06, 1)); some(fades, p.solid, p.blocks); } }
    const green = order.filter(([d, p]) => p.plants && d < 210 && !young(p)); if (green.length) { ready(plant); for (const [, p] of green) { each(p, plant); some(plant, p.green, p.plants); } }
    const slant = order.filter(([d, p]) => p.slants && d < 330 && !young(p)); if (slant.length) { ready(odd); for (const [, p] of slant) { each(p, odd); some(odd, p.slant, p.slants); } }
    // Then the land further out, left open where real blocks already stand.
    const mx = Math.floor(goal.x / EVERY) - 32, mz = Math.floor(goal.z / EVERY) - 32, mk = mx + "," + mz + "," + fresh;
    gl.activeTexture(gl.TEXTURE3); gl.bindTexture(gl.TEXTURE_2D, done);
    if (mk !== markKey) { markKey = mk; marks.fill(0); for (const p of patches.values()) if (p.ready && (!p.born || t - p.born > 330)) { const x = p.x - mx, z = p.z - mz; if (x >= 0 && z >= 0 && x < 64 && z < 64) marks[z * 64 + x] = 255; } gl.texSubImage2D(gl.TEXTURE_2D, 0, 0, 0, 64, 64, gl.RED, gl.UNSIGNED_BYTE, marks); if ([...patches.values()].some((p) => p.born && t - p.born <= 330)) markKey = ""; }
    gl.useProgram(far.p); light(far, w); gl.uniformMatrix4fv(far.u.uCam, false, M); gl.uniform1i(far.u.uPaint, 1); gl.uniform1i(far.u.uHigh, 2); gl.uniform1i(far.u.uDone, 3); gl.uniform4f(far.u.uDoneAt, mx, mz, 0, 0); gl.uniform1f(far.u.uReach, reach); gl.uniform1i(far.u.uSkins, skinned && set.skins ? 1 : 0); gl.bindVertexArray(land);
    for (const l of lands.values()) if (l.ready) { const c = [(l.x + .5) * 512 - eye[0], 70 - eye[1], (l.z + .5) * 512 - eye[2]]; if (dot(c, F) < -420) continue; gl.activeTexture(gl.TEXTURE1); gl.bindTexture(gl.TEXTURE_2D, l.paint); gl.activeTexture(gl.TEXTURE2); gl.bindTexture(gl.TEXTURE_2D, l.tex); gl.uniform3f(far.u.uOff, l.x * 512 - eye[0], -eye[1], l.z * 512 - eye[2]); gl.uniform2f(far.u.uHere, l.x * 512, l.z * 512); gl.drawElements(gl.TRIANGLES, 128 * 128 * 6, gl.UNSIGNED_SHORT, 0); }
    // Water and glass last, from the back.
    gl.useProgram(block.p); gl.enable(gl.BLEND); gl.blendFunc(gl.SRC_ALPHA, gl.ONE_MINUS_SRC_ALPHA);
    for (let i = order.length; i--;) { const p = order[i][1]; if (p.c) { each(p, block); gl.bindVertexArray(p.clear); gl.drawArraysInstanced(gl.TRIANGLE_STRIP, 0, 4, p.c); sides += p.c; } }
    gl.disable(gl.BLEND); gl.bindVertexArray(null); api.sides = sides;
  }
  /** A small figure in the player's own colour. */
  function body(name) {
    const hue = [...name].reduce((a, c) => (a * 31 + c.codePointAt(0)) % 360, 7), rgb = (l, s = .5) => { const f = (n) => { const k = (n + hue / 30) % 12; return Math.round(255 * (l - s * Math.min(l, 1 - l) * Math.max(-1, Math.min(k - 3, 9 - k, 1)))); }; return f(0) | f(8) << 8 | f(4) << 16; }, q = [];
    for (const [x0, y0, z0, x1, y1, z1, c] of [[4, 0, 6, 12, 12, 10, rgb(.28)], [2, 12, 6, 14, 24, 10, rgb(.52)], [4, 24, 4, 12, 32, 12, 0x7a9ccf]])
      for (const [d, p, w, t] of [[0, [x1, y0, z1], z1 - z0, y1 - y0], [1, [x0, y0, z0], z1 - z0, y1 - y0], [2, [x0, y1, z1], x1 - x0, z1 - z0], [3, [x0, y0, z0], x1 - x0, z1 - z0], [4, [x0, y0, z1], x1 - x0, y1 - y0], [5, [x1, y0, z0], x1 - x0, y1 - y0]]) q.push((p[0] | p[2] << 10 | w << 20 | t << 26) >>> 0, (p[1] | d << 14 | 15 << 26) >>> 0, c, 0);
    return new Uint32Array(q);
  }

  // ---- the loop: it rests when nothing moves ----
  function wake(ms = 0) { dirty = true; lively = Math.max(lively, performance.now() + ms); if (running && !frameId && !inside) { last = 0; frameId = requestAnimationFrame(tick); } }
  let frameId = 0, inside = false;
  /** One frame at a time: whatever a frame wakes joins the next one. */
  function tick(t) { frameId = 0; if (!running || dead) return; inside = true; let again = true; try { again = step(t); } finally { inside = false; } if (again && running && !frameId) frameId = requestAnimationFrame(tick); else if (!again) last = 0; }
  function step(t) {
    const dt = last ? Math.min(.1, (t - last) / 1000) : .016, k = on.still() ? 1 : 1 - Math.exp(-dt * 13), gap = last ? t - last : 0; last = t;
    const g = set.fly ? null : ground(Math.floor(goal.x), Math.floor(goal.z)); if (g != null) goal.y = clamp(g + 1, -60, 400);
    let far = 0; for (const n of ["x", "z", "yaw", "pitch"]) { const d = goal[n] - cam[n]; far = Math.max(far, Math.abs(d) * (n === "x" || n === "z" ? 6 / cam.dist : 40)); cam[n] += d * k; }
    const dz = Math.log(goal.dist / cam.dist); cam.dist *= Math.exp(dz * k); far = Math.max(far, Math.abs(dz) * 60); { const d = goal.y - cam.y; cam.y += d * (1 - Math.exp(-dt * 6)); far = Math.max(far, Math.abs(d) * .5); }
    const moving = far > .02; if (moving) { lively = Math.max(lively, t + 5000); on.moved?.(); }
    if (moving || dirty || t < lively) {
      dirty = false; draw(t); on.drawn?.(moving);
      // Slower graphics get a simpler picture instead of a jerky one.
      if (gap && moving && ++moved > 20) { slow.push(gap); if (slow.length === 45) { const m = slow.sort((a, b) => a - b)[22]; slow = []; if (m > 24 && quality > .5) { quality -= .2; size(); } } }
    }
    if (moving) want();
    return moving || dirty || t < lively;
  }
  function size() { const r = canvas.getBoundingClientRect(), s = Math.min(devicePixelRatio || 1, 1.5) * quality; if (!r.width) return; W = canvas.width = Math.max(1, Math.round(r.width * s)); H = canvas.height = Math.max(1, Math.round(r.height * s)); wake(); }
  /** Where a spot on screen (from -1 to 1) meets a level, or the land. */
  function hit(sx, sy, level) {
    const d = unit([0, 1, 2].map((i) => F[i] + R[i] * sx * TAN * W / H + U[i] * sy * TAN));
    if (level != null) { const t = (level - eye[1]) / d[1]; return d[1] < -.02 && t > 0 && t < cam.dist * 8 ? [eye[0] + d[0] * t, level, eye[2] + d[2] * t] : null; }
    for (let t = 1, s = 1; t < 2400; t += s) { const p = eye.map((e, i) => e + d[i] * t), g = ground(Math.floor(p[0]), Math.floor(p[2])); if (g != null && p[1] <= g + 1) return p; s = Math.max(.6, Math.min(24, (p[1] - (g ?? 60)) * .3)); }
    return null;
  }
  canvas.addEventListener("webglcontextlost", (e) => { e.preventDefault(); if (dead) return; dead = true; on.lost?.(); });

  const api = { cam, goal, set, sides: 0, wake, size, hit, ground, patches, get eye() { return eye; },
    start() { running = true; size(); want(); wake(4000); }, stop() { running = false; cancelAnimationFrame(frameId); frameId = 0; }, get running() { return running; },
    jump(x, z, more) { Object.assign(goal, { x, z }, more); want(); wake(); }, snap() { const g = set.fly ? null : ground(Math.floor(goal.x), Math.floor(goal.z)); if (g != null) goal.y = g + 1; Object.assign(cam, goal); wake(); },
    change(x) { Object.assign(set, x); shadeKey = ""; want(); wake(); },
    /** Another world, or the same one with newer pieces. */
    world(w, clear) { world = w; if (clear) { for (const p of patches.values()) drop(p); patches.clear(); lands.clear(); fresh++; markKey = ""; } want(); wake(); },
    stale(regions) { for (const p of patches.values()) if (regions.has(`${p.x >> 4},${p.z >> 4}`)) { p.stale = true; p.bad = 0; } for (const [k, l] of lands) if (regions.has(k)) { l.stale = true; l.bad = 0; } want(); },
    folk(list) { for (const f of folk) if (f.vao) { gl.deleteVertexArray(f.vao); gl.deleteBuffer(f.buffer); } folk = list; wake(); }, move() { wake(); },
    project(x, y, z) { const p = [x - eye[0], y - eye[1], z - eye[2]], d = dot(p, F); return d < .5 ? null : [(dot(p, R) / (d * TAN * W / H) + 1) / 2, (1 - dot(p, U) / (d * TAN)) / 2, d]; },
    time() { draw(performance.now()); }, picture() { draw(performance.now()); return new Promise((r) => canvas.toBlob(r, "image/png")); },
    dress, end() { dead = true; running = false; cancelAnimationFrame(frameId); if (gl.isContextLost()) return;
      // Hand everything back at once, not whenever the system gets round to it.
      for (const p of patches.values()) drop(p); patches.clear(); for (const l of lands.values()) if (l.paint) { gl.deleteTexture(l.paint); gl.deleteTexture(l.tex); } lands.clear(); gl.deleteTexture(pics); gl.deleteTexture(shade); gl.deleteFramebuffer(shadeTo); canvas.width = canvas.height = 1; gl.flush(); gl.getExtension("WEBGL_lose_context")?.loseContext(); } };
  return api;
}
