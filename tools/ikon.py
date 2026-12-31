"""Uygulama ikonunu cizer: android/res altina tum boyutlar."""
import os
from PIL import Image, ImageDraw, ImageFilter
S = 1728  # 108dp x 16
R = os.path.join(os.path.dirname(__file__), "..", "android", "res")

def curve(p, n=60):
    out = []
    for i in range(0, len(p) - 1, 3):
        a, b, c, d = p[i:i + 4]
        for k in range(n + 1):
            t = k / n; u = 1 - t
            out.append(tuple(u**3 * a[j] + 3 * u * u * t * b[j] + 3 * u * t * t * c[j] + t**3 * d[j] for j in (0, 1)))
    return out
def road(d, p, w, c):
    p = [(x * S / 108, y * S / 108) for x, y in p]; w = w * S / 108
    d.line(p, fill=c, width=round(w), joint="curve")
    for x, y in p: d.ellipse((x - w / 2, y - w / 2, x + w / 2, y + w / 2), fill=c)

def background():
    im = Image.new("RGB", (1, S)); a, b = (47, 140, 255), (11, 66, 176)
    for y in range(S): im.putpixel((0, y), tuple(round(a[i] + (b[i] - a[i]) * y / S) for i in range(3)))
    im = im.resize((S, S)).convert("RGBA")
    top = Image.new("RGBA", (S, S)); d = ImageDraw.Draw(top)
    for p in ([(-5, 44), (30, 46), (70, 30), (113, 36)], [(32, -5), (34, 40), (26, 70), (32, 113)], [(30, 58), (50, 56), (80, 70), (113, 62)], [(80, -5), (74, 30), (84, 70), (78, 113)]):
        road(d, curve(p), 3.4, (255, 255, 255, 44))
    im = Image.alpha_composite(im, top)
    top = Image.new("RGBA", (S, S)); d = ImageDraw.Draw(top)
    path = curve([(14, 100), (34, 92), (54, 92), (54, 62)])
    road(d, path, 9, (9, 48, 128, 90)); road(d, path, 6, (255, 193, 48, 255))
    return Image.alpha_composite(im, top)
def foreground():
    k = S / 108
    pts = [(x * k, y * k) for x, y in ((54, 30), (38.5, 70), (54, 61.5), (69.5, 70))]
    mask = Image.new("L", (S, S)); d = ImageDraw.Draw(mask); w = 5 * k
    d.polygon(pts, fill=255); d.line(pts + pts[:1], fill=255, width=round(w))
    for x, y in pts: d.ellipse((x - w / 2, y - w / 2, x + w / 2, y + w / 2), fill=255)
    fill = Image.new("RGBA", (S, S), (255, 255, 255, 255)); fill.paste((201, 221, 251, 255), (S // 2, 0, S, S))
    arrow = Image.new("RGBA", (S, S)); arrow.paste(fill, (0, 0), mask)
    sh = Image.new("RGBA", (S, S)); m = mask.filter(ImageFilter.GaussianBlur(2.6 * k)).point(lambda v: v * 95 // 255)
    sh.paste((6, 32, 92, 255), (0, round(2.4 * k)), m)
    base = Image.new("RGBA", (S, S)); base.alpha_composite(Image.composite(sh, Image.new("RGBA", (S, S)), sh.getchannel("A")))
    base.alpha_composite(arrow)
    return base
bg, fg = background(), foreground()
def save(im, folder, name):
    os.makedirs(os.path.join(R, folder), exist_ok=True); im.save(os.path.join(R, folder, name), optimize=True)
for name, f in (("mdpi", 1), ("hdpi", 1.5), ("xhdpi", 2), ("xxhdpi", 3), ("xxxhdpi", 4)):
    n = round(108 * f)
    save(bg.convert("RGB").resize((n, n), Image.LANCZOS), f"mipmap-{name}", "ikon_arka.png")
    save(fg.resize((n, n), Image.LANCZOS), f"mipmap-{name}", "ikon_on.png")
    # Eski Android: maskelenmis tek resim
    c = Image.alpha_composite(bg, fg).crop((round(S / 6),) * 2 + (round(S * 5 / 6),) * 2); w = c.width
    m = Image.new("L", c.size); pad = round(w * .04); ImageDraw.Draw(m).rounded_rectangle((pad, pad, w - pad, w - pad), round(w * .21), fill=255); c.putalpha(m)
    save(c.resize((round(48 * f),) * 2, Image.LANCZOS), f"mipmap-{name}", "ikon.png")
    if name == "xxxhdpi": big = c
os.makedirs(os.path.join(R, "mipmap-anydpi-v26"), exist_ok=True)
open(os.path.join(R, "mipmap-anydpi-v26", "ikon.xml"), "w").write('<?xml version="1.0" encoding="utf-8"?>\n<adaptive-icon xmlns:android="http://schemas.android.com/apk/res/android">\n    <background android:drawable="@mipmap/ikon_arka" />\n    <foreground android:drawable="@mipmap/ikon_on" />\n</adaptive-icon>\n')
import sys
if len(sys.argv) > 1:
    p = Image.new("RGB", (900, 420), (235, 238, 242)); b = big.resize((384, 384), Image.LANCZOS); p.paste(b, (18, 18), b)
    r = Image.alpha_composite(bg, fg).crop((round(S / 6),) * 2 + (round(S * 5 / 6),) * 2).resize((300, 300), Image.LANCZOS); m = Image.new("L", (1200, 1200)); ImageDraw.Draw(m).ellipse((0, 0, 1199, 1199), fill=255); p.paste(r, (430, 60), m.resize((300, 300), Image.LANCZOS))
    s = big.resize((48, 48), Image.LANCZOS); p.paste(s, (790, 186), s); p.save(sys.argv[1])
