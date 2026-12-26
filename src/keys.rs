use alacritty_terminal::term::TermMode;
use gpui::Keystroke;

/// Basılan tuşu kabuğun beklediği bayt dizisine çevirir.
/// `None` dönerse tuş düz yazıdır ve yazı girişi yolundan gider.
pub fn encode(ks: &Keystroke, mode: TermMode) -> Option<Vec<u8>> {
    let m = &ks.modifiers;
    if m.platform {
        return None;
    }
    let code = 1 + m.shift as u8 + (m.alt as u8) * 2 + (m.control as u8) * 4;
    let plain = code == 1;

    let letter = |c: char| {
        if plain && mode.contains(TermMode::APP_CURSOR) {
            format!("\x1bO{c}")
        } else if plain {
            format!("\x1b[{c}")
        } else {
            format!("\x1b[1;{code}{c}")
        }
    };
    let tilde = |n: u8| if plain { format!("\x1b[{n}~") } else { format!("\x1b[{n};{code}~") };
    let ss3 = |c: char| if plain { format!("\x1bO{c}") } else { format!("\x1b[1;{code}{c}") };
    let esc = |s: &str| if m.alt { format!("\x1b{s}") } else { s.to_string() };

    let seq = match ks.key.as_str() {
        "up" => letter('A'),
        "down" => letter('B'),
        "right" => letter('C'),
        "left" => letter('D'),
        "home" => letter('H'),
        "end" => letter('F'),
        "insert" => tilde(2),
        "delete" => tilde(3),
        "pageup" => tilde(5),
        "pagedown" => tilde(6),
        "f1" => ss3('P'),
        "f2" => ss3('Q'),
        "f3" => ss3('R'),
        "f4" => ss3('S'),
        "f5" => tilde(15),
        "f6" => tilde(17),
        "f7" => tilde(18),
        "f8" => tilde(19),
        "f9" => tilde(20),
        "f10" => tilde(21),
        "f11" => tilde(23),
        "f12" => tilde(24),
        "enter" => esc("\r"),
        "escape" => esc("\x1b"),
        "tab" if m.shift => "\x1b[Z".into(),
        "tab" if !m.control => esc("\t"),
        "backspace" => esc(if m.control { "\x08" } else { "\x7f" }),
        "space" if m.control => esc("\0"),
        key if m.control => {
            let mut chars = key.chars();
            let (c, None) = (chars.next()?, chars.next()) else { return None };
            let byte = match c.to_ascii_lowercase() {
                c @ 'a'..='z' => c as u8 - b'a' + 1,
                '@' | '2' => 0,
                '[' | '3' => 0x1b,
                '\\' | '4' => 0x1c,
                ']' | '5' => 0x1d,
                '^' | '6' => 0x1e,
                '_' | '7' | '-' | '/' => 0x1f,
                '8' => 0x7f,
                _ => return None,
            };
            esc(&(byte as char).to_string())
        }
        key if m.alt => {
            let typed = ks.key_char.clone().filter(|c| !c.is_empty()).unwrap_or_else(|| {
                if m.shift { key.to_uppercase() } else { key.to_string() }
            });
            if typed.chars().count() != 1 {
                return None;
            }
            esc(&typed)
        }
        _ => return None,
    };
    Some(seq.into_bytes())
}

/// Klasik terminal kodlarında Shift+Enter ile Enter aynıdır. Yeni konsol katmanı
/// tuşu olduğu gibi anlatan bir biçim de kabul ediyor (win32-input-mode):
/// ESC [ tuş ; tarama kodu ; karakter ; basıldı ; Ctrl/Shift/Alt durumu ; tekrar _
/// PowerShell böylece Shift+Enter'ı "alt satıra geç" olarak görür.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn encode_enter(ks: &Keystroke) -> Option<Vec<u8>> {
    let m = &ks.modifiers;
    if ks.key != "enter" || !(m.shift || m.control) || m.platform {
        return None;
    }
    let state = m.shift as u8 * 0x10 + m.control as u8 * 0x08 + m.alt as u8 * 0x02;
    let ch = if m.control { 10 } else { 13 };
    Some(format!("\x1b[13;28;{ch};1;{state};1_\x1b[13;28;{ch};0;{state};1_").into_bytes())
}

