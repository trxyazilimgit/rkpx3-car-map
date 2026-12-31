"""Acik verideki isletme adreslerinden mahalle adlarini cikarir: mahalleler.py <cikti.tsv> [adres.parquet] [bolge.parquet]
Yalnizca adreste acikca yazan mahalle alinir; ilce denetimi ve gruplama paketleyicide yapilir. pip install duckdb"""
import collections, os, re, sys
import duckdb

SURUM = "2026-12-16.0"
KOK = f"s3://overturemaps-us-west-2/release/{SURUM}/theme="
out, adr, div = (sys.argv[1:] + ["tr_adr.parquet", "tr_div.parquet"][len(sys.argv) - 2:])[:3]
c = duckdb.connect()
if not (os.path.exists(adr) and os.path.exists(div)): c.execute("install httpfs; load httpfs; set s3_region='us-west-2'")
if not os.path.exists(adr):
    c.execute(f"""copy (select names.primary n, confidence f, sources[1].dataset d, addresses[1].freeform a, addresses[1].locality l, addresses[1].region r, addresses[1].country u,
      (bbox.xmin+bbox.xmax)/2 x, (bbox.ymin+bbox.ymax)/2 y from read_parquet('{KOK}places/type=place/*')
      where bbox.xmin between 25.6 and 44.9 and bbox.ymin between 35.8 and 42.2) to '{adr}' (format parquet)""")
if not os.path.exists(div):
    c.execute(f"""copy (select names.primary n, subtype s, class k, region r, sources[1].dataset d, (bbox.xmin+bbox.xmax)/2 x, (bbox.ymin+bbox.ymax)/2 y
      from read_parquet('{KOK}divisions/type=division/*') where country='TR') to '{div}' (format parquet)""")

tablo = str.maketrans("çğıöşüâîûÇĞİIÖŞÜÂÎÛ", "cgiosuaiucgiiosuaiu")
sade = lambda s: re.sub(r"[^a-z0-9 ]", "", s.translate(tablo).lower()).strip()
bosluksuz = lambda s: sade(s).replace(" ", "")
MAH = r"mahallesi|mahalesi|mahhallesi|mahalle|mah|mh"
# Turkiye'de gercekten kullanilan mahalle/koy adlari ve en yaygin yazilislari
yazim = collections.defaultdict(collections.Counter)
for n, in c.execute(f"select n from '{div}' where n is not null and (s in ('neighborhood','macrohood') or k in ('village','hamlet'))").fetchall():
    n = re.sub(rf"\s+({MAH}|köyü)\.?$", "", n, flags=re.I).strip()
    if 2 < len(n) < 40 and not n.isupper(): yazim[bosluksuz(n)][n] += 1
bilinen = {k: v.most_common(1)[0][0] for k, v in yazim.items() if len(k) > 2}

rows, say = [], collections.Counter()
for n, a, l, r, x, y in c.execute(f"select coalesce(n,''),a,coalesce(l,''),coalesce(r,''),x,y from '{adr}' where a is not null and f>=0.5 and coalesce(u,'TR')='TR' order by a, x, y").fetchall():
    m = re.search(rf"^(.*?)[\s.]*\b({MAH})\b", a.replace("İ", "i").replace("I", "ı"), re.I)
    if not m: continue
    parca = re.split(r"[,;:/|()\-–]|\bno\b", m.group(1), flags=re.I)[-1].split()
    # Basta fazladan soz varsa (ilce adi, isyeri) atilarak bilinen bir ad aranir
    ad = next((bilinen[k] for i in range(len(parca)) if len(parca) - i <= 5 and (k := bosluksuz(" ".join(parca[i:]))) in bilinen), None)
    say["bilinen" if ad else "bilinmeyen"] += 1
    if not ad: continue
    rows.append(f"{ad}\t{y:.6f}\t{x:.6f}\t{sade(' '.join((n, a, l, r)))}")
open(out, "w", encoding="utf-8", newline="\n").write("\n".join(rows) + "\n")
print(dict(say), len(rows), "adres")
