<p align="center"><img src="docs/logo.svg" width="120" alt="Tez logosu"></p>

<h1 align="center">Tez</h1>

<p align="center">Windows için hızlı bir terminal. İçinde bildiğin PowerShell, dışında bambaşka bir pencere.</p>

<p align="center"><a href="README.md">English</a> · Türkçe</p>

<p align="center">
  <a href="https://github.com/1Eymen-Baki1/tez-terminal/actions/workflows/build.yml"><img src="https://github.com/1Eymen-Baki1/tez-terminal/actions/workflows/build.yml/badge.svg" alt="Derleme"></a>
  <img src="https://img.shields.io/badge/Windows-10%20%7C%2011-35BDB7" alt="Windows 10, 11">
  <img src="https://img.shields.io/badge/Lisans-MIT-F0654A" alt="Lisans: MIT">
</p>

![Tez: komut blokları ve bölünmüş paneller](docs/tr/screenshot.png)

Tez, bilgisayarındaki gerçek PowerShell'i, CMD'yi ya da WSL'i çalıştırır. Komutların, profilin ve modüllerin aynı kalır; pencereyi, çizimi ve arayüzü Tez üstlenir. Rust ve [GPUI](https://github.com/zed-industries/gpui) ile yazıldı, ekranı ekran kartı çizer.

> Erken sürüm. Günlük kullanıma uygun ama hata çıkabilir. Bulduğunu [bildir](../../issues).

## Neler var

- **Komut blokları.** Her komut çıktısıyla birlikte ayrı bir bloktur: çıktısını kopyala, katla, komutu tekrar çalıştır. Hata veren blok kırmızı olur, uzun sürenin süresi yazar. PowerShell için yapıldı. CMD desteği deneysel, orada hata ve süre görünmez.
- **Bölünmüş paneller.** Yeni panel aynı klasörde açılır.
- **Geçmişte arama.** Katlanmış çıktının içini de arar.
- **Güvenli yapıştırma.** Çok satırlı metni çalıştırmadan önce gösterir ve sorar. Çalışan iş varken kapatırken de sorar.
- **Dört tema** ve düz metin bir ayar dosyası.
- **Türkçe ve İngilizce arayüz.** Windows'un dilini izler, menüden değişir.

