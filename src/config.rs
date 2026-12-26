use crate::lang;
use serde::Deserialize;
use std::path::PathBuf;
use std::time::SystemTime;

/// Türkçe adlar ilk sürümlerin ayar dosyaları içindir.
#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    #[serde(alias = "dil")]
    pub language: String,
    #[serde(alias = "tema")]
    pub theme: String,
    #[serde(alias = "yazi_tipi")]
    pub font: String,
    #[serde(alias = "yazi_boyutu")]
    pub font_size: f32,
    #[serde(alias = "satir_araligi")]
    pub line_height: f32,
    #[serde(alias = "imlec")]
    pub cursor: String,
    #[serde(alias = "kabuk")]
    pub shell: String,
    #[serde(alias = "baslangic_klasoru")]
    pub start_folder: String,
    #[serde(alias = "gecmis_satir")]
    pub scrollback_lines: usize,
    #[serde(alias = "hazir_sekme")]
    pub spare_tab: bool,
    #[serde(alias = "komut_bloklari")]
    pub command_blocks: bool,
    #[serde(alias = "yapistirma_onayi")]
    pub confirm_paste: bool,
    #[serde(alias = "kapatma_onayi")]
    pub confirm_close: bool,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            language: "auto".into(),
            theme: "iznik".into(),
            font: "JetBrains Mono".into(),
            font_size: 14.0,
            line_height: 1.0,
            cursor: "bar".into(),
            shell: "powershell".into(),
            start_folder: String::new(),
            scrollback_lines: 10_000,
            spare_tab: true,
            command_blocks: true,
            confirm_paste: true,
            confirm_close: true,
        }
    }
}

const TEMPLATE_EN: &str = r#"# Tez settings. Saved changes apply when you return to the Tez window.

# auto (follow Windows), en, tr
language = "auto"

# iznik, night, classic, day
theme = "iznik"

font = "JetBrains Mono"
font_size = 14
# 1.0 is the tightest. Keep it so box-drawing lines join up.
line_height = 1.0

# bar, block, underline
cursor = "bar"

# powershell, pwsh (PowerShell 7), cmd, wsl, gitbash
# or the full path of a program: 'C:\tools\nu.exe'
shell = "powershell"

# Leave empty to open your user folder.
start_folder = ''

scrollback_lines = 10000

# Keeps a shell ready in the background so new tabs open without waiting.
# Turning it off saves the memory of one PowerShell.
spare_tab = true

# Makes each command a block: copy or fold its output, run it again.
# Works in PowerShell and CMD. Applies to newly opened tabs.
command_blocks = true

# Asks before pasting several lines; each could run as its own command.
confirm_paste = true

# Asks before closing a pane, tab or window with a running command.
confirm_close = true
"#;

const TEMPLATE_TR: &str = r#"# Tez ayarları. Kaydedip Tez penceresine dönünce uygulanır.

# auto (Windows'un dili), en, tr
language = "auto"

# iznik, night (Gece), classic (Klasik PowerShell), day (Gündüz)
theme = "iznik"

font = "JetBrains Mono"
font_size = 14
# 1.0 en sıkı hali. Kutu çizgileri birleşsin diye 1.0 önerilir.
line_height = 1.0

# İmleç: bar (çubuk), block (blok), underline (alt çizgi)
cursor = "bar"

# Kabuk: powershell, pwsh (PowerShell 7), cmd, wsl, gitbash
# ya da bir programın tam yolu: 'C:\araclar\nu.exe'
shell = "powershell"

# Başlangıç klasörü. Boş bırakırsan kullanıcı klasörün açılır.
start_folder = ''

# Geçmişte tutulan satır sayısı.
scrollback_lines = 10000

# Arka planda bir kabuk hazır tutar, yeni sekme beklemeden açılır.
# Kapatırsan bir PowerShell'lik bellek kazanırsın.
spare_tab = true

# Her komutu ayrı bir blok yapar: çıktısı kopyalanır, katlanır, komut tekrar çalıştırılır.
# PowerShell ve CMD'de çalışır. Yeni açılan sekmelerde geçerli olur.
command_blocks = true

# Birden çok satır yapıştırırken sorar; her satır ayrı komut olarak çalışabilir.
confirm_paste = true

# Çalışan komut varken paneli, sekmeyi ya da pencereyi kapatırken sorar.
confirm_close = true
"#;

/// Tez'in ayar klasörü.
pub fn folder() -> PathBuf {
    let base = if cfg!(windows) {
        std::env::var_os("APPDATA").map(PathBuf::from)
    } else {
        std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .or_else(|| std::env::home_dir().map(|h| h.join(".config")))
    };
    base.unwrap_or_else(std::env::temp_dir).join("Tez")
}

