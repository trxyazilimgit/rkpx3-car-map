"""OSM'de cizilmemis binalari acik veriden (Overture; Microsoft/Google, ODbL) indirir: binalar.py <cikti.bin> [gecici klasor]
Cikti art arda WKB cokgenleridir. pip install duckdb"""
import concurrent.futures as cf, json, os, sys, time, urllib.request
import duckdb

SURUM = "2026-12-16.0"
X0, Y0, X1, Y1 = 25.6, 35.8, 44.9, 42.2
out, tmp = sys.argv[1], sys.argv[2] if len(sys.argv) > 2 else "bina"
os.makedirs(tmp, exist_ok=True)
t = time.time()
# Dunya 512 dosya; yalnizca Turkiye'ye degenler okunur
kutular = json.load(urllib.request.urlopen(f"https://stac.overturemaps.org/{SURUM}/buildings/building/collection.json"))["extent"]["spatial"]["bbox"][1:]
secili = [i for i, b in enumerate(kutular) if b[0] < X1 and b[2] > X0 and b[1] < Y1 and b[3] > Y0]
yollar = {}
for i in secili:
    o = json.load(urllib.request.urlopen(f"https://stac.overturemaps.org/{SURUM}/buildings/building/{i:05}/{i:05}.json"))
    yollar[i] = next(a["href"] for a in o["assets"].values() if a["href"].endswith(".parquet"))
print(len(secili), "dosya", list(yollar.values())[:1], flush=True)
duckdb.sql("install httpfs")
def indir(i):
    f = f"{tmp}/d{i}.parquet"
    if not os.path.exists(f):
        c = duckdb.connect()
        c.execute("load httpfs; set s3_region='us-west-2'; set threads=6; set memory_limit='3GB'")
        c.execute(f"""copy (select ST_AsWKB(geometry)::blob g from read_parquet('{yollar[i]}')
          where bbox.xmin between {X0} and {X1} and bbox.ymin between {Y0} and {Y1} and sources[1].dataset <> 'OpenStreetMap'
          and (bbox.xmax-bbox.xmin)*88000 * (bbox.ymax-bbox.ymin)*111000 > 30) to '{f}.yeni' (format parquet)""")
        os.replace(f + ".yeni", f)
    print(f"{time.time() - t:.0f}s", i, os.path.getsize(f) >> 20, "MB", flush=True)
    return f
with cf.ThreadPoolExecutor(4) as p: files = list(p.map(indir, secili))
n = 0
with open(out, "wb") as o:
    for f in files:
        r = duckdb.connect().execute(f"select g from '{f}'")
        while b := r.fetchmany(200_000):
            o.write(b"".join(x[0] for x in b)); n += len(b)
print(n, "bina", os.path.getsize(out) >> 20, "MB")
