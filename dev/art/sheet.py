"""Contact sheet: blender -b -P sheet.py -- out.png a.webp b.webp ..."""
import bpy, sys, numpy as np
o, *fs = sys.argv[sys.argv.index("--")+1:]; W, H = 960, 430; rows = (len(fs)+1)//2; sheet = np.ones((rows*H, 2*W, 4), np.float32)
for n, f in enumerate(fs):
    i = bpy.data.images.load(f); i.scale(W, H); a = np.empty(W*H*4, np.float32); i.pixels.foreach_get(a); r = rows-1-n//2; sheet[r*H:(r+1)*H, (n%2)*W:(n%2+1)*W] = a.reshape(H, W, 4)
s = bpy.data.images.new("s", 2*W, rows*H); s.pixels.foreach_set(sheet.ravel()); s.filepath_raw = o; s.file_format = "JPEG"; s.save()
