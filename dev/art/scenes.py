"""Renders Kiln's landscapes and block icons. Everything here is original: shapes, textures and light.
blender -b --factory-startup -P scenes.py -- <out folder> <draft|final> <name,name...>"""
import bpy, sys, math, random
import numpy as np
out, quality, names = sys.argv[sys.argv.index("--") + 1:]
FINAL = quality == "final"

# ---- textures: 16 x 16, drawn from noise ------------------------------------
def hexc(h): return np.array([int(h[i:i+2], 16) / 255 for i in (0, 2, 4)])
def tex(name, colours, seed, kind="noise"):
    r = np.random.default_rng(seed); pal = np.array([hexc(c) for c in colours]); n = len(pal)
    g = r.random((16, 16))
    soft = (g + np.roll(g, 1, 0) + np.roll(g, 1, 1) + np.roll(g, -1, 0)) / 4
    v = {"noise": g * .55 + soft * .45, "soft": soft}.get(kind, g * .5 + soft * .5)
    v = np.argsort(np.argsort(v.ravel())).reshape(16, 16) / 256
    h = v.copy(); a = np.ones((16, 16))
    if kind == "planks":
        rows = np.arange(16) // 4; v = (v * .5 + r.random((16, 16)).cumsum(1) % 1 * .15 + np.take(r.random(4), rows)[:, None] * .35)
        v[np.arange(16) % 4 == 0] = 0; h = v
        for k in range(4): v[k * 4:(k + 1) * 4, (k * 7 + 3) % 16] *= .5
    if kind == "bark":
        col = r.random(16); v = v * .45 + col[None, :] * .55; h = v
    if kind == "bricks":
        v = .35 + v * .6
        for y in range(16):
            for x in range(16):
                if y % 4 == 3 or (x + (y // 4 % 2) * 4) % 8 == 7: v[y, x] = 0
        h = (v > 0) * .7 + v * .3
    if kind == "cobble":
        pts = r.random((14, 2)) * 16; yy, xx = np.mgrid[0:16, 0:16]
        d = np.stack([np.hypot((xx - p[0] + 8) % 16 - 8, (yy - p[1] + 8) % 16 - 8) for p in pts]); s = np.sort(d, 0)
        v = np.clip((s[1] - s[0]) / 2.2, 0, 1) * .6 + v * .35; h = np.clip((s[1] - s[0]) / 2, 0, 1)
    if kind == "strata":
        v = np.repeat(np.repeat(r.random(8), 2)[:, None], 16, 1) * .65 + v * .35; h = v
    if kind == "leaves": a = (r.random((16, 16)) > .27) * 1.; h = v
    c = pal[np.clip((v * n).astype(int), 0, n - 1)]
    def img(nm, rgb, al, space):
        i = bpy.data.images.new(nm, 16, 16, alpha=True); i.colorspace_settings.name = space
        i.pixels.foreach_set(np.concatenate([rgb, al[..., None]], 2)[::-1].astype(np.float32).ravel()); i.pack(); return i
    return img(name, c, a, "sRGB"), img(name + "_h", np.repeat(h[..., None], 3, 2), a, "Non-Color"), kind == "leaves"

HAZE = {"col": (.6, .7, .85, 1), "start": 40, "far": 260, "power": 1.0, "max": .85}
def mat(name, t=None, rough=.9, bump=.35, emit=None, strength=0, water=None, spec=.3):
    m = bpy.data.materials.new(name); m.use_nodes = True; nt = m.node_tree; nt.nodes.clear(); N = nt.nodes.new; L = nt.links.new
    o = N("ShaderNodeOutputMaterial"); b = N("ShaderNodeBsdfPrincipled"); b.inputs["Roughness"].default_value = rough; b.inputs["Specular IOR Level"].default_value = spec
    sh = b.outputs[0]
    if t:
        c, h, cut = t; uv = N("ShaderNodeUVMap")
        i = N("ShaderNodeTexImage"); i.image = c; i.interpolation = "Closest"; L(uv.outputs[0], i.inputs[0])
        j = N("ShaderNodeTexImage"); j.image = h; j.interpolation = "Closest"; L(uv.outputs[0], j.inputs[0])
        # Large soft patches of light and dark, so ground does not look tiled.
        geo = N("ShaderNodeNewGeometry"); ns = N("ShaderNodeTexNoise"); ns.inputs["Scale"].default_value = .09; L(geo.outputs["Position"], ns.inputs["Vector"])
        mr = N("ShaderNodeMapRange"); mr.inputs[1].default_value = .3; mr.inputs[2].default_value = .7; mr.inputs[3].default_value = .74; mr.inputs[4].default_value = 1.18; L(ns.outputs[0], mr.inputs[0])
        hsv = N("ShaderNodeHueSaturation"); L(i.outputs[0], hsv.inputs["Color"]); L(mr.outputs[0], hsv.inputs["Value"])
        L(hsv.outputs[0], b.inputs["Base Color"])
        bp = N("ShaderNodeBump"); bp.inputs["Strength"].default_value = bump; bp.inputs["Distance"].default_value = .06; L(j.outputs[0], bp.inputs["Height"]); L(bp.outputs[0], b.inputs["Normal"])
        if cut:
            tr = N("ShaderNodeBsdfTranslucent"); L(hsv.outputs[0], tr.inputs[0]); mx = N("ShaderNodeMixShader"); mx.inputs[0].default_value = .35; L(sh, mx.inputs[1]); L(tr.outputs[0], mx.inputs[2])
            tp = N("ShaderNodeBsdfTransparent"); m2 = N("ShaderNodeMixShader"); L(i.outputs[1], m2.inputs[0]); L(tp.outputs[0], m2.inputs[1]); L(mx.outputs[0], m2.inputs[2]); sh = m2.outputs[0]
        if emit:
            L(hsv.outputs[0], b.inputs["Emission Color"]); pn = N("ShaderNodeTexNoise"); pn.inputs["Scale"].default_value = .16; pn.inputs["Detail"].default_value = 3; L(geo.outputs["Position"], pn.inputs["Vector"]); pr = N("ShaderNodeMapRange"); pr.inputs[1].default_value = .44; pr.inputs[2].default_value = .62; pr.inputs[3].default_value = strength * .06; pr.inputs[4].default_value = strength * 1.5; L(pn.outputs[0], pr.inputs[0]); L(pr.outputs[0], b.inputs["Emission Strength"])
    if water:
        b.inputs["Base Color"].default_value = (*water, 1); b.inputs["Roughness"].default_value = .04; b.inputs["Specular IOR Level"].default_value = .6; b.inputs["Transmission Weight"].default_value = .55; b.inputs["IOR"].default_value = 1.33
        geo = N("ShaderNodeNewGeometry"); ns = N("ShaderNodeTexNoise"); ns.inputs["Scale"].default_value = .9; ns.inputs["Detail"].default_value = 4; L(geo.outputs["Position"], ns.inputs["Vector"])
        bp = N("ShaderNodeBump"); bp.inputs["Strength"].default_value = .10; L(ns.outputs[0], bp.inputs["Height"]); L(bp.outputs[0], b.inputs["Normal"])
    if emit and not t:
        b.inputs["Emission Color"].default_value = (*emit, 1); b.inputs["Emission Strength"].default_value = strength
    if HAZE["max"]:
        cd = N("ShaderNodeCameraData"); r = N("ShaderNodeMapRange"); r.inputs[1].default_value = HAZE["start"]; r.inputs[2].default_value = HAZE["far"]; r.inputs[4].default_value = HAZE["max"]; L(cd.outputs["View Distance"], r.inputs[0])
        lp = N("ShaderNodeLightPath"); mu = N("ShaderNodeMath"); mu.operation = "MULTIPLY"; L(r.outputs[0], mu.inputs[0]); L(lp.outputs["Is Camera Ray"], mu.inputs[1])
        e = N("ShaderNodeEmission"); e.inputs[0].default_value = HAZE["col"]; e.inputs[1].default_value = HAZE["power"]; mx = N("ShaderNodeMixShader"); L(mu.outputs[0], mx.inputs[0]); L(sh, mx.inputs[1]); L(e.outputs[0], mx.inputs[2]); sh = mx.outputs[0]
    L(sh, o.inputs[0]); return m

T = {
 "grass": (["3f6b26","4b7c2d","5a8d36","699c40","78a94c"], "noise"), "side": (["5a3f2a","6b4a31","7a563a","876245"], "noise"), "dirt": (["533a27","64452f","745238","825f42"], "noise"),
 "stone": (["5d5f61","6b6d6f","787a7c","858789"], "soft"), "cobble": (["3f4143","5a5c5e","707274","868889"], "cobble"), "sand": (["c9b685","d5c394","dfcfa3","e6d8b0"], "noise"), "gravel": (["6f6a67","807b77","928d89","a39e99"], "noise"),
 "snow": (["dfe8ee","e9f0f4","f2f6f9","fafcfd"], "soft"), "ice": (["8fb4d8","9fc1e0","b0cee8"], "soft"), "oak": (["4a3622","5a432a","6b5033","7a5d3d"], "bark"), "leaf": (["234512","2e5718","3a6a20","487c2a","568d34"], "leaves"),
 "spruce": (["2f2115","3b2a1b","483423","553f2b"], "bark"), "needle": (["16301f","1d3d28","254a31","2f583b"], "leaves"), "cherrylog": (["2b1c22","38252c","452f37"], "bark"), "cherry": (["d583a6","e29ab8","edb1c9","f5c8d9","fadbe6"], "leaves"),
 "planks": (["6b4f2d","83623a","977346","a98353"], "planks"), "dark": (["2c1e11","3a2817","47321e","533c25"], "planks"), "brick": (["9a8b80","7a3b2b","8c4633","9d523c","aa5e46"], "bricks"),
 "red": (["9a4a22","a95328","b75d2f","c36838"], "noise"), "clay": (["8c4a30","a05a3a","b87a50","c9a27c","7a3a28","d4b79a"], "strata"), "moss": (["47622a","547231","62823a","708f45"], "noise"),
 "nether": (["3a1212","4a1818","5b2020","6c2a29"], "noise"), "basalt": (["2b2b30","37373d","44444a","515157"], "bark"), "deep": (["2b2d31","36383d","42444a","4e5056"], "strata"), "copper": (["9c5a3f","b56a49","c67a55","d38c66"], "planks"), "verdigris": (["3f7f6c","4e917c","60a38d","74b49e"], "soft"),
 "prism": (["3c7f78","4d948b","64aa9e","83bfb2"], "bricks"), "lapis": (["1d3f86","264f9f","3563b6","4a7ac8"], "noise"), "crystal": (["6a4aa3","7f5cba","9673cd","b191de"], "cobble"), "gold": (["c98f1f","dca52c","ecbc42","f7d264"], "soft"), "lava": (["3a0f06","8a2206","c83c08","ee6410","ff9a24"], "cobble"), "iron": (["b8bcbf","c6cacd","d3d7d9","e0e3e5"], "planks"), "end": (["c9c890","d6d6a0","e2e2b2"], "cobble"),
}
class Build:
    """Collects square faces and turns them into one mesh."""
    def __init__(s): s.v, s.m, s.uv, s.mats, s.idx = [], [], [], [], {}
    def mat(s, name, **k):
        if name not in s.idx:
            s.idx[name] = len(s.mats)
            if name in T: s.mats.append(mat(name, tex(name, T[name][0], sum(map(ord, name)), T[name][1]), **k))
            else: s.mats.append(mat(name, **k))
        return s.idx[name]
    def quads(s, v, m, uv=None):
        v = np.asarray(v, np.float32).reshape(-1, 4, 3); s.v.append(v); s.m.append(np.broadcast_to(np.asarray(m), (len(v),)))
        s.uv.append(np.tile(np.array([[0, 0], [1, 0], [1, 1], [0, 1]], np.float32), (len(v), 1, 1)) if uv is None else uv)
    def finish(s):
        v = np.concatenate(s.v); n = len(v); me = bpy.data.meshes.new("w"); me.vertices.add(n * 4); me.vertices.foreach_set("co", v.ravel())
        me.loops.add(n * 4); me.loops.foreach_set("vertex_index", np.arange(n * 4)); me.polygons.add(n); me.polygons.foreach_set("loop_start", np.arange(n) * 4)
        for x in s.mats: me.materials.append(x)
        me.polygons.foreach_set("material_index", np.concatenate(s.m).astype(np.int32)); me.uv_layers.new(name="UVMap").data.foreach_set("uv", np.concatenate(s.uv).ravel()); me.update(); me.validate()
        o = bpy.data.objects.new("w", me); bpy.context.collection.objects.link(o); print("faces", n); return o
SIDES = [((1,0,0),[(1,0,0),(1,1,0),(1,1,1),(1,0,1)]),((-1,0,0),[(0,1,0),(0,0,0),(0,0,1),(0,1,1)]),((0,1,0),[(1,1,0),(0,1,0),(0,1,1),(1,1,1)]),((0,-1,0),[(0,0,0),(1,0,0),(1,0,1),(0,0,1)]),((0,0,1),[(0,0,1),(1,0,1),(1,1,1),(0,1,1)]),((0,0,-1),[(0,1,0),(1,1,0),(1,0,0),(0,0,0)])]
def voxels(b, vox, see=()):
    """vox: {(x,y,z): material}. See-through ones never hide a neighbour."""
    for (x, y, z), m in vox.items():
        for (dx, dy, dz), c in SIDES:
            o = vox.get((x+dx, y+dy, z+dz))
            if o is None or (o in see): b.quads([[(x+i, y+j, z+k) for i, j, k in c]], m)
def noise(n, scale, seed, octaves=5):
    r = np.random.default_rng(seed); t = np.zeros((n, n)); amp = 1; tot = 0
    for o in range(octaves):
        s = max(2, int(n / scale * 2 ** o) + 2); g = r.random((s + 2, s + 2)); p = np.linspace(0, s, n, endpoint=False); i = p.astype(int); f = p - i; f = f * f * (3 - 2 * f)
        a = g[i][:, i]; bb = g[i + 1][:, i]; c = g[i][:, i + 1]; d = g[i + 1][:, i + 1]; u = f[:, None]; w = f[None, :]
        t += amp * ((a * (1 - u) + bb * u) * (1 - w) + (c * (1 - u) + d * u) * w); tot += amp; amp *= .5
    return t / tot
def terrain(b, H, top, side, under, bands=None):
    """H, top and side are arrays over [x, y]."""
    n = H.shape[0]; X, Y = np.meshgrid(np.arange(n), np.arange(n), indexing="ij"); x, y, h = X.ravel(), Y.ravel(), H.ravel()
    b.quads(np.stack([np.stack([x, y, h], 1), np.stack([x+1, y, h], 1), np.stack([x+1, y+1, h], 1), np.stack([x, y+1, h], 1)], 1), top.ravel())
    for (dx, dy, _), c in SIDES[:4]:
        N = np.roll(H, (-dx, -dy), (0, 1)).copy()
        if dx == 1: N[-1] = H[-1]
        if dx == -1: N[0] = H[0]
        if dy == 1: N[:, -1] = H[:, -1]
        if dy == -1: N[:, 0] = H[:, 0]
        for k in range(1, int((H - N).max()) + 1):
            w = (H - N) >= k; xs, ys, z = X[w], Y[w], H[w] - k
            if bands is not None: mm = bands[np.clip(z, 0, len(bands) - 1)]
            elif k == 1: mm = side[w]
            else: mm = np.where(k <= 3, under[0][w], under[1][w]) if len(under) == 2 else under[0][w]
            b.quads(np.stack([np.stack([xs+i, ys+j, z+l], 1) for i, j, l in c], 1), mm)
def tree(vox, x, y, z, log, leaf, r, kind="oak"):
    if kind == "oak":
        t = r.randint(4, 6)
        for k in range(t): vox[(x, y, z+k)] = log
        for k in range(t-2, t+2):
            w = 2 if k < t else 1
            for i in range(-w, w+1):
                for j in range(-w, w+1):
                    if abs(i) == w and abs(j) == w and r.random() < .6: continue
                    vox.setdefault((x+i, y+j, z+k), leaf)
    elif kind == "spruce":
        t = r.randint(7, 12)
        for k in range(t): vox[(x, y, z+k)] = log
        for k in range(2, t+2):
            w = max(0, min(3, (t+1-k)//2 - ((t-k) % 2 == 0)))
            for i in range(-w, w+1):
                for j in range(-w, w+1):
                    if abs(i)+abs(j) <= w+(w > 1): vox.setdefault((x+i, y+j, z+k), leaf)
        vox[(x, y, z+t+1)] = leaf
    elif kind == "big":
        t = r.randint(6, 9)
        for k in range(t): vox[(x, y, z+k)] = log
        for (cx, cy, cz, R) in [(0, 0, t+1, 3.6), (2, 1, t-1, 2.6), (-2, -1, t, 2.8), (1, -3, t-1, 2.4), (-1, 3, t-1, 2.4)]:
            q = int(R) + 1
            for i in range(-q, q+1):
                for j in range(-q, q+1):
                    for k in range(-q, q+1):
                        if (i*i + j*j + (k*1.5)**2) < R*R - r.random()*1.6: vox.setdefault((x+cx+i, y+cy+j, z+cz+k), leaf)
def house(b, vox, x, y, z, w=9, d=7, wall="planks", post="dark", roof="brick", lit=6):
    P, W, R, C, G = b.mat(post), b.mat(wall), b.mat(roof), b.mat("cobble"), b.mat("window", emit=(1, .42, .11), strength=lit * .45, rough=.2)
    for i in range(w):
        for j in range(d):
            for k in range(-3, 5):
                e = i in (0, w-1) or j in (0, d-1)
                if not e and k >= 0: continue
                c = i in (0, w-1) and j in (0, d-1)
                win = k in (1, 2) and not c and ((j == 0 and i in (2, w-3)) or (i in (0, w-1) and j in (2, d-3)))
                if j == 0 and i == w//2 and k in (0, 1): m = P
                else: m = C if k < 0 else P if c else G if win else W
                vox[(x+i, y+j, z+k)] = m
    for k in range((d+3)//2):
        for i in range(-1, w+1):
            for j in (k-1, d-k): vox[(x+i, y+j, z+4+k)] = R
            if i in (0, w-1):
                for j in range(k, d-k): vox.setdefault((x+i, y+j, z+4+k), W)
    for k in range(3, 10): vox[(x+w-2, y+d-2, z+k)] = C
def lantern(b, vox, x, y, z, s=30):
    vox[(x, y, z)] = b.mat("dark"); vox[(x, y, z+1)] = b.mat("dark"); vox[(x, y, z+2)] = b.mat("glow", emit=(1, .42, .10), strength=s * .3)
def sky(elev, rot, strength, sun=1.0):
    w = bpy.data.worlds.new("w"); bpy.context.scene.world = w; w.use_nodes = True; nt = w.node_tree; s = nt.nodes.new("ShaderNodeTexSky")
    kinds = [e.identifier for e in s.bl_rna.properties["sky_type"].enum_items]; s.sky_type = next(k for k in ("MULTIPLE_SCATTERING", "NISHITA", "SINGLE_SCATTERING", "HOSEK_WILKIE") if k in kinds)
    s.sun_elevation = math.radians(elev); s.sun_rotation = math.radians(rot); s.sun_intensity = sun; s.sun_size = math.radians(1.2)
    bg = nt.nodes["Background"]; bg.inputs[1].default_value = strength; nt.links.new(s.outputs[0], bg.inputs[0])
def flat(col, strength, stars=False, low=(.022, .042, .11), high=(.008, .014, .045)):
    w = bpy.data.worlds.new("w"); bpy.context.scene.world = w; w.use_nodes = True; nt = w.node_tree; bg = nt.nodes["Background"]; bg.inputs[0].default_value = (*col, 1); bg.inputs[1].default_value = strength
    if stars:
        N = nt.nodes.new; L = nt.links.new; co = N("ShaderNodeTexCoord"); v = N("ShaderNodeTexVoronoi"); v.inputs["Scale"].default_value = 170; L(co.outputs["Generated"], v.inputs["Vector"])
        r = N("ShaderNodeMapRange"); r.inputs[1].default_value = .0; r.inputs[2].default_value = .055; r.inputs[3].default_value = 5; r.inputs[4].default_value = 0; L(v.outputs["Distance"], r.inputs[0])
        sep = N("ShaderNodeSeparateXYZ"); L(co.outputs["Generated"], sep.inputs[0]); g = N("ShaderNodeValToRGB"); g.color_ramp.elements[0].position = .5; g.color_ramp.elements[0].color = (*low, 1); g.color_ramp.elements[1].position = .72; g.color_ramp.elements[1].color = (*high, 1); L(sep.outputs[2], g.inputs[0])
        ad = N("ShaderNodeMixRGB"); ad.blend_type = "ADD"; ad.inputs[0].default_value = 1; L(g.outputs[0], ad.inputs[1]); L(r.outputs[0], ad.inputs[2]); L(ad.outputs[0], bg.inputs[0])
def sunlamp(col, power, elev, rot):
    l = bpy.data.lights.new("s", "SUN"); l.color = col; l.energy = power; l.angle = .02; o = bpy.data.objects.new("s", l); o.rotation_euler = (math.radians(90 - elev), 0, math.radians(rot)); bpy.context.collection.objects.link(o)
def camera(pos, look, lens=32, focus=None, f=4):
    from mathutils import Vector
    c = bpy.data.cameras.new("c"); c.lens = lens; c.clip_end = 2000; o = bpy.data.objects.new("c", c); o.location = pos; o.rotation_euler = (Vector(look) - Vector(pos)).to_track_quat("-Z", "Y").to_euler(); bpy.context.collection.objects.link(o); bpy.context.scene.camera = o
    if focus: c.dof.use_dof = True; c.dof.focus_distance = focus; c.dof.aperture_fstop = f
def reset():
    bpy.ops.wm.read_factory_settings(use_empty=True); s = bpy.context.scene; s.render.engine = "CYCLES"; p = bpy.context.preferences.addons["cycles"].preferences
    try:
        p.compute_device_type = "HIP"; p.get_devices()
        for d in p.devices: d.use = d.type == "HIP"
        s.cycles.device = "GPU" if any(d.use for d in p.devices) else "CPU"
    except Exception as e: print("gpu", e)
    print("device", s.cycles.device); s.cycles.samples = 160 if FINAL else 40; s.cycles.use_denoising = True; s.cycles.use_adaptive_sampling = True; s.cycles.max_bounces = 6; s.cycles.transparent_max_bounces = 12
    v = [i.identifier for i in s.view_settings.bl_rna.properties["view_transform"].enum_items]; s.view_settings.view_transform = "AgX"; s.view_settings.look = "AgX - Medium High Contrast"
def render(name, w, h, exposure=0, alpha=False):
    s = bpy.context.scene
    if alpha: s.view_settings.view_transform = "Standard"; s.view_settings.look = "None"
    s.render.resolution_x, s.render.resolution_y = (w, h) if FINAL else (w // 2, h // 2); s.view_settings.exposure = exposure; s.render.film_transparent = alpha
    s.render.image_settings.file_format = "PNG" if alpha else "WEBP"; s.render.image_settings.color_mode = "RGBA" if alpha else "RGB"; s.render.image_settings.quality = 82; s.render.filepath = f"{out}/{name}"; bpy.ops.render.render(write_still=True)
def haze(col, start, far, mx=.85, power=1.0): HAZE.update(col=(*col, 1), start=start, far=far, max=mx, power=power)

N = 190
def base(seed, scale, height, lake=None, flatness=1.0):
    h = noise(N, scale, seed) ** flatness; return h
def land(name, seed, top, side, trees, *, height, scale=60, water=10, sandy=True, ridge=0, wcol=(.03, .12, .16), step=None, spots=None):
    b = Build(); r = random.Random(seed); X, Y = np.meshgrid(np.arange(N), np.arange(N), indexing="ij")
    h = noise(N, scale, seed) - .5; far = np.clip((Y - 70) / 110, 0, 1)
    H = water + 3 + h * height + ridge * far ** 1.5 * (noise(N, 45, seed + 9) * 1.5)
    if spots: H = spots(X, Y, H)
    if step: H = np.round(H / step) * step + (noise(N, 12, seed + 3) > .55)
    H = np.maximum(np.round(H).astype(int), 1)
    g, sd, dt, st = b.mat(top), b.mat(side), b.mat("dirt"), b.mat("stone"); topm = np.full(H.shape, g); sidem = np.full(H.shape, sd)
    if sandy: k = H <= water + (noise(N, 18, seed + 5) > .5); topm[k] = b.mat("sand"); sidem[k] = b.mat("sand")
    slope = np.maximum(abs(np.roll(H, -1, 0) - H), abs(np.roll(H, -1, 1) - H)); topm[slope > 3] = st; sidem[slope > 3] = st
    return b, r, H, topm, sidem, [np.full(H.shape, dt), np.full(H.shape, st)]
def water_plane(b, z, col):
    m = b.mat("water", water=col); b.quads([[(-200, -100, z), (N + 200, -100, z), (N + 200, N + 300, z), (-200, N + 300, z)]], m)
def forest(b, r, H, vox, water, log, leaf, kind, dense, seed, clear, see):
    L, F = b.mat(log), b.mat(leaf); see.add(F); d = noise(N, 30, seed + 21); used = []
    for _ in range(int(9000 * dense)):
        x, y = r.randrange(4, N - 4), r.randrange(4, N - 4)
        if H[x, y] <= water + 1 or d[x, y] < .5 or clear(x, y) or any(abs(x-a) < 4 and abs(y-c) < 4 for a, c in used[-500:]): continue
        used.append((x, y)); tree(vox, x, y, int(H[x, y]), L, F, r, kind)
def flat_at(H, x, y, w, d, z):
    H[x-2:x+w+2, y-3:y+d+2] = z

def meadow():
    haze((.72, .74, .80), 70, 420, .78); b, r, H, t, s, u = land("meadow", 11, "grass", "side", 0, height=24, water=10, ridge=40)
    see, vox = set(), {}; hx, hy = 108, 52; flat_at(H, hx, hy, 9, 7, 13); t[hx-2:hx+11, hy-3:hy+9] = b.mat("grass"); house(b, vox, hx, hy, 13); lantern(b, vox, hx+2, hy-3, 13); lantern(b, vox, hx-3, hy-1, 13)
    forest(b, r, H, vox, 10, "oak", "leaf", "oak", .5, 11, lambda x, y: (hx-12 < x < hx+18 and y < hy+16) or y < 26, see); voxels(b, vox, see); terrain(b, H, t, s, u); water_plane(b, 10.8, (.03, .11, .13)); b.finish()
    sky(17, -118, .24); camera((90, 2, 25), (100, 62, 20), 29, 58, 7)
def peaks():
    haze((.62, .74, .9), 60, 360, .8); b, r, H, t, s, u = land("peaks", 23, "snow", "snow", 0, height=20, water=9, ridge=88, sandy=False)
    see, vox = set(), {}; hx, hy = 104, 50; flat_at(H, hx, hy, 9, 7, 14); t[hx-2:hx+11, hy-3:hy+9] = b.mat("snow"); house(b, vox, hx, hy, 14, wall="planks", roof="dark", lit=5); lantern(b, vox, hx-3, hy-1, 14, 20)
    forest(b, r, H, vox, 9, "spruce", "needle", "spruce", .8, 23, lambda x, y: (hx-10 < x < hx+16 and y < hy+14) or y < 26 or H[x, y] > 46, see); voxels(b, vox, see); terrain(b, H, t, s, u); water_plane(b, 9.8, (.05, .14, .2)); b.finish()
    sky(21, -70, .20); camera((84, 6, 26), (98, 64, 24), 30, 56, 6)
def mesa():
    haze((.86, .72, .62), 80, 420, .72); b, r, H, t, s, u = land("mesa", 37, "red", "red", 0, height=9, water=6, sandy=False)
    X, Y = np.meshgrid(np.arange(N), np.arange(N), indexing="ij"); p = noise(N, 62, 71); q = noise(N, 30, 72); cx = 98 + 16 * np.sin(Y / 24); gap = np.abs(X - cx) - 17 - 12 * q
    up = np.clip(gap / 5, 0, 1) * np.clip((Y - 40) / 12, 0, 1); M = up * (12 + 34 * p) + np.clip((gap - 13) / 5, 0, 1) * np.clip((Y - 56) / 10, 0, 1) * (8 + 30 * q)
    H = (H + np.round(M / 3) * 3).astype(int); river = np.abs(X - cx) < 6; H[river] = np.minimum(H[river], 4)
    cols = [["8f4526","9c4e2c","aa5933"], ["b06a3f","bd774a","c98656"], ["c9a07a","d6b18c","e2c4a2"], ["7c3a28","874331","944d39"], ["a4552f","b16138","bd6e43"], ["6b4538","775043","835b4d"]]
    ids = []
    for i, c in enumerate(cols): T[f"band{i}"] = (c, "soft"); ids.append(b.mat(f"band{i}"))
    rr = np.random.default_rng(5); bands = []
    while len(bands) < 90: bands += [ids[rr.choice(6, p=[.27, .2, .12, .14, .19, .08])]] * int(rr.integers(1, 4))
    t[:] = b.mat("red"); t[(H <= 8) & (np.abs(X - cx) < 11)] = b.mat("sand"); vox = {}; F = b.mat("leaf"); L = b.mat("oak"); see = {F}
    for _ in range(60):
        x, y = r.randrange(6, N - 6), r.randrange(34, N - 6)
        if H[x, y] > 5 and abs(x - cx[x, y]) < 20: tree(vox, x, y, int(H[x, y]), L, F, r)
    voxels(b, vox, see); terrain(b, H, t, s, u, np.array(bands)); water_plane(b, 6.2, (.05, .17, .17)); b.finish()
    sky(24, -112, .19); camera((97, -2, 25), (101, 70, 21), 28, 70, 8)
def cherry():
    haze((.93, .82, .84), 60, 340, .8); b, r, H, t, s, u = land("cherry", 52, "grass", "side", 0, height=22, water=11, ridge=60)
    see, vox = set(), {}; hx, hy = 112, 58; flat_at(H, hx, hy, 9, 7, 14); t[hx-2:hx+11, hy-3:hy+9] = b.mat("grass"); house(b, vox, hx, hy, 14, wall="planks", roof="dark", lit=3)
    forest(b, r, H, vox, 11, "cherrylog", "cherry", "big", .5, 52, lambda x, y: (hx-9 < x < hx+16 and y < hy+12) or y < 24, see); voxels(b, vox, see); terrain(b, H, t, s, u); water_plane(b, 11.8, (.04, .13, .15)); b.finish()
    sky(28, -50, .17); camera((88, 2, 27), (100, 60, 18), 30, 58, 6)
def night():
    haze((.07, .12, .24), 60, 380, .8); b, r, H, t, s, u = land("night", 64, "grass", "side", 0, height=14, water=10, ridge=34)
    see, vox = set(), {}; spots = [(96, 50, 9, 7, "brick"), (117, 62, 9, 7, "dark"), (82, 72, 11, 7, "dark"), (104, 84, 9, 7, "brick")]
    for x, y, w, d, roof in spots: flat_at(H, x, y, w, d, 13); t[x-2:x+w+2, y-3:y+d+2] = b.mat("grass"); s[x-3:x+w+3, y-4:y+d+3] = b.mat("side"); house(b, vox, x, y, 13, w, d, roof=roof, lit=9); lantern(b, vox, x-2, y-2, 13, 60)
    forest(b, r, H, vox, 10, "oak", "leaf", "oak", .5, 64, lambda x, y: (70 < x < 138 and y < 100) or y < 48, see); voxels(b, vox, see); terrain(b, H, t, s, u); water_plane(b, 10.8, (.01, .03, .06)); b.finish()
    flat((.02, .03, .08), .85, True); sunlamp((.55, .68, 1), 1.5, 40, 62); camera((90, 6, 25), (103, 66, 19), 30, 56, 6)
def coast():
    haze((.62, .8, .92), 70, 420, .8); b, r, H, t, s, u = land("coast", 80, "grass", "side", 0, height=44, scale=48, water=16)
    H[:] = np.maximum(H - 6, 3); w = 14; k = H <= w + 1; t[k] = b.mat("sand"); s[k] = b.mat("sand"); see, vox = set(), {}
    forest(b, r, H, vox, w + 1, "oak", "leaf", "big", .35, 80, lambda x, y: y < 22, see); voxels(b, vox, see); terrain(b, H, t, s, u); water_plane(b, w + .8, (.02, .22, .27)); b.finish()
    sky(34, -40, .15); camera((90, -8, 36), (102, 70, 16), 28, 70, 8)
def ember():
    haze((.22, .045, .03), 25, 190, .9, .8); b = Build(); a = noise(N, 40, 90); q = noise(N, 26, 91); H = np.round(5 + a * 26 - 6 + (np.meshgrid(np.arange(N), np.arange(N), indexing="ij")[1] > 95) * 22 * q).astype(int); H = np.maximum(H, 1)
    n, ba = b.mat("nether"), b.mat("basalt"); t = np.where(q > .52, ba, n); terrain(b, H, t, t, [t]); r = random.Random(4); vox = {}
    for _ in range(70):
        x, y = r.randrange(20, 170), r.randrange(34, 170); w = r.randint(1, 3); top = r.randint(18, 60)
        if 86 < x < 112 and y < 75: continue
        for i in range(-w, w+1):
            for j in range(-w, w+1):
                for k in range(0, top - (abs(i)+abs(j))*r.randint(2, 4)): vox[(x+i, y+j, k)] = ba if w < 3 else n
    voxels(b, vox); lava = b.mat("lava", emit=1, strength=2.2); xs = np.arange(-60, 260); X, Y = np.meshgrid(xs, xs, indexing="ij"); x, y = X.ravel(), Y.ravel(); z = np.full(len(x), 12.7); b.quads(np.stack([np.stack([x, y, z], 1), np.stack([x+1, y, z], 1), np.stack([x+1, y+1, z], 1), np.stack([x, y+1, z], 1)], 1), lava); b.finish()
    flat((.12, .02, .012), 1.0); sunlamp((1, .45, .25), 1.6, 50, -40); camera((92, 4, 30), (100, 66, 18), 28, 60, 6)
def end():
    haze((.05, .035, .09), 60, 300, .8); b = Build(); X, Y = np.meshgrid(np.arange(N), np.arange(N), indexing="ij"); a = noise(N, 36, 120); vox = {}; r = random.Random(9); e = b.mat("end"); d = b.mat("deep"); c = b.mat("crystal", rough=.15, emit=1, strength=2.2, spec=.7)
    for (cx, cy, cz, R) in [(112, 60, 16, 17), (70, 96, 24, 13), (150, 100, 28, 15), (104, 140, 34, 20), (40, 60, 8, 12), (96, 22, 6, 9)]:
        for i in range(-R, R+1):
            for j in range(-R, R+1):
                q = 1 - math.hypot(i, j) / R - (a[(cx+i) % N, (cy+j) % N] - .5) * .5
                if q > 0:
                    for k in range(int(cz - q ** .7 * R * .8 * (.35 + 1.3 * a[(cx*3+i*2) % N, (cy*3+j*2) % N])), cz + 1 + int(q * 2.4)): vox[(cx+i, cy+j, k)] = e if k > cz - 3 else d
        for _ in range(R // 3):
            i, j = r.randint(-R//2, R//2), r.randint(-R//2, R//2)
            big = r.random() < .4
            for u in range(2 if big else 1):
                for w in range(2 if big else 1):
                    for k in range(r.randint(5, 9) if big else r.randint(2, 6)): vox[(cx+i+u, cy+j+w, cz+k)] = c
    voxels(b, vox); b.finish(); flat((.05, .03, .1), .7, True, (.034, .010, .055), (.003, .002, .010)); sunlamp((.86, .74, 1), 3, 30, -58); camera((92, -14, 34), (100, 62, 20), 30, 70, 8)
SCENES = dict(meadow=meadow, peaks=peaks, mesa=mesa, cherry=cherry, night=night, coast=coast, ember=ember, end=end)
EXPO = dict(meadow=0, peaks=0, mesa=0, cherry=0, night=.9, coast=0, ember=.2, end=.6)

BLOCKS = dict(grass=("grass", "side"), snow=("snow", "side"), oak=("planks", "planks"), stone=("stone", "stone"), cobble=("cobble", "cobble"), copper=("copper", "copper"), verdigris=("verdigris", "verdigris"), brick=("brick", "brick"), clay=("red", "clay"), prism=("prism", "prism"), lapis=("lapis", "lapis"), crystal=("crystal", "crystal"), gold=("gold", "gold"), lava=("lava", "basalt"), iron=("iron", "iron"), deep=("deep", "deep"), cherry=("cherry", "cherry"), sand=("sand", "sand"), nether=("nether", "nether"), leaf=("leaf", "leaf"), end=("end", "end"), ice=("ice", "ice"))
def block(name, size=256):
    haze((0, 0, 0), 0, 1, 0); b = Build()
    if name == "kiln":
        r = random.Random(3); cols = [mat(f"b{i}", rough=.75) for i in range(5)]
        for m, c in zip(cols, ["8a3b26", "9c472e", "ab5436", "7c3322", "b86243"]):
            p = next(n for n in m.node_tree.nodes if n.type == "BSDF_PRINCIPLED"); p.inputs["Base Color"].default_value = (*(hexc(c) ** 2.2), 1)
            ns = m.node_tree.nodes.new("ShaderNodeTexNoise"); ns.inputs["Scale"].default_value = 26; ns.inputs["Detail"].default_value = 6; bp = m.node_tree.nodes.new("ShaderNodeBump"); bp.inputs["Strength"].default_value = .35; bp.inputs["Distance"].default_value = .02
            m.node_tree.links.new(ns.outputs[0], bp.inputs["Height"]); m.node_tree.links.new(bp.outputs[0], p.inputs["Normal"])
        mortar = mat("mortar", rough=.95); next(n for n in mortar.node_tree.nodes if n.type == "BSDF_PRINCIPLED").inputs["Base Color"].default_value = (.10, .075, .06, 1); fire = mat("fire", emit=(1, .27, .03), strength=1.5)
        def box(lo, hi, m, bev=0):
            bpy.ops.mesh.primitive_cube_add(size=1, location=[(p + q) / 2 for p, q in zip(lo, hi)]); o = bpy.context.object; o.scale = [q - p for p, q in zip(lo, hi)]; bpy.ops.object.transform_apply(location=False, rotation=False, scale=True); o.data.materials.append(m)
            if bev: d = o.modifiers.new("b", "BEVEL"); d.width = bev; d.segments = 3
            return o
        R, D, g = 5, .22, .012; h = 1 / R; hole = lambda x, z: abs(x - .5) < .27 - max(0, z - .42) * .9 and z < .62
        core = box((.03, .03, .01), (.97, .97, .985), mortar); cut = box((.24, -.2, -.1), (.76, .7, .60), mortar); md = core.modifiers.new("c", "BOOLEAN"); md.object = cut; md.operation = "DIFFERENCE"; cut.hide_render = True
        box((.24, .60, .02), (.76, .64, .60), fire); box((.24, .08, .0), (.76, .62, .03), fire)
        for z in range(R):
            off = .5 if z % 2 else 0
            for side in range(4):
                w = 1 / 3; x = -off * w
                while x < 1 - 1e-6:
                    lo, hi = max(0, x), min(1, x + w); x += w
                    parts = [(lo, hi)]
                    if side == 0 and z < 3: parts = [(lo, min(hi, .25)), (max(lo, .75), hi)]
                    if side % 2: parts = [(max(lo, D * .5), min(hi, 1 - D * .5))]
                    for lo2, hi2 in parts:
                      if hi2 - lo2 < .05: continue
                      j = r.uniform(-.006, .006); d0, d1 = j, D
                      q = {0: ((lo2 + g, d0, z * h + g), (hi2 - g, d1, (z + 1) * h - g)), 1: ((1 - d1, lo2 + g, z * h + g), (1 - d0, hi2 - g, (z + 1) * h - g)), 2: ((lo2 + g, 1 - d1, z * h + g), (hi2 - g, 1 - d0, (z + 1) * h - g)), 3: ((d0, lo2 + g, z * h + g), (d1, hi2 - g, (z + 1) * h - g))}[side]
                      box(*q, r.choice(cols), .016)
        for i in range(3):
            y0 = .0
            for w in ([.5, .5] if i % 2 else [.25, .5, .25]): box((i / 3 + g, y0 + g, .96), ((i + 1) / 3 - g, y0 + w - g, 1.03 + r.uniform(-.004, .004)), r.choice(cols), .016); y0 += w
        l = bpy.data.lights.new("f", "POINT"); l.color = (1, .36, .08); l.energy = 3; l.shadow_soft_size = .1; o = bpy.data.objects.new("f", l); o.location = (.5, .3, .3); bpy.context.collection.objects.link(o)
    else:
        t, s = BLOCKS[name]; k = {"bump": .8, "rough": .25 if name in ("gold", "crystal", "ice", "prism", "iron", "copper") else .85}
        tk = dict(k, emit=1, strength=4) if t == "lava" else dict(k)
        tm, sm = b.mat(t, **tk), b.mat(s, **k)
        if name == "grass" or name == "snow": pass
        for (dx, dy, dz), c in SIDES:
            if dz: b.quads([c], tm)
            elif name in ("grass", "snow"):
                lo = [(i, j, q * .78) for i, j, q in c]; hi = [(i, j, .78 + q * .22) for i, j, q in c]; b.quads([lo], sm, np.array([[[0, 0], [1, 0], [1, .78], [0, .78]]], np.float32)); b.quads([hi], tm, np.array([[[0, .78], [1, .78], [1, 1], [0, 1]]], np.float32))
            else: b.quads([c], sm)
    if name != "kiln": b.finish()
    flat((.75, .82, 1), .55); sunlamp((1, .93, .82), 4.2, 48, -28); sunlamp((.6, .75, 1), .8, 20, 70); camera((-2.6 if name != "kiln" else 2.4, -3.3, 2.75), (.5, .5, .47), 78); render(f"block-{name}", size, size, -.35, True)

for n in names.split(","):
    reset()
    if n.startswith("block:"):
        for i, k in enumerate(list(BLOCKS) + ["kiln"] if n == "block:all" else [n[6:]]):
            if i: reset()
            block(k, 1024 if k == "kiln" else 192)
    else: SCENES[n](); render(n, 1920, 860, EXPO[n])
