//! Arayüz dili. Metinler kullanıldıkları yerde iki dilde yan yana durur:
//! `t("Yapıştır", "Paste")` ya da `tf!("{n} satır", "{n} lines")`.

use std::sync::atomic::{AtomicBool, Ordering};

static ENGLISH: AtomicBool = AtomicBool::new(true);

pub fn english() -> bool {
    ENGLISH.load(Ordering::Relaxed)
}

pub fn t(tr: &'static str, en: &'static str) -> &'static str {
    if english() { en } else { tr }
}

#[macro_export]
macro_rules! tf {
    ($tr:literal, $en:literal $(, $arg:expr)* $(,)?) => {
        if $crate::lang::english() { format!($en $(, $arg)*) } else { format!($tr $(, $arg)*) }
    };
}

/// "tr" ya da "en"; başka her değer sistemin dilini kullanır.
pub fn set(setting: &str) {
    let english = match setting.to_ascii_lowercase().as_str() {
        "tr" => false,
        "en" => true,
        _ => !system_is_turkish(),
    };
    ENGLISH.store(english, Ordering::Relaxed);
}

#[cfg(windows)]
fn system_is_turkish() -> bool {
    use windows_sys::Win32::Globalization::GetUserDefaultUILanguage;
    // Alt 10 bit ana dildir; 0x1F Türkçe.
    unsafe { GetUserDefaultUILanguage() & 0x3FF == 0x1F }
}

#[cfg(not(windows))]
fn system_is_turkish() -> bool {
    ["LC_ALL", "LC_MESSAGES", "LANG"]
        .iter()
        .find_map(|k| std::env::var(k).ok().filter(|v| !v.is_empty()))
        .is_some_and(|v| v.starts_with("tr"))
}