![Tez'de çıktı katlama, panel bölme ve arama](docs/demo.gif)

![Temalar: İznik, Gece, Klasik PowerShell, Gündüz](docs/tr/themes.png)

<sub>Görüntüler test ortamında, Linux derlemesiyle alındı.</sub>

## Hız

Bir Windows bilgisayarda, klasik PowerShell penceresiyle ölçüldü. Her test 6 kez çalıştı, ilk tur sayılmadı, tabloda ortanca var.

| Test | PowerShell | Tez |
|---|---|---|
| 20.000 satır düz yazı | 426 ms | **168 ms** |
| 20.000 satır renkli yazı | 1374 ms | **266 ms** |
| 5.000 satırı tek tek yazma | 161 ms | **114 ms** |

Bu, çıktının ekrana basılma hızıdır. Komutların kendi hesaplama süresi iki tarafta da aynıdır. Kendi bilgisayarında ölçmek için [`tools/compare.ps1`](tools/compare.ps1) içeriğini iki pencereye de yapıştır.

## Kurulum

1. [Son sürümden](../../releases/latest) `Tez-windows-x64.zip` dosyasını indir, bir klasöre çıkar.
2. `tez.exe`'yi aç. `conpty.dll` ve `OpenConsole.exe` yanında kalsın; bunlar Microsoft'un hızlı konsol katmanı.

Windows 10 1809 ve üstü, 64 bit gerekir. Program henüz imzalı değil, bu yüzden Windows ilk açılışta uyarabilir. İstersen aşağıdaki gibi kaynaktan kendin derle.

## Kısayollar

Bu liste Tez'in içinde de var: `Ctrl+Shift+K`.

**Sekmeler**

| Tuş | İş |
|---|---|
| Ctrl+Shift+T | Yeni sekme açar |
| Ctrl+Shift+W | Paneli kapatır; son panelse sekmeyi kapatır |
| Ctrl+Tab | Sonraki sekmeye geçer |
| Ctrl+Shift+Tab | Önceki sekmeye geçer |
| Ctrl+Alt+1 … 9 | O sıradaki sekmeye gider |

**Paneller**

| Tuş | İş |
|---|---|
| Ctrl+Shift+D | Sağa yeni panel açar |
| Ctrl+Shift+E | Alta yeni panel açar |
| Alt+Ok tuşları | Yandaki panele geçer |
| Alt+Shift+Ok tuşları | Aradaki çizgiyi kaydırıp paneli büyütür, küçültür |

**Komut blokları**

| Tuş | İş |
|---|---|
| Ctrl+Shift+Yukarı / Ctrl+Shift+Aşağı | Önceki / sonraki komuta gider ve onu seçer |
| Ctrl+Shift+O | Seçili (yoksa son) komutun çıktısını kopyalar |
| Ctrl+Shift+R | Seçili (yoksa son) komutu tekrar çalıştırır |
| Ctrl+Shift+G | Seçili (yoksa son) komutun çıktısını katlar, açar |
| Fareyi üstüne getir | Bloğun düğmelerini ve süresini gösterir |

**Kopyala, yapıştır, yaz**

| Tuş | İş |
|---|---|
| Ctrl+C | Seçili yazıyı kopyalar; seçim yoksa çalışan komutu durdurur |
| Ctrl+V | Yapıştırır |
| Shift+Enter | Komutu çalıştırmadan alt satıra geçer (PowerShell) |
| Sağ tık | Seçim varsa kopyalar, yoksa yapıştırır |
| Çift tık / Üç tık | Kelimeyi / satırı seçer |
| Alt+Sürükle | Dikdörtgen blok seçer |
| Shift+Sürükle | Fareyi kullanan programlarda da yazı seçer |

**Arama ve geçmiş**

| Tuş | İş |
|---|---|
| Ctrl+Shift+F | Eski çıktılarda arama kutusunu açar |
| Enter | Aramada bir önceki (daha eski) sonuca gider |
| Shift+Enter | Aramada daha yeni sonuca gider |
| Esc | Arama kutusunu kapatır |
| Shift+PageUp / Shift+PageDown | Geçmişte bir ekran yukarı / aşağı kayar |
| Ctrl+Shift+Home / Ctrl+Shift+End | Geçmişin en başına / en sonuna gider |

**Görünüm ve ayarlar**

| Tuş | İş |
|---|---|
| Ctrl++ / Ctrl+- | Yazıyı büyütür / küçültür |
| Ctrl+0 | Yazıyı ayardaki boyuta döndürür |
| Ctrl+, | Ayar dosyasını açar |
| Ctrl+Shift+K | Bu listeyi açar, kapatır |
| Ctrl+Shift+L | Açılış ve tuş hızını başlıkta gösterir |

## Ayarlar

`Ctrl+,` ile `%APPDATA%\Tez\settings.toml` dosyası açılır, içinde her ayarın açıklaması var. Kaydedip Tez'e dönünce uygulanır.

Komut blokları için Tez, PowerShell'i açarken [`assets/powershell.ps1`](assets/powershell.ps1) içindeki küçük betiği yükler. Profil dosyana dokunmaz. İstemezsen `command_blocks = false` yap.

Tez hiçbir veri toplamaz ve internete bağlanmaz. Beklenmedik bir hatayla kapanırsa sebebini `%APPDATA%\Tez\error.txt` dosyasına yazar.

## Kaynaktan derleme

[Rust'ı](https://rustup.rs) kur; kurulum Visual Studio C++ araçlarını ve Windows SDK'yı da ister. Sonra:

```powershell
rustup update stable
cargo build --release
```

Çıktı `target\release` klasöründe oluşur.

| Dosya | İş |
|---|---|
| `src/session.rs` | Kabuk oturumu (ConPTY) |
| `src/grid.rs` | Karakter ızgarasının çizimi ve glif önbelleği |
| `src/term_view.rs` | Klavye, fare, seçim, blok düğmeleri |
| `src/workspace.rs` | Sekmeler, paneller, menü |
| `src/blocks.rs`, `vendor/alacritty_terminal/src/shell.rs` | Komut blokları |
| `src/lang.rs` | Arayüz dili |
| `src/theme.rs` | Temalar; yenisini eklemek için listeye bir kayıt ekle |

## Henüz yok

WSL ve Git Bash'te komut blokları, tıklanabilir bağlantılar, kapanınca sekmeleri hatırlama ve yazı tipi birleşimleri (`=>` gibi).

## Lisans

[MIT](LICENSE). Kullanılan kütüphanelerin lisansları [`THIRD-PARTY-LICENSES.txt`](THIRD-PARTY-LICENSES.txt) dosyasında. Terminal çekirdeği [Alacritty](https://github.com/alacritty/alacritty)'nin `alacritty_terminal` kütüphanesinin değiştirilmiş bir kopyasıdır (Apache-2.0).