/// Ayar dosyası. İlk sürümlerden kalan ayarlar.toml varsa o kullanılır.
pub fn path() -> PathBuf {
    let (new, old) = (folder().join("settings.toml"), folder().join("ayarlar.toml"));
    if !new.exists() && old.exists() { old } else { new }
}

pub fn modified() -> Option<SystemTime> {
    std::fs::metadata(path()).ok()?.modified().ok()
}

impl Config {
    pub fn parse(text: &str) -> Result<Self, String> {
        // Not Defteri dosyanın başına BOM koyabiliyor.
        let mut c: Config = toml::from_str(text.trim_start_matches('\u{feff}'))
            .map_err(|e| e.message().to_string())?;
        c.font_size = c.font_size.clamp(6.0, 72.0);
        c.line_height = c.line_height.clamp(0.8, 2.0);
        c.scrollback_lines = c.scrollback_lines.min(1_000_000);
        Ok(c)
    }

    /// Dosya yoksa varsayılanlar gelir; dosya bozuksa sebebi de döner.
    pub fn load() -> (Self, Option<String>) {
        match std::fs::read_to_string(path()) {
            Ok(text) => match Self::parse(&text) {
                Ok(c) => (c, None),
                Err(e) => (Self::default(), Some(e)),
            },
            Err(_) => (Self::default(), None),
        }
    }
}

/// Ayar dosyasını yoksa oluşturur, yolunu döner.
pub fn ensure_file() -> std::io::Result<PathBuf> {
    let p = path();
    if !p.exists() {
        if let Some(dir) = p.parent() {
            std::fs::create_dir_all(dir)?;
        }
        std::fs::write(&p, lang::t(TEMPLATE_TR, TEMPLATE_EN))?;
    }
    Ok(p)
}

/// Metindeki `ad = ...` satırını değiştirir, geri kalanına ve notlara dokunmaz.
/// Satır yoksa başa ekler. `names` içindeki ilk ad yenisi, diğerleri eskileridir.
fn with_value(text: &str, names: &[&str], value: &str) -> String {
    let name_of = |l: &str| {
        let l = l.trim_start();
        names.iter().copied().find(|n| l.strip_prefix(n).is_some_and(|r| r.trim_start().starts_with('=')))
    };
    let mut found = false;
    let mut out = String::new();
    for l in text.lines() {
        match name_of(l) {
            Some(n) => {
                found = true;
                out += &format!("{n} = \"{value}\"");
            }
            None => out += l,
        }
        out.push('\n');
    }
    if found { out } else { format!("{} = \"{value}\"\n{out}", names[0]) }
}

fn save(names: &[&str], value: &str) -> std::io::Result<()> {
    let p = ensure_file()?;
    let text = std::fs::read_to_string(&p)?;
    std::fs::write(p, with_value(text.trim_start_matches('\u{feff}'), names, value))
}

/// Menüden seçilenler bir dahaki açılışta da gelsin.
pub fn save_theme(id: &str) -> std::io::Result<()> {
    save(&["theme", "tema"], id)
}

pub fn save_language(id: &str) -> std::io::Result<()> {
    save(&["language", "dil"], id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sablonlar_varsayilanlarla_ayni() {
        assert_eq!(Config::parse(TEMPLATE_TR).unwrap(), Config::default());
        assert_eq!(Config::parse(TEMPLATE_EN).unwrap(), Config::default());
    }

    #[test]
    fn eski_turkce_dosya_calisir() {
        let c = Config::parse("\u{feff}tema = \"gece\"\nyazi_boyutu = 16\nimlec = \"blok\"\nkomut_bloklari = false").unwrap();
        assert_eq!((c.theme.as_str(), c.font_size, c.cursor.as_str(), c.command_blocks), ("gece", 16.0, "blok", false));
        assert_eq!(c.scrollback_lines, 10_000);
    }

    #[test]
    fn kayit_dosyanin_gerisine_dokunmaz() {
        let t = with_value(TEMPLATE_EN, &["theme", "tema"], "night");
        assert_eq!(Config::parse(&t).unwrap().theme, "night");
        assert_eq!(t.lines().count(), TEMPLATE_EN.lines().count());
        assert!(t.contains("# iznik, night, classic, day"));
        assert_eq!(with_value("tema = \"iznik\"\n", &["theme", "tema"], "day"), "tema = \"day\"\n");
        assert_eq!(with_value("shell = \"cmd\"\n", &["theme"], "day"), "theme = \"day\"\nshell = \"cmd\"\n");
    }

    #[test]
    fn yanlis_anahtar_ve_uc_degerler() {
        assert!(Config::parse("themee = \"night\"").is_err());
        assert_eq!(Config::parse("font_size = 500").unwrap().font_size, 72.0);
    }
}
