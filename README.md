# carHarita

Rockchip PX3 (RK3188, Android 4.4.4) araç multimedyaları için Türkiye odaklı, çevrimdışı çalışan harita uygulaması. Aynı APK güncel Android telefonlarda da çalışır.

**Durum:** geliştiriliyor. Harita, konum takibi, arama, rota, sesli yönlendirme ve otomatik güncelleme yazıldı; emülatörde denendi, araçta henüz denenmedi.

- İnternetsiz arama (adres, sokak, yer; Türkçe karakter yazmak gerekmez)
- İnternetsiz rota: seçenekler, ücretli yollardan kaçınma, sapınca yeniden hesaplama
- Türkçe sesli yönlendirme, hız sınırı ve sabit radar uyarısı
- Telefondan araca konum gönderme ve kumanda: aynı ağda (ya da hotspot'ta) iki cihaz birbirini bulur, kodla eşleşir, şifreli konuşur
- Harita ve uygulama güncellemeleri [Releases](https://github.com/trxyazilimgit/rkpx3-car-map/releases) üzerinden

Hız sınırı, radar ve ücretli yol bilgisi OpenStreetMap'ten gelir; eksik olabilir. Trafik levhaları esastır.

| Klasör | İçerik |
|---|---|
| `core/` | Rust çekirdek: harita çizimi (OpenGL ES 2.0), arama, rota, yönlendirme |
| `android/` | Android arayüzü |
| `packer/` | OpenStreetMap verisini `turkiye.chm` dosyasına çeviren bilgisayar aracı |
| `build.ps1` | APK derleyici (Windows; Rust 1.81, NDK r25c, build-tools 36.1.0) |

## Lisans ve kaynaklar

- Harita verisi: © [OpenStreetMap katkıcıları](https://www.openstreetmap.org/copyright), ODbL
- Ek yer adları: [Overture Maps Foundation](https://overturemaps.org) (CDLA Permissive 2.0; Foursquare kayıtları Apache 2.0), `tools/yerler.py` ile seçilir
- Ek binalar: Overture Maps üzerinden Microsoft ve Google bina izleri, ODbL (`tools/binalar.py`)
- Roboto ve Material Icons yazı tipleri: Google, Apache 2.0 (`core/assets/LICENSE-Apache-2.0.txt`)
