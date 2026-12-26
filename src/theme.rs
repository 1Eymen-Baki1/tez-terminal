use alacritty_terminal::term::color::Colors;
use alacritty_terminal::vte::ansi::{Color, NamedColor, Rgb};
use gpui::{Hsla, rgb};

/// Bir temanın bütün renkleri. Değerler 0xRRGGBB.
#[derive(Clone, Copy)]
pub struct Theme {
    pub id: &'static str,
    /// Adı: Türkçe, İngilizce.
    pub label: (&'static str, &'static str),
    pub bg: u32,
    pub fg: u32,
    pub cursor: u32,
    pub selection: u32,
    /// Başlık çubuğu, terminal zemininden bir ton ayrı durur.
    pub chrome: u32,
    pub hover: u32,
    pub line: u32,
    pub muted: u32,
    pub accent: u32,
    pub ansi: [u32; 16],
}

pub const THEMES: [Theme; 4] = [
    // İznik çinisinin renkleri: kobalt zemin, turkuaz, mercan kırmızısı, krem.
    Theme {
        id: "iznik",
        label: ("İznik", "İznik"),
        bg: 0x101A30,
        fg: 0xE6E2D3,
        cursor: 0xF0654A,
        selection: 0x2C4573,
        chrome: 0x0A1224,
        hover: 0x1B2947,
        line: 0x22304F,
        muted: 0x93A0BC,
        accent: 0x35BDB7,
        ansi: [
            0x26345A, 0xF0654A, 0x5FB98A, 0xE3B95B, 0x6A9BF4, 0xB889D9, 0x35BDB7, 0xCFCBBE,
            0x7584A6, 0xFF8A70, 0x82D6A8, 0xF5D283, 0x92B7FF, 0xD2A8EE, 0x66D9D2, 0xFBF7EA,
        ],
    },
    Theme {
        id: "night",
        label: ("Gece", "Night"),
        bg: 0x17181A,
        fg: 0xDCDCD8,
        cursor: 0xDCDCD8,
        selection: 0x3A3D44,
        chrome: 0x0F1011,
        hover: 0x26282C,
        line: 0x2B2D31,
        muted: 0x96989E,
        accent: 0x8FB4D9,
        ansi: [
            0x2B2D31, 0xE0726C, 0x8DB572, 0xD9B266, 0x78A5D8, 0xB792C9, 0x6FB5B0, 0xC8C8C4,
            0x7C7F87, 0xF08F89, 0xA9CF8F, 0xEBCB87, 0x9BC0EC, 0xCFAEDF, 0x90CFCA, 0xF4F4F0,
        ],
    },
    // Eski PowerShell penceresinin mavisi.
    Theme {
        id: "classic",
        label: ("Klasik PowerShell", "Classic PowerShell"),
        bg: 0x012456,
        fg: 0xEEEDF0,
        cursor: 0xFEFEFE,
        selection: 0x2A5CA8,
        chrome: 0x001A40,
        hover: 0x0B3672,
        line: 0x10386F,
        muted: 0x9FB4D3,
        accent: 0xF9F1A5,
        ansi: [
            0x0C0C0C, 0xF0606B, 0x3CC43A, 0xD9AE1E, 0x5C8DF6, 0xC76BD6, 0x3A96DD, 0xCCCCCC,
            0x8A9BB8, 0xFF7B86, 0x4FE04A, 0xF9F1A5, 0x7FA9FF, 0xE08BEA, 0x61D6D6, 0xF2F2F2,
        ],
    },
    Theme {
        id: "day",
        label: ("Gündüz", "Day"),
        bg: 0xFAFBFC,
        fg: 0x1F2733,
        cursor: 0xC8402A,
        selection: 0xC7DCF5,
        chrome: 0xE7EBF0,
        hover: 0xD8DEE6,
        line: 0xD0D7E0,
        muted: 0x586475,
        accent: 0x0F7D78,
        ansi: [
            0x1F2733, 0xB93420, 0x2F7A4D, 0x8A5F00, 0x2459BF, 0x8240A8, 0x0F7D78, 0x5E6A7A,
            0x6B7686, 0xCB452F, 0x37895A, 0x966A08, 0x3569D3, 0x9452BA, 0x188985, 0x39424F,
        ],
    },
];

pub fn by_id(id: &str) -> Option<usize> {
    // İlk sürümlerin Türkçe adları.
    let id = match id {
        "gece" => "night",
        "klasik" => "classic",
        "gunduz" => "day",
        id => id,
    };
    THEMES.iter().position(|t| t.id.eq_ignore_ascii_case(id))
}

