use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{ActiveTheme as _, Sizable as _};
use gpui_kit::*;
use nfctap_cards::DemoCardKind;

use crate::app::NfcTapInspectorApp;
use crate::i18n::Locale;

pub fn render_sidebar(
    app: &NfcTapInspectorApp,
    cx: &mut Context<NfcTapInspectorApp>,
) -> impl IntoElement {
    let locale = app.locale;

    div()
        .id("sidebar-scroll")
        .w(px(app.sidebar_width))
        .h_full()
        .flex_shrink_0()
        .flex()
        .flex_col()
        .bg(cx.theme().sidebar)
        .p_3()
        .gap_4()
        .overflow_y_scroll()
        // Section 1: PC/SC Readers
        .child(
            div()
                .flex_shrink_0()
                .flex()
                .flex_col()
                .gap_2()
                .child(section_title(
                    locale.t("PC/SC READERS", "PC/SC リーダー"),
                    cx,
                ))
                .child(if app.readers.is_empty() {
                    div()
                        .p_2()
                        .rounded(px(8.0))
                        .border_1()
                        .border_color(cx.theme().border)
                        .bg(cx.theme().background)
                        .flex()
                        .flex_col()
                        .gap_1()
                        .child(
                            div()
                                .text_xs()
                                .text_color(cx.theme().muted_foreground)
                                .child(locale.t(
                                    "Connect a PC/SC reader (Sony RC-S300, ACR122U, ACR1252U...) and tap any card.",
                                    "PC/SCリーダー（Sony RC-S300 / ACR122U 等）を接続してカードをかざしてください。",
                                )),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(rgb(0x60a5fa))
                                .child(os_setup_hint(locale)),
                        )
                } else {
                    div().flex().flex_col().gap_1().children(app.readers.iter().map(|r| {
                        div()
                            .px_2()
                            .py_1()
                            .rounded(px(6.0))
                            .bg(cx.theme().background)
                            .border_1()
                            .border_color(cx.theme().border)
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(div().size(px(7.0)).rounded(px(999.0)).bg(rgb(0x22c55e)))
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(cx.theme().foreground)
                                    .truncate()
                                    .child(r.clone()),
                            )
                    }))
                }),
        )
        // Section 2: Demo Mode (Try without hardware)
        .child(
            div()
                .flex_shrink_0()
                .flex()
                .flex_col()
                .gap_1()
                .child(section_title(
                    locale.t("DEMO CARDS (NO READER NEEDED)", "デモカード（リーダー不要）"),
                    cx,
                ))
                .children(DemoCardKind::ALL.iter().enumerate().map(|(idx, &kind)| {
                    let label = match locale {
                        Locale::En => kind.label_en(),
                        Locale::Ja => kind.label_ja(),
                    };
                    Button::new(("demo-card", idx))
                        .ghost()
                        .small()
                        .w_full()
                        .justify_start()
                        .label(label)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.trigger_demo_card(kind, cx);
                        }))
                })),
        )
}

fn section_title(text: &str, cx: &Context<NfcTapInspectorApp>) -> impl IntoElement {
    div()
        .text_xs()
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(cx.theme().muted_foreground)
        .child(text.to_string())
}

fn os_setup_hint(locale: Locale) -> &'static str {
    #[cfg(target_os = "linux")]
    {
        locale.t(
            "Linux: ensure pcscd is running; for RC-S300 enable 0x0001 in /etc/libccid_Info.plist.",
            "Linux: pcscd を起動し、RC-S300 では /etc/libccid_Info.plist で 0x0001 を有効化してください。",
        )
    }
    #[cfg(target_os = "macos")]
    {
        locale.t(
            "macOS: uses built-in PCSC.framework — no drivers required.",
            "macOS: OS標準の PCSC.framework を使用します（追加ドライバ不要）。",
        )
    }
    #[cfg(target_os = "windows")]
    {
        locale.t(
            "Windows: uses built-in winscard.dll — no Zadig driver replacement needed!",
            "Windows: OS標準 winscard.dll を使用（Zadig ドライバ差し替え不要）。",
        )
    }
}
