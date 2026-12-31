# carHarita

Rockchip PX3 (RK3188, Android 4.4.4) araç multimedyaları için Türkiye odaklı, çevrimdışı çalışan harita uygulaması. Aynı APK güncel Android telefonlarda da çalışır.

**Durum:** geliştiriliyor. Harita çizimi, konum takibi ve indirme/güncelleme altyapısı yazıldı; arama, rota ve sesli yönlendirme sırada. Araçta henüz denenmedi.

| Klasör | İçerik |
|---|---|
| `core/` | Rust çekirdek: harita çizimi (OpenGL ES 2.0), kamera, etiketler |
| `android/` | Android arayüzü |
| `packer/` | OpenStreetMap verisini `turkiye.chm` dosyasına çeviren bilgisayar aracı |
| `build.ps1` | APK derleyici (Windows; Rust 1.81, NDK r25c, build-tools 36.1.0) |

## Lisans ve kaynaklar

- Harita verisi: © [OpenStreetMap katkıcıları](https://www.openstreetmap.org/copyright), ODbL
- Roboto ve Material Icons yazı tipleri: Google, Apache 2.0 (`core/assets/LICENSE-Apache-2.0.txt`)
