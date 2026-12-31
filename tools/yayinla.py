"""surum.json uretir: python tools/yayinla.py <cikti klasoru>  (surum manifestten okunur)"""
import hashlib, json, os, re, shutil, sys
r = os.path.join(os.path.dirname(__file__), ".."); o = sys.argv[1]
m = open(os.path.join(r, "android", "AndroidManifest.xml"), encoding="utf-8").read()
v, n = int(re.search(r'versionCode="(\d+)"', m)[1]), re.search(r'versionName="([^"]+)"', m)[1]
b = open(os.path.join(r, "carHarita.apk"), "rb").read()
shutil.copy(os.path.join(r, "carHarita.apk"), o)
json.dump(dict(version=v, name=n, size=len(b), sha256=hashlib.sha256(b).hexdigest(), url=f"https://github.com/trxyazilimgit/rkpx3-car-map/releases/download/v{n}/carHarita.apk"), open(os.path.join(o, "surum.json"), "w"), indent=1)
print(v, n, len(b))