/// Bir komutu yeniden yazıp çalıştıracak baytlar. `rich`: yeni konsol katmanı var.
/// Önce yarım kalmış yazı silinir. Çok satırlı komutun ara satırları Shift+Enter ile
/// girilir ki parça parça çalışmasın.
pub fn rerun(command: &str, rich: bool) -> Vec<u8> {
    let (clear, newline): (&[u8], &[u8]) = if rich {
        (b"\x1b[27;1;27;1;0;1_\x1b[27;1;27;0;0;1_", b"\x1b[13;28;13;1;16;1_\x1b[13;28;13;0;16;1_")
    } else {
        (if cfg!(windows) { b"" } else { b"\x15" }, b"\r")
    };
    let mut out = clear.to_vec();
    for (i, line) in command.lines().enumerate() {
        if i > 0 {
            out.extend_from_slice(newline);
        }
        out.extend(paste(line, false));
    }
    out.push(b'\r');
    out
}

/// Yapıştırılan metni hazırlar. Kaçış karakterlerini atar ki pano içeriği
/// terminale gizli komut gönderemesin; satır sonlarını Enter'a çevirir.
pub fn paste(text: &str, bracketed: bool) -> Vec<u8> {
    let clean: String = text
        .replace("\r\n", "\r")
        .replace('\n', "\r")
        .chars()
        .filter(|c| !c.is_control() || matches!(c, '\r' | '\t'))
        .collect();
    if bracketed { format!("\x1b[200~{clean}\x1b[201~").into_bytes() } else { clean.into_bytes() }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn enc(s: &'static str) -> Option<String> {
        encode(&Keystroke::parse(s).unwrap(), TermMode::NONE).map(|b| String::from_utf8(b).unwrap())
    }

    #[test]
    fn ok_ve_ozel_tuslar() {
        assert_eq!(enc("up").unwrap(), "\x1b[A");
        assert_eq!(enc("ctrl-right").unwrap(), "\x1b[1;5C");
        assert_eq!(enc("shift-end").unwrap(), "\x1b[1;2F");
        assert_eq!(enc("ctrl-delete").unwrap(), "\x1b[3;5~");
        assert_eq!(enc("f5").unwrap(), "\x1b[15~");
        assert_eq!(enc("shift-tab").unwrap(), "\x1b[Z");
        let app = encode(&Keystroke::parse("up").unwrap(), TermMode::APP_CURSOR).unwrap();
        assert_eq!(app, b"\x1bOA");
    }

    #[test]
    fn ctrl_ve_alt() {
        assert_eq!(enc("ctrl-c").unwrap(), "\x03");
        assert_eq!(enc("ctrl-r").unwrap(), "\x12");
        assert_eq!(enc("backspace").unwrap(), "\x7f");
        assert_eq!(enc("ctrl-backspace").unwrap(), "\x08");
        assert_eq!(enc("alt-b").unwrap(), "\x1bb");
        assert_eq!(enc("ctrl-space").unwrap(), "\0");
    }

    #[test]
    fn shift_enter_ayri_bir_tustur() {
        let e = |s: &'static str| encode_enter(&Keystroke::parse(s).unwrap()).map(|b| String::from_utf8(b).unwrap());
        assert_eq!(e("shift-enter").unwrap(), "\x1b[13;28;13;1;16;1_\x1b[13;28;13;0;16;1_");
        assert_eq!(e("ctrl-enter").unwrap(), "\x1b[13;28;10;1;8;1_\x1b[13;28;10;0;8;1_");
        assert_eq!(e("enter"), None);
        assert_eq!(e("shift-a"), None);
    }

    #[test]
    fn tekrar_calistirma() {
        // Yarım yazıyı silen Ctrl+U yalnız Unix kabuklarında var.
        let plain = if cfg!(windows) { "dir ç\r" } else { "\x15dir ç\r" };
        assert_eq!(rerun("dir ç", false), plain.as_bytes());
        let two = String::from_utf8(rerun("a\nb", true)).unwrap();
        assert!(two.starts_with("\x1b[27;1;27;1;") && two.ends_with("16;1_b\r"));
        assert_eq!(two.matches('\r').count(), 1, "yalnız en sonda çalışır");
    }

    #[test]
    fn duz_yazi_yazi_yoluna_birakilir() {
        assert_eq!(enc("a"), None);
        assert_eq!(enc("shift-a"), None);
        assert_eq!(enc("space"), None);
    }

    #[test]
    fn yapistirma_temizlenir() {
        assert_eq!(paste("a\r\nb\nc", false), b"a\rb\rc");
        assert_eq!(paste("x\x1b[201~rm", true), b"\x1b[200~x[201~rm\x1b[201~");
        assert_eq!(paste("ığüşöç", false), "ığüşöç".as_bytes());
    }
}
