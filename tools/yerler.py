"""Overture Maps yer verisinden (acik lisans) Turkiye icin guvenilir isimleri secer: yerler.py <cikti.tsv> [onbellek.parquet]
Yalnizca turu ile adi birbirini tutan kayitlar alinir. pip install duckdb"""
import os, re, sys
import duckdb

SURUM = "2026-12-16.0"
out, cache = sys.argv[1], sys.argv[2] if len(sys.argv) > 2 else "tr_yer.parquet"
c = duckdb.connect()
if not os.path.exists(cache):
    c.execute("install httpfs; load httpfs; set s3_region='us-west-2'")
    c.execute(f"""copy (select names.primary n, basic_category k, confidence f, sources[1].dataset d, (bbox.xmin+bbox.xmax)/2 x, (bbox.ymin+bbox.ymax)/2 y
      from read_parquet('s3://overturemaps-us-west-2/release/{SURUM}/theme=places/type=place/*')
      where bbox.xmin between 25.6 and 44.9 and bbox.ymin between 35.8 and 42.2) to '{cache}' (format parquet)""")

# sinif, onem, en dusuk guven, turler, adda gecmesi gereken, gecmemesi gereken (Turkce harfler sadelestirilmis)
KURAL = [
    (18, 88, .75, "hospital", r"hastane|saglik ocagi|aile sagligi", r"hayvan|veteriner|eczane"),
    (19, 58, .75, "pharmacy_and_drug_store", r"eczane", r""),
    (21, 52, .75, "muslim_place_of_worship", r"\bcami|mescid", r""),
    (22, 48, .75, "elementary_school middle_school high_school preschool college_university education place_of_learning specialty_school", r"okul|lise|universite|fakulte", r"surucu|mezun|kurs"),
    (26, 68, .75, "police_station government_office", r"emniyet (mudur|amir)|karakol|polis merkez|jandarma", r""),
    (34, 66, .75, "government_office community_and_government", r"belediyesi|kaymakamlig|valilig|adliye|noter|tapu mud|nufus mud|muhtarlig|vergi dairesi", r"park|cami|tesis|kres|ek hizmet"),
    (35, 40, .75, "park", r"\bpark", r"otopark|konut|kafe|cafe|market|avm|residence|rezidans|site"),
    (17, 88, .85, "gas_station", r".", r"market|oto y|lastik"),
    (32, 44, .75, "food_and_beverage_store convenience_store shopping_mall market", r"market|\bsok\b|a ?101|\bbim\b|migros|carrefour|hakmar|bakkal", r"depo|ofis"),
    (25, 30, .80, "bank_or_credit_union", r"bank", r""),
    (24, 30, .80, "cafe coffee_shop", r".", r"internet"),
    (23, 33, .80, "restaurant casual_eatery fast_food_restaurant", r".", r"dugun"),
    (30, 43, .80, "hotel lodging", r"otel|hotel|pansiyon|ogretmenevi", r""),
    (31, 62, .75, "museum", r"muze|museum", r""),
    (28, 68, .75, "ev_charging_station", r".", r""),
]
sade = str.maketrans("çğıöşüâîûÇĞİIÖŞÜ", "cgiosuaiucgiiosu")
rows, say = [], {}
for n, k, f, x, y in c.execute(f"select n,k,f,x,y from '{cache}' where n is not null and f>=0.75 order by f desc, n, x").fetchall():
    n = re.sub(r"\s+", " ", n).strip(" -|.,")
    if not 3 <= len(n) <= 45 or re.search(r"[^\x20-\x7eçğıöşüâîûÇĞİÖŞÜÂÎÛ’´é]", n) or re.search(r"[|\\@#]|www|http|\d{5}", n): continue
    s = n.translate(sade).lower()
    for sinif, onem, guven, turler, var, yok in KURAL:
        if k in turler.split() and f >= guven and re.search(var, s) and not (yok and re.search(yok, s)):
            if n.isupper() or n.islower():
                n = " ".join(w[:1].replace("i", "İ").upper() + w[1:].replace("I", "ı").replace("İ", "i").lower() for w in n.split(" "))
            rows.append(f"{sinif}\t{onem}\t{y:.6f}\t{x:.6f}\t{n}"); say[sinif] = say.get(sinif, 0) + 1
            break
open(out, "w", encoding="utf-8", newline="\n").write("\n".join(rows) + "\n")
print(len(rows), "yer", dict(sorted(say.items())))
