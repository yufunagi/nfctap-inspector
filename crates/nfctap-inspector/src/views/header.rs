use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{ActiveTheme as _, IconName, Sizable as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::app::NfcTapInspectorApp;

pub fn render_header(
    app: &NfcTapInspectorApp,
    cx: &mut Context<NfcTapInspectorApp>,
) -> impl IntoElement {
    let locale = app.locale;
    let reader_count = app.readers.len();
    let status_text = if reader_count > 0 {
        if locale == crate::i18n::Locale::Ja {
            format!("リーダー接続中 ({reader_count})")
        } else {
            format!("Readers Connected ({reader_count})")
        }
    } else {
        locale
            .t("No Reader · Demo Mode Ready", "リーダー未接続 · デモ利用可")
            .to_string()
    };

    let status_dot_color = if reader_count > 0 {
        rgb(0x22c55e)
    } else {
        rgb(0xf59e0b)
    };

    div()
        .h(px(52.0))
        .w_full()
        .px_4()
        .flex()
        .items_center()
        .justify_between()
        .border_b_1()
        .border_color(cx.theme().border)
        .bg(cx.theme().sidebar)
        .child(
            div()
                .flex()
                .items_center()
                .gap_3()
                .child(
                    Button::new("toggle-sidebar")
                        .outline()
                        .small()
                        .icon(IconName::PanelLeft)
                        .label(locale.t("Demo", "デモ"))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.sidebar_open = !this.sidebar_open;
                            cx.notify();
                        })),
                )
                .child(
                    div()
                        .text_base()
                        .font_weight(FontWeight::BOLD)
                        .text_color(cx.theme().foreground)
                        .child("nfctap Inspector"),
                )
                .child(
                    div()
                        .px_2()
                        .py(px(2.0))
                        .rounded(px(6.0))
                        .bg(cx.theme().secondary)
                        .text_xs()
                        .text_color(cx.theme().muted_foreground)
                        .child("Pure Rust · nfctap v0.3.1"),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .px_2()
                        .py(px(3.0))
                        .rounded(px(999.0))
                        .border_1()
                        .border_color(cx.theme().border)
                        .child(div().size(px(8.0)).rounded(px(999.0)).bg(status_dot_color))
                        .child(
                            div()
                                .text_xs()
                                .text_color(cx.theme().foreground)
                                .child(status_text),
                        ),
                ),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .when_some(app.copied_feedback.clone(), |el, msg| {
                    el.child(
                        div()
                            .px_2()
                            .py(px(2.0))
                            .rounded(px(6.0))
                            .bg(rgb(0x166534))
                            .text_xs()
                            .text_color(rgb(0xffffff))
                            .child(msg),
                    )
                })
                .child(
                    Button::new("toggle-locale")
                        .ghost()
                        .small()
                        .label(locale.code())
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.locale = this.locale.toggle();
                            cx.notify();
                        })),
                )
                .child(
                    Button::new("toggle-theme")
                        .ghost()
                        .small()
                        .icon(if app.dark_mode {
                            IconName::Sun
                        } else {
                            IconName::Moon
                        })
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.toggle_theme(window, cx);
                        })),
                )
                .child(
                    Button::new("toggle-inspector")
                        .outline()
                        .small()
                        .icon(IconName::PanelRight)
                        .label(locale.t("Code", "コード"))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.inspector_open = !this.inspector_open;
                            cx.notify();
                        })),
                ),
        )
}