pub fn hsla(c: u32) -> Hsla {
    rgb(c).into()
}

fn pack(c: Rgb) -> u32 {
    (c.r as u32) << 16 | (c.g as u32) << 8 | c.b as u32
}

pub fn unpack(c: u32) -> Rgb {
    Rgb { r: (c >> 16) as u8, g: (c >> 8) as u8, b: c as u8 }
}

/// İki rengi karıştırır; `t` = 0 ise `a`, 1 ise `b`.
pub fn mix(a: u32, b: u32, t: f32) -> u32 {
    let ch = |s: u32| {
        let (x, y) = ((a >> s & 0xFF) as f32, (b >> s & 0xFF) as f32);
        ((x + (y - x) * t).round() as u32) << s
    };
    ch(16) | ch(8) | ch(0)
}

impl Theme {
    /// 0-255 arası palet rengi (16 temel + 216'lık küp + 24 gri).
    pub fn indexed(&self, i: u8) -> u32 {
        match i {
            0..=15 => self.ansi[i as usize],
            16..=231 => {
                let i = i as u32 - 16;
                let level = |v: u32| if v == 0 { 0 } else { v * 40 + 55 };
                level(i / 36) << 16 | level(i / 6 % 6) << 8 | level(i % 6)
            }
            232..=255 => {
                let v = (i as u32 - 232) * 10 + 8;
                v << 16 | v << 8 | v
            }
        }
    }

    pub fn named(&self, n: NamedColor) -> u32 {
        use NamedColor::*;
        match n {
            Foreground | BrightForeground => self.fg,
            Background => self.bg,
            Cursor => self.cursor,
            DimForeground => mix(self.fg, self.bg, 0.35),
            n if (n as usize) < 16 => self.ansi[n as usize],
            // DimBlack..DimWhite, normal sekiz rengin soluk hali.
            n => mix(self.ansi[(n as usize - DimBlack as usize).min(7)], self.bg, 0.35),
        }
    }

    /// Hücre rengini çözer. Programın çalışırken değiştirdiği palet (`over`) önceliklidir.
    pub fn resolve(&self, c: Color, over: &Colors, bold: bool) -> u32 {
        match c {
            Color::Spec(rgb) => pack(rgb),
            Color::Indexed(i) => {
                let i = if bold && i < 8 { i + 8 } else { i };
                over[i as usize].map(pack).unwrap_or_else(|| self.indexed(i))
            }
            Color::Named(n) => {
                let n = if bold { n.to_bright() } else { n };
                over[n].map(pack).unwrap_or_else(|| self.named(n))
            }
        }
    }

    /// Programların renk sorgusuna (OSC 4/10/11/12) verilecek cevap.
    pub fn query(&self, index: usize) -> u32 {
        match index {
            0..=255 => self.indexed(index as u8),
            i if i == NamedColor::Background as usize => self.bg,
            i if i == NamedColor::Cursor as usize => self.cursor,
            _ => self.fg,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn palet_kupu_standart_degerleri_verir() {
        let t = &THEMES[0];
        assert_eq!(t.indexed(16), 0x000000);
        assert_eq!(t.indexed(196), 0xFF0000);
        assert_eq!(t.indexed(231), 0xFFFFFF);
        assert_eq!(t.indexed(232), 0x080808);
        assert_eq!(t.indexed(255), 0xEEEEEE);
    }

    fn luminance(c: u32) -> f64 {
        let ch = |s: u32| {
            let v = (c >> s & 0xFF) as f64 / 255.0;
            if v <= 0.03928 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
        };
        0.2126 * ch(16) + 0.7152 * ch(8) + 0.0722 * ch(0)
    }

    fn contrast(a: u32, b: u32) -> f64 {
        let (a, b) = (luminance(a), luminance(b));
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }

    /// Siyah (0) zemin gibi kullanıldığı için dışarıda; gerisi her temada okunmalı.
    #[test]
    fn yazi_renkleri_zeminde_okunur() {
        for t in &THEMES {
            assert!(contrast(t.fg, t.bg) >= 7.0, "{} ana yazı", t.id);
            assert!(contrast(t.muted, t.chrome) >= 4.5, "{} soluk yazı", t.id);
            for (i, c) in t.ansi.iter().enumerate().skip(1) {
                let k = contrast(*c, t.bg);
                assert!(k >= 4.0, "{} renk {i}: {k:.2}", t.id);
            }
        }
    }
}
