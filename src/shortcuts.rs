//! Kısayollar ekranının içeriği. Bir kısayol eklerken buraya da yaz.

/// (tuşlar, İngilizce tuşlar, ne yapar, İngilizcesi).
/// Tuşlar "+" ile, seçenekler " / " ile ayrılır.
pub type Row = (&'static str, &'static str, &'static str, &'static str);

pub struct Group {
    pub title: (&'static str, &'static str),
    pub rows: &'static [Row],
}

pub const GROUPS: &[Group] = &[
    Group {
        title: ("Sekmeler", "Tabs"),
        rows: &[
            (
                "Ctrl+Shift+T",
                "Ctrl+Shift+T",
                "Yeni sekme açar",
                "Open a new tab",
            ),
            (
                "Ctrl+Shift+W",
                "Ctrl+Shift+W",
                "Paneli kapatır; son panelse sekmeyi kapatır",
                "Close the pane; closes the tab if it is the last one",
            ),
            (
                "Ctrl+Tab",
                "Ctrl+Tab",
                "Sonraki sekmeye geçer",
                "Go to the next tab",
            ),
            (
                "Ctrl+Shift+Tab",
                "Ctrl+Shift+Tab",
                "Önceki sekmeye geçer",
                "Go to the previous tab",
            ),
            (
                "Ctrl+Alt+1 … 9",
                "Ctrl+Alt+1 … 9",
                "O sıradaki sekmeye gider",
                "Go to the tab with that number",
            ),
        ],
    },
    Group {
        title: ("Paneller", "Panes"),
        rows: &[
            (
                "Ctrl+Shift+D",
                "Ctrl+Shift+D",
                "Sağa yeni panel açar",
                "Open a pane to the right",
            ),
            (
                "Ctrl+Shift+E",
                "Ctrl+Shift+E",
                "Alta yeni panel açar",
                "Open a pane below",
            ),
            (
                "Alt+Ok tuşları",
                "Alt+Arrows",
                "Yandaki panele geçer",
                "Move to the pane in that direction",
            ),
            (
                "Alt+Shift+Ok tuşları",
                "Alt+Shift+Arrows",
                "Aradaki çizgiyi kaydırıp paneli büyütür, küçültür",
                "Move the divider to resize the pane",
            ),
        ],
    },
    Group {
        title: ("Komut blokları", "Command blocks"),
        rows: &[
            (
                "Ctrl+Shift+Yukarı / Ctrl+Shift+Aşağı",
                "Ctrl+Shift+Up / Ctrl+Shift+Down",
                "Önceki / sonraki komuta gider ve onu seçer",
                "Go to the previous / next command and select it",
            ),
            (
                "Ctrl+Shift+O",
                "Ctrl+Shift+O",
                "Seçili (yoksa son) komutun çıktısını kopyalar",
                "Copy the output of the selected (or last) command",
            ),
            (
                "Ctrl+Shift+R",
                "Ctrl+Shift+R",
                "Seçili (yoksa son) komutu tekrar çalıştırır",
                "Run the selected (or last) command again",
            ),
            (
                "Ctrl+Shift+G",
                "Ctrl+Shift+G",
                "Seçili (yoksa son) komutun çıktısını katlar, açar",
                "Fold or unfold the output of the selected (or last) command",
            ),
            (
                "Fareyi üstüne getir",
                "Hover",
                "Bloğun düğmelerini ve süresini gösterir",
                "Show the block's buttons and duration",
            ),
        ],
    },
    Group {
        title: ("Kopyala, yapıştır, yaz", "Copy, paste, type"),
        rows: &[
            (
                "Ctrl+C",
                "Ctrl+C",
                "Seçili yazıyı kopyalar; seçim yoksa çalışan komutu durdurur",
                "Copy the selection; with no selection, stop the running command",
            ),
            (
                "Ctrl+V",
                "Ctrl+V",
                "Yapıştırır",
                "Paste",
            ),
            (
                "Shift+Enter",
                "Shift+Enter",
                "Komutu çalıştırmadan alt satıra geçer (PowerShell)",
                "New line without running the command (PowerShell)",
            ),
            (
                "Sağ tık",
                "Right-click",
                "Seçim varsa kopyalar, yoksa yapıştırır",
                "Copy if something is selected, otherwise paste",
            ),
            (
                "Çift tık / Üç tık",
                "Double-click / Triple-click",
                "Kelimeyi / satırı seçer",
                "Select the word / line",
            ),
            (
                "Alt+Sürükle",
                "Alt+Drag",
                "Dikdörtgen blok seçer",
                "Select a rectangular block",
            ),
            (
                "Shift+Sürükle",
                "Shift+Drag",
                "Fareyi kullanan programlarda da yazı seçer",
                "Select text even in programs that use the mouse",
            ),
        ],
    },
    Group {
        title: ("Arama ve geçmiş", "Search and scrollback"),
        rows: &[
            (
                "Ctrl+Shift+F",
                "Ctrl+Shift+F",
                "Eski çıktılarda arama kutusunu açar",
                "Search earlier output",
            ),
            (
                "Enter",
                "Enter",
                "Aramada bir önceki (daha eski) sonuca gider",
                "In search, go to the previous (older) result",
            ),
            (
                "Shift+Enter",
                "Shift+Enter",
                "Aramada daha yeni sonuca gider",
                "In search, go to the newer result",
            ),
            (
                "Esc",
                "Esc",
                "Arama kutusunu kapatır",
                "Close the search box",
            ),
            (
                "Shift+PageUp / Shift+PageDown",
                "Shift+PageUp / Shift+PageDown",
                "Geçmişte bir ekran yukarı / aşağı kayar",
                "Scroll one screen up / down",
            ),
            (
                "Ctrl+Shift+Home / Ctrl+Shift+End",
                "Ctrl+Shift+Home / Ctrl+Shift+End",
                "Geçmişin en başına / en sonuna gider",
                "Go to the start / end of the scrollback",
            ),
        ],
    },
    Group {
        title: ("Görünüm ve ayarlar", "Appearance and settings"),
        rows: &[
            (
                "Ctrl++ / Ctrl+-",
                "Ctrl++ / Ctrl+-",
                "Yazıyı büyütür / küçültür",
                "Make the text larger / smaller",
            ),
            (
                "Ctrl+0",
                "Ctrl+0",
                "Yazıyı ayardaki boyuta döndürür",
                "Reset the text to the size in settings",
            ),
            (
                "Ctrl+,",
                "Ctrl+,",
                "Ayar dosyasını açar",
                "Open the settings file",
            ),
            (
                "Ctrl+Shift+K",
                "Ctrl+Shift+K",
                "Bu listeyi açar, kapatır",
                "Open or close this list",
            ),
            (
                "Ctrl+Shift+L",
                "Ctrl+Shift+L",
                "Açılış ve tuş hızını başlıkta gösterir",
                "Show startup and key speed in the title bar",
            ),
        ],
    },
];

/// "Ctrl++ / Ctrl+-" → [["Ctrl", "+"], ["Ctrl", "-"]]
pub fn keys(text: &'static str) -> Vec<Vec<&'static str>> {
    text.split(" / ")
        .map(|combo| {
            let mut out = Vec::new();
            let mut rest = combo;
            // İlk karakterden sonra ara ki "+" tuşunun kendisi ayraç sanılmasın.
            while let Some(i) = rest.char_indices().skip(1).find(|(_, c)| *c == '+').map(|(i, _)| i) {
                out.push(&rest[..i]);
                rest = &rest[i + 1..];
            }
            out.push(rest);
            out
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tuslar_ayrilir() {
        assert_eq!(keys("Ctrl++ / Ctrl+-"), [["Ctrl", "+"], ["Ctrl", "-"]]);
        assert_eq!(keys("Ctrl+Shift+T"), [["Ctrl", "Shift", "T"]]);
        assert_eq!(keys("Sağ tık"), [["Sağ tık"]]);
    }
}
