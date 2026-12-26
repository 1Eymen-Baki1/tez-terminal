//! Onay penceresi: başlık, açıklama, iki düğme. Enter onaylar, Esc vazgeçer.

use crate::lang::t as t_;
use crate::theme::{Theme, hsla};
use gpui::{AnyElement, Context, FontWeight, MouseButton, SharedString, deferred, div, prelude::*, px, relative};

pub struct Dialog {
    pub title: SharedString,
    pub text: SharedString,
    /// Olduğu gibi gösterilecek satırlar, örneğin yapıştırılacak metin.
    pub code: Vec<SharedString>,
    pub yes: SharedString,
    pub mono: SharedString,
}

impl Dialog {
    pub fn render<V: 'static>(
        self,
        t: &'static Theme,
        cx: &mut Context<V>,
        answer: impl Fn(&mut V, bool, &mut Context<V>) + Copy + 'static,
    ) -> AnyElement {
        let button = |id: &'static str, label: SharedString, key: &'static str, main: bool| {
            let (bg, fg) = if main { (t.accent, t.bg) } else { (t.hover, t.fg) };
            div()
                .id(id)
                .h(px(32.))
                .px(px(14.))
                .flex()
                .items_center()
                .gap(px(8.))
                .rounded(px(6.))
                .bg(hsla(bg))
                .text_color(hsla(fg))
                .hover(|s| s.opacity(0.85))
                .child(div().font_weight(FontWeight::SEMIBOLD).child(label))
                .child(div().text_size(px(11.)).opacity(0.75).child(key))
        };
        let panel = div()
            .id("onay")
            .occlude()
            .w(px(460.))
            .max_w(relative(0.92))
            .max_h(relative(0.92))
            .overflow_hidden()
            .p(px(18.))
            .flex()
            .flex_col()
            .gap(px(12.))
            .bg(hsla(t.chrome))
            .border_1()
            .border_color(hsla(t.line))
            .rounded(px(9.))
            .shadow_lg()
            .text_size(px(13.))
            .text_color(hsla(t.fg))
            .child(div().text_size(px(16.)).font_weight(FontWeight::SEMIBOLD).child(self.title))
            .child(self.text)
            .when(!self.code.is_empty(), |d| {
                d.child(
                    div()
                        .p(px(10.))
                        .rounded(px(6.))
                        .bg(hsla(t.bg))
                        .border_1()
                        .border_color(hsla(t.line))
                        .font_family(self.mono)
                        .text_size(px(12.))
                        .children(self.code.into_iter().map(|l| div().truncate().child(l))),
                )
            })
            .child(
                div()
                    .flex()
                    .justify_end()
                    .gap(px(8.))
                    .child(
                        button("vazgec", t_("Vazgeç", "Cancel").into(), "Esc", false)
                            .on_click(cx.listener(move |v, _, _, cx| answer(v, false, cx))),
                    )
                    .child(
                        button("tamam", self.yes, "Enter", true)
                            .on_click(cx.listener(move |v, _, _, cx| answer(v, true, cx))),
                    ),
            );
        deferred(
            div()
                .absolute()
                .top_0()
                .left_0()
                .size_full()
                .occlude()
                .flex()
                .items_center()
                .justify_center()
                .bg(gpui::black().opacity(0.45))
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(panel),
        )
        .with_priority(3)
        .into_any_element()
    }
}
