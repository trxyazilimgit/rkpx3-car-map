"""Navigasyon seslerini ElevenLabs ile uretir. Anahtar yalnizca ELEVENLABS_API_KEY ortam degiskeninden okunur.
Kullanim: python tools/ses_uret.py <cikti klasoru>   (var olan dosyalar atlanir)"""
import concurrent.futures as cf, json, os, sys, time, urllib.error, urllib.request

VOICE, MODEL = "mBUB5zYuPwfVE6DTcEjf", "eleven_multilingual_v2"
P = {}  # ad: (metin, onceki, sonraki)
def add(k, t, before="", after=""): P[k] = (t, before, after)

for n, w in {50: "Elli", 100: "Yüz", 150: "Yüz elli", 200: "İki yüz", 250: "İki yüz elli", 300: "Üç yüz", 400: "Dört yüz", 500: "Beş yüz",
             600: "Altı yüz", 700: "Yedi yüz", 800: "Sekiz yüz", 900: "Dokuz yüz"}.items(): add(f"d_{n}", f"{w} metre sonra,", "", "sağa dönün.")
KM = {1: "Bir", 2: "İki", 3: "Üç", 4: "Dört", 5: "Beş", 6: "Altı", 7: "Yedi", 8: "Sekiz", 9: "Dokuz", 10: "On", 15: "On beş", 20: "Yirmi"}
for n, w in KM.items(): add(f"d_{n*1000}", f"{w} kilometre sonra,", "", "sağa dönün.")
add("d_1500", "Bir buçuk kilometre sonra,", "", "sağa dönün.")
for n, w in {**KM, 30: "Otuz", 50: "Elli", 100: "Yüz"}.items(): add(f"f_{n}", f"{w} kilometre boyunca bu yolda devam edin.")

M = {"sag": "sağa dönün", "sol": "sola dönün", "hafif_sag": "hafif sağa dönün", "hafif_sol": "hafif sola dönün", "keskin_sag": "keskin sağa dönün",
     "keskin_sol": "keskin sola dönün", "u": "U dönüşü yapın", "sagda_kal": "sağda kalın", "solda_kal": "solda kalın", "duz": "düz devam edin",
     "cikis": "sağdaki çıkıştan çıkın", "cikis_sol": "soldaki çıkıştan çıkın", "katil": "ana yola katılın", "otoyol": "otoyola girin", "feribot": "feribota binin"}
ORD = ["birinci", "ikinci", "üçüncü", "dördüncü", "beşinci", "altıncı", "yedinci", "sekizinci"]
for i, o in enumerate(ORD, 1): M[f"donel_{i}"] = f"dönel kavşakta {o} çıkıştan çıkın"
for k, t in M.items():
    add(f"m_{k}", f"{t}.", "Üç yüz metre sonra,")
    add(f"s_{k}", f"Şimdi {t}.")
    add(f"a_{k}", f"Ardından {t}.", "Sağa dönün.")
add("m_hedef", "hedefinize ulaşacaksınız.", "Üç yüz metre sonra,")

for k, t in {"hedef": "Hedefinize ulaştınız.", "hedef_sag": "Hedefinize ulaştınız. Hedefiniz sağ tarafta.", "hedef_sol": "Hedefinize ulaştınız. Hedefiniz sol tarafta.",
    "basla": "Rota hazır. İyi yolculuklar.", "yeniden": "Rota yeniden hesaplanıyor.", "rota_yok": "Bu hedefe uygun bir rota bulunamadı.",
    "gps_yok": "GPS sinyali kayboldu.", "gps_var": "GPS sinyali geri geldi.", "u_mumkun": "Mümkün olduğunda U dönüşü yapın.",
    "hiz_asildi": "Hız sınırını aştınız.", "radar": "Dikkat, ileride hız kamerası var.", "radar_isik": "Dikkat, ileride kırmızı ışık kamerası var.",
    "ort_basla": "Ortalama hız kontrol bölgesine giriyorsunuz.", "ort_bitti": "Ortalama hız kontrol bölgesi sona erdi.", "ucretli": "İleride ücretli yol var.",
    "ucretli_gise": "İleride gişe var.", "tunel": "İleride tünel var.", "kasis": "Dikkat, ileride kasis var.", "okul": "Dikkat, okul bölgesi.",
    "gecit": "Dikkat, ileride hemzemin geçit var.", "guncelleme": "Yeni bir güncelleme hazır.", "harita_hazir": "Harita indirildi, kullanıma hazır.",
    "ses_acik": "Sesli yönlendirme açık."}.items(): add(f"x_{k}", t)
for n, w in {20: "yirmi", 30: "otuz", 40: "kırk", 50: "elli", 60: "altmış", 70: "yetmiş", 80: "seksen", 82: "seksen iki", 90: "doksan", 100: "yüz",
             110: "yüz on", 120: "yüz yirmi", 130: "yüz otuz", 140: "yüz kırk"}.items(): add(f"h_{n}", f"Hız sınırı {w}.")

def make(k):
    path = os.path.join(sys.argv[1], k + ".mp3")
    if os.path.exists(path): return None
    text, before, after = P[k]
    body = {"text": text, "model_id": MODEL, "seed": 7, "voice_settings": {"stability": 0.65, "similarity_boost": 0.8, "style": 0.0, "use_speaker_boost": True}}
    if before: body["previous_text"] = before
    if after: body["next_text"] = after
    req = urllib.request.Request(f"https://api.elevenlabs.io/v1/text-to-speech/{VOICE}?output_format=mp3_44100_128", json.dumps(body).encode(),
                                 {"xi-api-key": os.environ["ELEVENLABS_API_KEY"], "Content-Type": "application/json"})
    for n in range(4):
        try:
            with urllib.request.urlopen(req, timeout=40) as r: data = r.read()
            with open(path + ".tmp", "wb") as f: f.write(data)
            os.replace(path + ".tmp", path)
            return None
        except urllib.error.HTTPError as e:
            msg = e.read().decode("utf-8", "replace")[:200]
            if e.code != 429 and e.code < 500: return f"{k}: {e.code} {msg}"
        except OSError as e: msg = str(e)
        time.sleep(1.5 * (n + 1))
    return f"{k}: {msg}"

if __name__ == "__main__":
    sys.stdout.reconfigure(encoding="utf-8")
    os.makedirs(sys.argv[1], exist_ok=True)
    print(len(P), "cumle,", sum(len(v[0]) for v in P.values()), "karakter")
    with cf.ThreadPoolExecutor(3) as ex: bad = [r for r in ex.map(make, P) if r]
    print("eksik:", len(bad)); print("\n".join(bad[:5]))
