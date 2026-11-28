<div align="center">

# ☀️ Sunify 3.0

**Saf Rust ile sıfırdan yazılmış, ultra hafif, Apple Music tarzı senkronize şarkı sözlü masaüstü müzik çalar**

Progressive Streaming (~150ms çalma) · Yerel AI Vokal Senkronizasyonu · Yüzen Mini Oynatıcı · Sistem Tepsisi · Discord Rich Presence

[![Rust](https://img.shields.io/badge/Rust-2024%20Edition-orange?style=flat-square&logo=rust&logoColor=white)](https://www.rust-lang.org/)
[![Iced](https://img.shields.io/badge/UI-Iced%200.14%20%2F%20wgpu-60a5fa?style=flat-square)](https://iced.rs/)
[![Rodio](https://img.shields.io/badge/Audio-Rodio%200.23%20%2B%2010--Band%20EQ-22c55e?style=flat-square)](https://github.com/RustAudio/rodio)
[![Earshot AI](https://img.shields.io/badge/AI%20VAD-Earshot%202.0%20(Pure%20Rust)-a78bfa?style=flat-square)](https://github.com/pykeio/earshot)
[![Windows](https://img.shields.io/badge/Platform-Windows%2010%2F11-0078D6?style=flat-square&logo=windows&logoColor=white)](https://github.com/Kadir-72I/Sunify/releases/latest)
[![License: MIT](https://img.shields.io/badge/License-MIT-a78bfa?style=flat-square)](Sunify/LICENSE)

[**⬇️ Son Sürümü İndir (`Sunify-Setup-3.0.0.exe`)**](https://github.com/Kadir-72I/Sunify/releases/latest)

</div>

---

## ⚡ Neden Sunify 3.0 (Saf Rust)?

Electron / Chromium altyapısı tamamen kaldırılarak **Rust + Iced (`wgpu`) + Rodio** üzerine sıfırdan inşa edildi:

- **~7.7 MB Kurulum Paketi / ~18.7 MB Taşınabilir `.exe`** — Chromium yok, Node.js yok, harici DLL yok.
- **Anında Açılış & Sıfır Boşta Yük:** Ana sayfa, Daily Mix'ler ve kapaklar yerel disk önbelleğinden anında yüklenir; pencere alta alındığında veya sistem tepsisine kapatıldığında **ana arayüz render'ı durdurulur (0 GPU)**.
- **~150–250ms'de Şarkı Başlangıcı:** Şarkının tamamının inmesini beklemeden ilk 256 KB geldiği anda çalmaya başlar.

---

## ✨ Öne Çıkan Özellikler

### 🚀 Ultra Hızlı Ses Motoru & Progressive Streaming
- **Progressive Streaming (`ProgressiveStreamReader`):** İlk 256 KB parça geldiği anda oynatma başlar; kalan kısım arka planda **6 paralel Range** bağlantısıyla inip otomatik önbelleğe kaydedilir.
- **Native YouTube InnerTube (`IOS` + `ANDROID_VR`):** `yt-dlp` alt süreci açmadan doğrudan InnerTube API üzerinden çift istemcili akış çözümleme ve `Official Audio` / `- Topic` önceliği.
- **Akış URL Ön-Isıtma & İndirme Paylaşımı:** Playlist ve ana sayfadaki ilk şarkıların akış URL'leri önceden hazırlanır; aynı parça ikinci kez indirilmez.
- **10 Bantlı Ekolayzır + Reverb + Normalizasyon + Hız Kontrolü:** `0.5x – 2.0x` arası hızlarda bozulmayan kaynak-örnek tabanlı zaman saati.

### 🎤 Yapay Zeka Destekli Apple Music Tarzı Şarkı Sözleri
- **10 Kaynaklı Söz Motoru + 2 Aşamalı Akıllı Arama:** Yerel `.lrc`, LRCLIB, Kugou, NetEase (satır LRC & kelime bazlı YRC), Musixmatch, YouTube Altyazı (`timedtext`), LyricsPlus (TTML kelime senkronu), Genius, ŞarkıSözüm ve Lyrics.ovh.
- **Yerel AI Vokal Kilidi (`Earshot` + Mid-Side İzolasyon):** Stereo orta-kanal (`L + R`) vokal baskınlığı ve saf Rust sinir ağı (`earshot`) ile tüm şarkının vokal zarfı analiz edilir; sessizlik/ara müzik maskesi ve **`0.0s` koruması** ile söz gecikmesi şarkı başında kilitlenir.
- **Sped-Up / Slowed / Reverb 2D Senkronu:** Hem gecikme (`offset`) hem gerçek tempo oranı (`tempo_scale`) birlikte algılanır; orijinal şarkının sözleri hızlandırılmış/yavaşlatılmış sürümlerde kusursuz akar.
- **Tek Tıkla Eşitle (Tap-to-Sync) & Topluluk Hafızası:** Üstteki **Eşitle** moduyla veya herhangi bir satıra **sağ tıklayarak** sözü o anki saniyeye kilitleyebilirsin; seçtiğin kaynak ve gecikme kalıcı olarak hatırlanır.
- **Romanizasyon (`RO`) & 8 Dilde Çeviri:** Japonca, Korece, Rusça, Arapça ve Yunanca gibi Latin dışı alfabeler için okunuş satırı + önbellekli çeviri (`TR`, `EN`, `DE`, `FR`, `ES`, `RU`, `JA`, `KO`).
- **Odak / Sinema Modu & Arka Plan Nefesi:** Aktif satırdan uzaklaştıkça derinlik ve opaklık azalır; arka vokal (`bg:` / parantez) ve düet (`v2:`) hizalaması desteklenir.

### 🏠 Akıllı Ana Sayfa, Arama & Kitaplık
- **5 Kişiselleştirilmiş Günlük Mix:**
  1. *En çok dinlediklerin*
  2. *Sana benzer şarkılar* (YouTube Music ML Radyo)
  3. *Bugün en çok dinlenenler* (**Tüm Sunify kullanıcılarının** ortak Supabase dinleme verilerinden)
  4. *Favori sanatçıların*
  5. *Yeni keşifler*
- **Şarkı Bazlı Öneriler:** Mix, remix, sped-up/slowed kirliliği filtrelenmiş temiz öneriler ve içerik doğrulamalı playlist önerileri.
- **Gelişmiş Arama (`Ctrl + K`):** *EN İYİ EŞLEŞEN SONUÇ* kartı, *Tümü · Şarkılar · Sanatçılar · Playlistler* filtreleri, YouTube/Deezer playlist arama ve **Kitaplığa Kaydet**.
- **Spotify & YouTube Playlist İçe Aktarma + Çevrimdışı İndirme:** Parça bazlı gerçek albüm kapakları, animasyonlu toplu indirme/silme ve Spotify tarzı yeşil tik göstergesi.

### 🖥️ Kusursuz Windows Masaüstü Deneyimi
- **Yüzen Mini Oynatıcı:** Uygulamayı alta aldığında, `Alt+Tab` / `Win+D` yaptığında veya başka pencereye geçtiğinde otomatik açılan her zaman üstte kompakt oynatıcı (kapakla geri büyüt, sürükle-taşı, beğen, önceki/oynat/sonraki, ses `−/+`, kapat `×`).
- **Sistem Tepsisi (Tray):** Kapat (`×`) tuşu uygulamayı tamamen kapatmak yerine sistem tepsisine küçültür (`Sunify'ı Göster`, `Oynat/Duraklat`, `Sonraki`, `Önceki`, `Çıkış`).
- **Discord Rich Presence:** Albüm kapağı, süre çubuğu, **"Sunify'da dinliyor"** durumu, `🎵 Sunify'da Dinle` (`sunify://` derin bağlantı) ve `✨ Sunify'ı İndir` butonları.
- **Supabase Bulut Senkronizasyonu:** Çalma listeleri, beğeniler, istatistikler ve kaydedilen playlistleri otomatik yenilenen oturumla buluta yedekleme ve geri çekme.

---

## ⌨️ Klavye Kısayolları & Kontroller

| Kısayol / Etkileşim | İşlev |
| :--- | :--- |
| `Space` | Çal / Duraklat |
| `Ctrl` + `K` | Hızlı Arama (Spotlight) |
| `Esc` | Açık pencere / menü / söz ekranını kapat |
| **Söz satırına Sol Tık** | Şarkıyı o satırın saniyesine sar *(veya `Eşitle` modunda senkronla)* |
| **Söz satırına Sağ Tık** | Şarkıyı anında bu satırla eşitle ve kilitle |
| **Mini Oynatıcı Kapağına Tık** | Ana pencereyi geri getir |

---

## 🗂️ Proje Mimarisi

```text
Sunify/
├── Sunify-Iced/                    # Sunify 3.0 (Saf Rust + Iced 0.14 + wgpu)
│   ├── assets/
│   │   └── sunify.ico              # Uygulama, görev çubuğu, tepsi ve setup ikonu
│   ├── installer/
│   │   └── sunify.iss              # Inno Setup 6 Windows kurulum betiği
│   ├── src/
│   │   ├── main.rs                 # Çoklu pencere daemon, durum yönetimi, sayfa geçişleri
│   │   ├── audio.rs                # Rodio motoru, 10-bant EQ, Earshot AI VAD, ProgressiveStreamReader
│   │   ├── backend.rs              # InnerTube, çoklu söz sağlayıcıları, Supabase RPC, disk önbellekleri
│   │   ├── models.rs               # Veri modelleri, LRC / YRC / TTML ayrıştırıcı
│   │   ├── tray.rs                 # Windows Sistem Tepsisi (tray-icon)
│   │   ├── discord_rpc.rs          # Discord IPC & sunify:// derin bağlantı dinleyicisi
│   │   ├── colors.rs & theme.rs    # Dinamik kapak paleti & Liquid Glass tema
│   │   ├── components/             # ambient_bg, cover, mini_player, player_bar, sidebar, volume_popover
│   │   └── views/                  # home, library, playlist, artist, lyrics, search_modal
│   ├── build.rs                    # Windows kaynak/ikon gömme (windres)
│   └── Cargo.toml
└── Sunify/                         # Eski Electron v2 arşivi
```

---

## 🛠️ Kurulum & Kaynaktan Derleme

### Hazır Kurulum (Önerilen)
1. [Releases](https://github.com/Kadir-72I/Sunify/releases/latest) sayfasından **`Sunify-Setup-3.0.0.exe`** kurulum dosyasını (veya taşınabilir **`Sunify.exe`** dosyasını) indirin.
2. Yönetici izni gerektirmeden tek tıkla kurup çalıştırın.

### Kaynaktan Derleme (Windows)

**Gereksinimler:**
- **Rust** (`rustup`, Edition 2024 uyumlu)
- **MinGW-w64 / WinLibs (`gcc` & `windres`)**
- **Inno Setup 6** *(isteğe bağlı, yalnızca kurulum paketi üretmek için)*

```powershell
cd Sunify-Iced

# Birim testlerini çalıştır
cargo test

# Tam optimize edilmiş Release .exe oluştur (target/release/sunify.exe)
cargo build --release

# Windows Setup kurulum paketini oluştur (dist/Sunify-Setup-3.0.0.exe)
iscc installer\sunify.iss
```

---

<div align="center">
  <sub>MIT Lisansı ile geliştirilmiştir · <a href="https://github.com/Kadir-72I/Sunify/releases/latest">Sunify 3.0 İndir</a></sub>
</div>
