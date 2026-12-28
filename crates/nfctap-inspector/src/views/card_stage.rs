use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::Input;
use gpui_kit::component::{ActiveTheme as _, IconName, Sizable as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use nfctap_cards::{
    CalypsoTransitCard, CardProfile, DesfireCard, EmvPaymentCard, GenericCard, GlobalTransitCard,
    HkOctopusCard, JpEMoneyCard, JpTransitCard, NdefRecordKind, NdefTagCard, RawAccessKind,
    RawDumpSection, ScanResult, TraceDirection,
};

use crate::app::{MainTab, NdefWriteKind, NfcTapInspectorApp};
use crate::i18n::Locale;

pub fn render_card_stage(
    app: &NfcTapInspectorApp,
    cx: &mut Context<NfcTapInspectorApp>,
) -> impl IntoElement {
    let locale = app.locale;
    let Some(scan) = app.selected_scan().cloned() else {
        return div()
            .flex_1()
            .h_full()
            .flex()
            .items_center()
            .justify_center()
            .bg(cx.theme().background)
            .child(
                div()
                    .text_sm()
                    .text_color(cx.theme().muted_foreground)
                    .child(locale.t(
                        "Tap an NFC card on your reader or choose a Demo Card on the left.",
                        "リーダーにNFCカードをかざすか、左のデモカードを選択してください。",
                    )),
            )
            .into_any_element();
    };

    let id_to_copy = scan.profile.primary_id().to_string();
    let accent = card_accent_color(&scan.profile);

    div()
        .id("card-stage-scroll")
        .flex_1()
        .min_w_0()
        .h_full()
        .overflow_y_scroll()
        .bg(cx.theme().background)
        .p_6()
        .flex()
        .flex_col()
        .gap_5()
        .when_some(app.watcher_error.clone(), |el, err| {
            el.child(
                div()
                    .w_full()
                    .flex_shrink_0()
                    .px_3()
                    .py_2()
                    .rounded(px(8.0))
                    .border_1()
                    .border_color(rgb(0xef4444))
                    .bg(cx.theme().sidebar)
                    .text_xs()
                    .text_color(rgb(0xf87171))
                    .child(format!(
                        "{}: {err}",
                        locale.t("PC/SC Watcher Error", "PC/SC リーダー監視エラー")
                    )),
            )
        })
        // Hero Card Visual Banner
        .child(
            div()
                .w_full()
                .min_w_0()
                .flex_shrink_0()
                .overflow_hidden()
                .p_5()
                .rounded(px(14.0))
                .border_1()
                .border_color(accent)
                .bg(cx.theme().sidebar)
                .flex()
                .items_start()
                .justify_between()
                .gap_4()
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap_2()
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .flex_wrap()
                                .gap_2()
                                .child(
                                    div()
                                        .px_2()
                                        .py(px(2.0))
                                        .rounded(px(6.0))
                                        .bg(accent)
                                        .text_xs()
                                        .font_weight(FontWeight::BOLD)
                                        .text_color(rgb(0xffffff))
                                        .child(scan.profile.badge_text()),
                                )
                                .when(scan.is_demo, |el| {
                                    el.child(
                                        div()
                                            .px_2()
                                            .py(px(2.0))
                                            .rounded(px(6.0))
                                            .bg(cx.theme().secondary)
                                            .text_xs()
                                            .text_color(cx.theme().muted_foreground)
                                            .child("DEMO"),
                                    )
                                })
                                .child(
                                    div()
                                        .min_w_0()
                                        .text_xs()
                                        .text_color(cx.theme().muted_foreground)
                                        .truncate()
                                        .child(format!(
                                            "{:.1} ms · {}",
                                            scan.total_duration_ms, scan.reader_name
                                        )),
                                ),
                        )
                        .child(
                            div()
                                .text_xl()
                                .font_weight(FontWeight::BOLD)
                                .text_color(cx.theme().foreground)
                                .truncate()
                                .child(scan.profile.display_title()),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .flex_wrap()
                                .gap_2()
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(cx.theme().muted_foreground)
                                        .child(format!("ID: {}", scan.profile.primary_id())),
                                )
                                .child(
                                    Button::new("copy-primary-id")
                                        .ghost()
                                        .xsmall()
                                        .icon(IconName::Copy)
                                        .label(locale.t("Copy ID", "IDコピー"))
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.copy_text(
                                                id_to_copy.clone(),
                                                this.locale.t("Copied ID!", "IDをコピーしました"),
                                                cx,
                                            );
                                        })),
                                ),
                        ),
                )
                .child(hero_right_metric(&scan, locale, cx)),
        )
        // Main content tabs: Parsed / Raw / Trace
        .child(
            div()
                .w_full()
                .flex_shrink_0()
                .flex()
                .items_center()
                .gap_1()
                .pb_2()
                .border_b_1()
                .border_color(cx.theme().border)
                .child(main_tab_btn(
                    locale.t("Parsed", "解析結果"),
                    MainTab::Parsed,
                    app.main_tab,
                    cx,
                ))
                .child(main_tab_btn("Raw", MainTab::Raw, app.main_tab, cx))
                .child(main_tab_btn(
                    locale.t("Trace", "トレース"),
                    MainTab::Trace,
                    app.main_tab,
                    cx,
                )),
        )
        // Profile-specific rich detail / Raw / Trace section
        .child(
            div()
                .w_full()
                .min_w_0()
                .flex_shrink_0()
                .child(match app.main_tab {
                    MainTab::Parsed => match &scan.profile {
                        CardProfile::JpTransit(card) => {
                            render_jp_transit(card, locale, cx).into_any_element()
                        }
                        CardProfile::JpEMoney(card) => {
                            render_jp_emoney(card, locale, cx).into_any_element()
                        }
                        CardProfile::HkOctopus(card) => {
                            render_octopus(card, locale, cx).into_any_element()
                        }
                        CardProfile::GlobalTransit(card) => {
                            render_global_transit(card, locale, cx).into_any_element()
                        }
                        CardProfile::EmvPayment(card) => {
                            render_emv(card, locale, cx).into_any_element()
                        }
                        CardProfile::CalypsoTransit(card) => {
                            render_calypso(card, locale, cx).into_any_element()
                        }
                        CardProfile::Desfire(card) => {
                            render_desfire(card, locale, cx).into_any_element()
                        }
                        CardProfile::NdefTag(card) => {
                            render_ndef(app, card, locale, cx).into_any_element()
                        }
                        CardProfile::Generic(card) => {
                            render_generic(card, locale, cx).into_any_element()
                        }
                    },
                    MainTab::Raw => render_raw_tab(app, &scan, locale, cx).into_any_element(),
                    MainTab::Trace => render_trace_tab(&scan, locale, cx).into_any_element(),
                }),
        )
        .into_any_element()
}

fn main_tab_btn(
    label: &'static str,
    tab: MainTab,
    active: MainTab,
    cx: &mut Context<NfcTapInspectorApp>,
) -> impl IntoElement {
    let btn = Button::new(("main-tab", tab as usize)).small().label(label);
    let btn = if tab == active {
        btn.primary()
    } else {
        btn.ghost()
    };
    btn.on_click(cx.listener(move |this, _, _, cx| {
        this.main_tab = tab;
        cx.notify();
    }))
}

fn render_raw_tab(
    app: &NfcTapInspectorApp,
    scan: &ScanResult,
    locale: Locale,
    cx: &mut Context<NfcTapInspectorApp>,
) -> impl IntoElement {
    if scan.raw_dump.is_empty() {
        return div()
            .text_xs()
            .text_color(cx.theme().muted_foreground)
            .child(locale.t("No raw data recorded.", "生データはありません。"))
            .into_any_element();
    }

    let raw_copy_text = build_raw_map_text(&scan.raw_dump, locale);
    let selected_count = app.selected_raw_targets.len();
    let has_clickable_rows = scan
        .raw_dump
        .iter()
        .any(|sec| sec.rows.iter().any(|r| r.read_target.is_some()));

    div()
        .flex()
        .flex_col()
        .gap_3()
        // Register-map legend bar + Copy button
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .flex_wrap()
                .gap_2()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .flex_wrap()
                        .gap_3()
                        .child(legend_item("R/O", rgb(0x16a34a), locale.t("Plaintext", "平文読み取り"), cx))
                        .child(legend_item("R/W", rgb(0x2563eb), locale.t("Writable", "書き込み可"), cx))
                        .child(legend_item("AUTH", rgb(0xd97706), locale.t("Encrypted / Auth", "暗号・認証が必要"), cx))
                        .child(legend_item("REDACT", rgb(0x7c3aed), locale.t("Hidden", "機密保護（非表示）"), cx))
                        .child(legend_item("SKIP", rgb(0x64748b), locale.t("Skipped", "未読み取り"), cx)),
                )
                .child(
                    Button::new("copy-raw-map")
                        .outline()
                        .xsmall()
                        .icon(IconName::Copy)
                        .label(locale.t("Copy Map", "マップをコピー"))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.copy_text(
                                raw_copy_text.clone(),
                                this.locale.t("Copied raw register map!", "レジスタマップをコピーしました"),
                                cx,
                            );
                        })),
                ),
        )
        .when(has_clickable_rows, |el| {
            el.child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .child(
                        div()
                            .text_xs()
                            .text_color(cx.theme().muted_foreground)
                            .child(locale.t(
                                "Click rows to select one or multiple targets and generate focused read code on the right.",
                                "行をクリックして単一・複数選択すると、右側のコードパネルに選択箇所だけを読み取るコードを生成します。",
                            )),
                    )
                    .when(selected_count > 0, |el| {
                        el.child(
                            Button::new("clear-raw-selection")
                                .ghost()
                                .xsmall()
                                .label(format!(
                                    "{} ({selected_count})",
                                    locale.t("Clear selection", "選択解除")
                                ))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.clear_targeted_code(cx);
                                })),
                        )
                    }),
            )
        })
        .children(scan.raw_dump.iter().enumerate().map(|(sec_idx, sec)| {
            let has_hex = sec.rows.iter().any(|r| r.hex_data.is_some());
            let read_count = sec.rows.iter().filter(|r| r.hex_data.is_some()).count();
            let skip_count = sec.rows.len().saturating_sub(read_count);

            div()
                .rounded(px(10.0))
                .border_1()
                .border_color(cx.theme().border)
                .bg(cx.theme().sidebar)
                .overflow_hidden()
                .flex()
                .flex_col()
                // Section header
                .child(
                    div()
                        .px_3()
                        .py_2()
                        .bg(cx.theme().secondary)
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap_2()
                        .child(
                            div()
                                .min_w_0()
                                .flex()
                                .items_center()
                                .flex_wrap()
                                .gap_2()
                                .child(
                                    div()
                                        .text_xs()
                                        .font_weight(FontWeight::BOLD)
                                        .text_color(cx.theme().foreground)
                                        .child(sec.title.clone()),
                                )
                                .when_some(sec.subtitle.clone(), |el, sub| {
                                    el.child(
                                        div()
                                            .text_xs()
                                            .text_color(cx.theme().muted_foreground)
                                            .child(sub),
                                    )
                                }),
                        )
                        .child(
                            div()
                                .flex_shrink_0()
                                .flex()
                                .items_center()
                                .gap_1()
                                .when(read_count > 0, |el| {
                                    el.child(
                                        div()
                                            .px(px(6.0))
                                            .py(px(1.0))
                                            .rounded(px(4.0))
                                            .bg(rgb(0x16a34a))
                                            .text_xs()
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(rgb(0xffffff))
                                            .child(format!("{read_count} READ")),
                                    )
                                })
                                .when(skip_count > 0, |el| {
                                    el.child(
                                        div()
                                            .px(px(6.0))
                                            .py(px(1.0))
                                            .rounded(px(4.0))
                                            .bg(rgb(0xd97706))
                                            .text_xs()
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(rgb(0xffffff))
                                            .child(format!("{skip_count} SKIP")),
                                    )
                                }),
                        ),
                )
                // Register-map column header / byte offset ruler
                .child(
                    div()
                        .px_3()
                        .py(px(5.0))
                        .border_t_1()
                        .border_color(cx.theme().border)
                        .bg(cx.theme().background)
                        .flex()
                        .items_center()
                        .gap_2()
                        .text_xs()
                        .font_family("monospace")
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(cx.theme().muted_foreground)
                        .child(div().w(px(18.0)).flex_shrink_0().child(""))
                        .child(div().w(px(76.0)).flex_shrink_0().child("ADDR"))
                        .child(div().w(px(116.0)).flex_shrink_0().child("ACCESS"))
                        .child(div().flex_1().min_w_0().child(if has_hex {
                            "00..03       04..07       │  08..0B       0C..0F"
                        } else {
                            locale.t("STATUS / REASON", "ステータス / 理由")
                        }))
                        .when(has_hex, |el| {
                            el.child(div().w(px(124.0)).flex_shrink_0().child("ASCII / NOTE"))
                        }),
                )
                // Data / skipped rows (clickable when read_target is present)
                .children(sec.rows.iter().enumerate().map(|(row_idx, row)| {
                    let (badge_txt, badge_bg, addr_color) = match row.status {
                        RawAccessKind::ReadPlain => ("R/O", rgb(0x16a34a), rgb(0x38bdf8)),
                        RawAccessKind::ReadWrite => ("R/W", rgb(0x2563eb), rgb(0x38bdf8)),
                        RawAccessKind::AuthRequired => ("AUTH", rgb(0xd97706), rgb(0xf59e0b)),
                        RawAccessKind::Redacted => ("REDACT", rgb(0x7c3aed), rgb(0xa78bfa)),
                        RawAccessKind::Skipped => ("SKIP", rgb(0x64748b), rgb(0x94a3b8)),
                    };
                    let is_skipped_row = row.hex_data.is_none();
                    let is_selected = app.is_raw_row_selected(sec_idx, row_idx);
                    let target_opt = row.read_target.clone();
                    let has_target = target_opt.is_some();
                    let target_label = row.address.clone();

                    let row_detail = locale.raw_detail(&row.detail);

                    div()
                        .id(("raw-map-row", ((sec_idx as u64) << 20) | (row_idx as u64)))
                        .px_3()
                        .py(px(6.0))
                        .border_t_1()
                        .border_color(cx.theme().border)
                        .when(is_selected, |el| {
                            el.bg(cx.theme().secondary)
                                .border_l_2()
                                .border_color(rgb(0x22c55e))
                        })
                        .when_some(target_opt, |el, target| {
                            el.cursor_pointer()
                                .hover(|s| s.bg(cx.theme().secondary))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.toggle_raw_row(
                                        sec_idx,
                                        row_idx,
                                        target_label.clone(),
                                        target.clone(),
                                        cx,
                                    );
                                }))
                        })
                        .flex()
                        .items_center()
                        .gap_2()
                        .text_xs()
                        // Multi-select indicator
                        .child(
                            div()
                                .w(px(18.0))
                                .flex_shrink_0()
                                .flex()
                                .items_center()
                                .justify_center()
                                .when(has_target, |el| {
                                    el.child(
                                        div()
                                            .w(px(14.0))
                                            .h(px(14.0))
                                            .rounded(px(3.0))
                                            .border_1()
                                            .border_color(if is_selected {
                                                rgb(0x22c55e).into()
                                            } else {
                                                cx.theme().border
                                            })
                                            .when(is_selected, |b| b.bg(rgb(0x22c55e)))
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .text_xs()
                                            .font_weight(FontWeight::BOLD)
                                            .text_color(rgb(0xffffff))
                                            .child(if is_selected { "✓" } else { "" }),
                                    )
                                }),
                        )
                        // ADDR column
                        .child(
                            div()
                                .w(px(76.0))
                                .flex_shrink_0()
                                .font_family("monospace")
                                .font_weight(FontWeight::BOLD)
                                .text_color(addr_color)
                                .truncate()
                                .child(row.address.clone()),
                        )
                        // ACCESS badge + mode column
                        .child(
                            div()
                                .w(px(116.0))
                                .flex_shrink_0()
                                .flex()
                                .items_center()
                                .gap_1()
                                .child(
                                    div()
                                        .px(px(5.0))
                                        .py(px(1.0))
                                        .rounded(px(4.0))
                                        .bg(badge_bg)
                                        .text_xs()
                                        .font_weight(FontWeight::BOLD)
                                        .text_color(rgb(0xffffff))
                                        .child(badge_txt),
                                )
                                .child(
                                    div()
                                        .min_w_0()
                                        .text_color(cx.theme().muted_foreground)
                                        .truncate()
                                        .child(row.access_label.clone()),
                                ),
                        )
                        // DATA / SKIP REASON column
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .when(!is_skipped_row, |el| el.font_family("monospace"))
                                .text_color(if is_skipped_row {
                                    addr_color.into()
                                } else {
                                    cx.theme().foreground
                                })
                                .child(match &row.hex_data {
                                    Some(hex) => hex.clone(),
                                    None => row_detail.clone(),
                                }),
                        )
                        // ASCII / NOTE column (when section has hex rows)
                        .when(has_hex, |el| {
                            el.child(
                                div()
                                    .w(px(124.0))
                                    .flex_shrink_0()
                                    .font_family("monospace")
                                    .text_color(cx.theme().muted_foreground)
                                    .truncate()
                                    .child(if is_skipped_row {
                                        "──".to_string()
                                    } else {
                                        row_detail.clone()
                                    }),
                            )
                        })
                }))
        }))
        .into_any_element()
}

fn legend_item(
    tag: &'static str,
    color: Rgba,
    label: &'static str,
    cx: &Context<NfcTapInspectorApp>,
) -> impl IntoElement {
    div()
        .flex()
        .items_center()
        .gap_1()
        .child(
            div()
                .px(px(5.0))
                .py(px(1.0))
                .rounded(px(4.0))
                .bg(color)
                .text_xs()
                .font_weight(FontWeight::BOLD)
                .text_color(rgb(0xffffff))
                .child(tag),
        )
        .child(
            div()
                .text_xs()
                .text_color(cx.theme().muted_foreground)
                .child(label),
        )
}

fn build_raw_map_text(sections: &[RawDumpSection], locale: Locale) -> String {
    let mut out = String::new();
    for sec in sections {
        out.push_str(&format!("=== {} ===\n", sec.title));
        for row in &sec.rows {
            let tag = match row.status {
                RawAccessKind::ReadPlain => "R/O",
                RawAccessKind::ReadWrite => "R/W",
                RawAccessKind::AuthRequired => "AUTH-SKIP",
                RawAccessKind::Redacted => "REDACTED",
                RawAccessKind::Skipped => "SKIP",
            };
            let detail = locale.raw_detail(&row.detail);
            match &row.hex_data {
                Some(hex) => out.push_str(&format!(
                    "{:<10} [{:<9}] {:<12}  {}  |{}|\n",
                    row.address, tag, row.access_label, hex, detail
                )),
                None => out.push_str(&format!(
                    "{:<10} [{:<9}] {:<12}  {}\n",
                    row.address, tag, row.access_label, detail
                )),
            }
        }
        out.push('\n');
    }
    out
}

fn render_trace_tab(
    scan: &ScanResult,
    locale: Locale,
    cx: &Context<NfcTapInspectorApp>,
) -> impl IntoElement {
    div()
        .flex()
        .flex_col()
        .gap_2()
        .child(
            div()
                .p_3()
                .rounded(px(8.0))
                .bg(cx.theme().sidebar)
                .border_1()
                .border_color(cx.theme().border)
                .flex()
                .flex_col()
                .gap_1()
                .child(
                    div()
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(cx.theme().foreground)
                        .child(format!(
                            "{}: {}",
                            locale.t("Transport", "通信方式"),
                            scan.transport_strategy.as_deref().unwrap_or("-")
                        )),
                )
                .child(
                    div()
                        .text_xs()
                        .font_family("monospace")
                        .text_color(cx.theme().muted_foreground)
                        .child(format!("ATR: {}", scan.atr.raw_hex)),
                ),
        )
        .children(scan.trace.iter().map(|entry| {
            let (dir_tag, color) = match entry.direction {
                TraceDirection::Tx => ("TX", rgb(0x3b82f6)),
                TraceDirection::Rx => ("RX", rgb(0x22c55e)),
                TraceDirection::Info => ("INFO", rgb(0xa855f7)),
                TraceDirection::Error => ("ERR", rgb(0xef4444)),
            };
            div()
                .p_2()
                .rounded(px(6.0))
                .border_1()
                .border_color(cx.theme().border)
                .bg(cx.theme().sidebar)
                .flex()
                .flex_col()
                .gap_1()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_2()
                                .child(
                                    div()
                                        .px_1()
                                        .rounded(px(4.0))
                                        .bg(color)
                                        .text_xs()
                                        .font_weight(FontWeight::BOLD)
                                        .text_color(rgb(0xffffff))
                                        .child(dir_tag),
                                )
                                .child(
                                    div()
                                        .text_xs()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(cx.theme().foreground)
                                        .child(entry.label.clone()),
                                ),
                        )
                        .when_some(entry.duration_us, |el, us| {
                            el.child(
                                div()
                                    .text_xs()
                                    .text_color(cx.theme().muted_foreground)
                                    .child(format!("{:.2} ms", us as f64 / 1000.0)),
                            )
                        }),
                )
                .when_some(entry.hex.clone(), |el, hex| {
                    el.child(
                        div()
                            .text_xs()
                            .font_family("monospace")
                            .text_color(cx.theme().muted_foreground)
                            .child(hex),
                    )
                })
                .when_some(entry.detail.clone(), |el, detail| {
                    el.child(
                        div()
                            .text_xs()
                            .text_color(cx.theme().foreground)
                            .child(detail),
                    )
                })
        }))
}

fn card_accent_color(profile: &CardProfile) -> Rgba {
    match profile {
        CardProfile::JpTransit(_) => rgb(0x16a34a),
        CardProfile::JpEMoney(_) => rgb(0x2563eb),
        CardProfile::HkOctopus(_) => rgb(0xea580c),
        CardProfile::GlobalTransit(_) => rgb(0x16a34a),
        CardProfile::EmvPayment(_) => rgb(0x7c3aed),
        CardProfile::CalypsoTransit(_) => rgb(0x0284c7),
        CardProfile::Desfire(_) => rgb(0x4f46e5),
        CardProfile::NdefTag(_) => rgb(0x0d9488),
        CardProfile::Generic(_) => rgb(0x64748b),
    }
}

fn hero_right_metric(
    scan: &ScanResult,
    locale: Locale,
    cx: &Context<NfcTapInspectorApp>,
) -> impl IntoElement {
    let (label, value) = match &scan.profile {
        CardProfile::JpTransit(c) => (
            locale.t("Balance", "残高"),
            format!("¥{}", format_thousands(c.balance_yen)),
        ),
        CardProfile::JpEMoney(c) => (
            locale.t("Balance", "残高"),
            format!("¥{}", format_thousands(c.balance_yen)),
        ),
        CardProfile::HkOctopus(c) => (
            locale.t("Balance", "残高"),
            format!("HK${:.1}", c.balance_hkd),
        ),
        CardProfile::GlobalTransit(c) => (locale.t("Balance", "残高"), c.balance_display.clone()),
        CardProfile::EmvPayment(c) => (
            locale.t("Expires", "有効期限"),
            c.expiry.clone().unwrap_or_else(|| "-".into()),
        ),
        CardProfile::CalypsoTransit(c) => (
            locale.t("Records", "レコード数"),
            format!("{}", c.records.len()),
        ),
        CardProfile::Desfire(c) => (
            locale.t("Apps", "アプリ数"),
            format!("{}", c.applications.len()),
        ),
        CardProfile::NdefTag(c) => (
            locale.t("NDEF Size", "NDEF容量"),
            match c.capacity_bytes {
                Some(cap) => format!("{} / {} B", c.used_bytes, cap),
                None => format!("{} B", c.used_bytes),
            },
        ),
        CardProfile::Generic(c) => (
            locale.t("Extracted", "抽出項目"),
            format!("{}", c.extracted_fields.len()),
        ),
    };

    div()
        .flex_shrink_0()
        .flex()
        .flex_col()
        .items_end()
        .gap_1()
        .child(
            div()
                .text_xs()
                .text_color(cx.theme().muted_foreground)
                .child(label),
        )
        .child(
            div()
                .text_2xl()
                .font_weight(FontWeight::BOLD)
                .text_color(cx.theme().foreground)
                .child(value),
        )
}

fn render_jp_transit(
    card: &JpTransitCard,
    locale: Locale,
    cx: &mut Context<NfcTapInspectorApp>,
) -> impl IntoElement {
    let csv_data = build_transit_csv(card, locale);

    div()
        .flex()
        .flex_col()
        .gap_3()
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .text_sm()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(cx.theme().foreground)
                        .child(format!(
                            "{} ({})",
                            locale.t("Transaction History", "利用履歴"),
                            card.history.len()
                        )),
                )
                .child(
                    Button::new("copy-transit-csv")
                        .outline()
                        .small()
                        .icon(IconName::Copy)
                        .label(locale.t("Copy CSV", "CSVコピー"))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.copy_text(
                                csv_data.clone(),
                                this.locale.t("Copied CSV!", "CSVをコピーしました"),
                                cx,
                            );
                        })),
                ),
        )
        .child(
            div()
                .rounded(px(10.0))
                .border_1()
                .border_color(cx.theme().border)
                .overflow_hidden()
                .child(
                    div()
                        .px_3()
                        .py_2()
                        .bg(cx.theme().secondary)
                        .flex()
                        .items_center()
                        .gap_2()
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(cx.theme().muted_foreground)
                        .child(
                            div()
                                .w(px(78.0))
                                .flex_shrink_0()
                                .child(locale.t("Date", "日付")),
                        )
                        .child(
                            div()
                                .w(px(72.0))
                                .flex_shrink_0()
                                .child(locale.t("Type", "種別")),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .child(locale.t("Route / Details", "区間 / 内容")),
                        )
                        .child(
                            div()
                                .w(px(58.0))
                                .flex_shrink_0()
                                .text_right()
                                .child(locale.t("Delta", "増減")),
                        )
                        .child(
                            div()
                                .w(px(64.0))
                                .flex_shrink_0()
                                .text_right()
                                .child(locale.t("Balance", "残高")),
                        ),
                )
                .children(card.history.iter().map(|row| {
                    let proc_str = match locale {
                        Locale::En => &row.process_type,
                        Locale::Ja => &row.process_type_ja,
                    };
                    let route_str = if row.is_shopping {
                        let term = match locale {
                            Locale::En => &row.terminal_type,
                            Locale::Ja => &row.terminal_type_ja,
                        };
                        match &row.entry_station {
                            Some(t) => format!("{term} ({t})"),
                            None => term.clone(),
                        }
                    } else if row.is_bus {
                        let op = match locale {
                            Locale::En => row.entry_station.as_deref().unwrap_or(&row.entry_code),
                            Locale::Ja => {
                                row.entry_station_ja.as_deref().unwrap_or(&row.entry_code)
                            }
                        };
                        let stop = match locale {
                            Locale::En => row.exit_station.as_deref().unwrap_or(&row.exit_code),
                            Locale::Ja => row.exit_station_ja.as_deref().unwrap_or(&row.exit_code),
                        };
                        format!("{op} · {stop}")
                    } else {
                        let entry = match locale {
                            Locale::En => row.entry_station.as_deref().unwrap_or(&row.entry_code),
                            Locale::Ja => {
                                row.entry_station_ja.as_deref().unwrap_or(&row.entry_code)
                            }
                        };
                        let exit = match locale {
                            Locale::En => row.exit_station.as_deref().unwrap_or(&row.exit_code),
                            Locale::Ja => row.exit_station_ja.as_deref().unwrap_or(&row.exit_code),
                        };
                        if row.is_charge || row.exit_code == "00-00" {
                            entry.to_string()
                        } else {
                            format!("{entry} → {exit}")
                        }
                    };

                    let (delta_str, delta_color) = match row.delta_yen {
                        Some(d) if d > 0 => {
                            (format!("+¥{}", format_thousands(d as u32)), rgb(0x22c55e))
                        }
                        Some(d) if d < 0 => (
                            format!("-¥{}", format_thousands(d.unsigned_abs())),
                            rgb(0xf87171),
                        ),
                        _ => ("-".to_string(), cx.theme().muted_foreground.into()),
                    };

                    div()
                        .px_3()
                        .py_2()
                        .border_t_1()
                        .border_color(cx.theme().border)
                        .flex()
                        .items_center()
                        .gap_2()
                        .text_xs()
                        .text_color(cx.theme().foreground)
                        .child(div().w(px(78.0)).flex_shrink_0().child(row.date.clone()))
                        .child(
                            div()
                                .w(px(72.0))
                                .flex_shrink_0()
                                .truncate()
                                .child(proc_str.clone()),
                        )
                        .child(div().flex_1().min_w_0().truncate().child(route_str))
                        .child(
                            div()
                                .w(px(58.0))
                                .flex_shrink_0()
                                .text_right()
                                .text_color(delta_color)
                                .child(delta_str),
                        )
                        .child(
                            div()
                                .w(px(64.0))
                                .flex_shrink_0()
                                .text_right()
                                .font_weight(FontWeight::MEDIUM)
                                .child(format!("¥{}", format_thousands(row.balance_yen))),
                        )
                })),
        )
}

fn render_jp_emoney(
    card: &JpEMoneyCard,
    locale: Locale,
    cx: &Context<NfcTapInspectorApp>,
) -> impl IntoElement {
    div()
        .flex()
        .flex_col()
        .gap_3()
        .when_some(card.card_number_masked.clone(), |el, num| {
            el.child(info_row(
                locale.t("Card Number (Masked)", "カード番号（一部非表示）"),
                &num,
                cx,
            ))
        })
        .child(
            div()
                .rounded(px(10.0))
                .border_1()
                .border_color(cx.theme().border)
                .overflow_hidden()
                .child(
                    div()
                        .px_3()
                        .py_2()
                        .bg(cx.theme().secondary)
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(cx.theme().muted_foreground)
                        .child(locale.t("Recent E-Money History", "直近の利用履歴")),
                )
                .children(card.history.iter().map(|h| {
                    let kind = match locale {
                        Locale::En => &h.kind,
                        Locale::Ja => &h.kind_ja,
                    };
                    let amt = match h.amount_yen {
                        Some(a) if a >= 0 => format!("+¥{}", format_thousands(a as u32)),
                        Some(a) => format!("-¥{}", format_thousands(a.unsigned_abs())),
                        None => "-".into(),
                    };
                    let right_text = match h.balance_yen {
                        Some(bal) => format!("{amt}  →  ¥{}", format_thousands(bal)),
                        None => amt,
                    };
                    div()
                        .px_3()
                        .py_2()
                        .border_t_1()
                        .border_color(cx.theme().border)
                        .flex()
                        .justify_between()
                        .text_xs()
                        .text_color(cx.theme().foreground)
                        .child(format!("#{} · {kind}", h.sequence))
                        .child(right_text)
                })),
        )
}

fn render_octopus(
    card: &HkOctopusCard,
    locale: Locale,
    cx: &Context<NfcTapInspectorApp>,
) -> impl IntoElement {
    div()
        .flex()
        .flex_col()
        .gap_2()
        .child(info_row(
            locale.t(
                "Counter Value (Service 0x0117)",
                "カウンタ値 (Service 0x0117)",
            ),
            &format!("{} (offset: -{})", card.raw_value, card.offset_used),
            cx,
        ))
        .child(info_row(
            locale.t("Note", "注記"),
            locale.octopus_note(),
            cx,
        ))
}

fn render_global_transit(
    card: &GlobalTransitCard,
    locale: Locale,
    cx: &Context<NfcTapInspectorApp>,
) -> impl IntoElement {
    div()
        .flex()
        .flex_col()
        .gap_2()
        .child(info_row(
            locale.t("Region / Country", "地域 / 国"),
            &card.country,
            cx,
        ))
        .child(info_row("AID", &card.aid_hex, cx))
        .when_some(card.card_number_masked.clone(), |el, num| {
            el.child(info_row(
                locale.t("Card Number (Masked)", "カード番号（一部非表示）"),
                &num,
                cx,
            ))
        })
        .children(card.details.iter().map(|(k, v)| info_row(k, v, cx)))
}

fn render_desfire(
    card: &DesfireCard,
    locale: Locale,
    cx: &Context<NfcTapInspectorApp>,
) -> impl IntoElement {
    div()
        .flex()
        .flex_col()
        .gap_3()
        .when_some(card.storage_desc.clone(), |el, s| {
            el.child(info_row(locale.t("Storage Capacity", "メモリ容量"), &s, cx))
        })
        .when_some(card.hw_version.clone(), |el, v| {
            el.child(info_row(locale.t("Hardware Version", "ハードウェア版"), &v, cx))
        })
        .when_some(card.sw_version.clone(), |el, v| {
            el.child(info_row(locale.t("Software Version", "ソフトウェア版"), &v, cx))
        })
        .child(
            div()
                .rounded(px(10.0))
                .border_1()
                .border_color(cx.theme().border)
                .overflow_hidden()
                .child(
                    div()
                        .px_3()
                        .py_2()
                        .bg(cx.theme().secondary)
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(cx.theme().muted_foreground)
                        .child(locale.t("Public Application IDs", "公開アプリケーション ID 一覧")),
                )
                .children(if card.applications.is_empty() {
                    vec![
                        div()
                            .px_3()
                            .py_3()
                            .text_xs()
                            .text_color(cx.theme().muted_foreground)
                            .child(locale.t(
                                "No public applications listed (or directory listing restricted).",
                                "公開アプリケーションは見つかりませんでした（または一覧取得が制限されています）。",
                            ))
                            .into_any_element(),
                    ]
                } else {
                    card.applications
                        .iter()
                        .map(|app| {
                            div()
                                .px_3()
                                .py_2()
                                .border_t_1()
                                .border_color(cx.theme().border)
                                .flex()
                                .items_center()
                                .justify_between()
                                .text_xs()
                                .child(
                                    div()
                                        .font_family("monospace")
                                        .font_weight(FontWeight::BOLD)
                                        .text_color(rgb(0x818cf8))
                                        .child(app.aid_hex.clone()),
                                )
                                .child(
                                    div()
                                        .text_color(cx.theme().foreground)
                                        .child(
                                            app.known_name
                                                .clone()
                                                .unwrap_or_else(|| "-".to_string()),
                                        ),
                                )
                                .into_any_element()
                        })
                        .collect()
                }),
        )
}

fn render_emv(
    card: &EmvPaymentCard,
    locale: Locale,
    cx: &Context<NfcTapInspectorApp>,
) -> impl IntoElement {
    div()
        .flex()
        .flex_col()
        .gap_3()
        .child(
            div()
                .p_3()
                .rounded(px(8.0))
                .bg(cx.theme().secondary)
                .text_xs()
                .text_color(cx.theme().muted_foreground)
                .child(locale.t(
                    "Read-only public EMV inspection. PAN is automatically masked and no PIN/VERIFY commands are ever sent.",
                    "読み取り専用の公開 EMV 情報表示です。カード番号は自動マスクされ、PIN 送信等は一切行いません。",
                )),
        )
        .child(info_row(
            locale.t("Brand / Label", "ブランド / 名称"),
            &format!("{} / {}", card.brand, card.label),
            cx,
        ))
        .child(info_row("AID", &card.aid_hex, cx))
        .when_some(card.language.clone(), |el, lang| {
            el.child(info_row(locale.t("Language Preference", "優先言語"), &lang, cx))
        })
        .when(card.applications.len() > 1, |el| {
            let summary = card
                .applications
                .iter()
                .map(|a| format!("{} ({})", a.label, a.aid_hex))
                .collect::<Vec<_>>()
                .join(", ");
            el.child(info_row(
                locale.t("Detected Applications", "検出されたアプリ"),
                &summary,
                cx,
            ))
        })
        .child(
            div()
                .rounded(px(10.0))
                .border_1()
                .border_color(cx.theme().border)
                .overflow_hidden()
                .child(
                    div()
                        .px_3()
                        .py_2()
                        .bg(cx.theme().secondary)
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(cx.theme().muted_foreground)
                        .child(locale.t("Public BER-TLV Elements", "公開 BER-TLV 要素")),
                )
                .children(card.tlv_entries.iter().take(16).map(|node| {
                    div()
                        .px_3()
                        .py_2()
                        .border_t_1()
                        .border_color(cx.theme().border)
                        .flex()
                        .items_center()
                        .gap_3()
                        .text_xs()
                        .child(
                            div()
                                .w(px(56.0))
                                .font_weight(FontWeight::BOLD)
                                .text_color(rgb(0xa78bfa))
                                .child(node.tag_hex.clone()),
                        )
                        .child(
                            div()
                                .w(px(180.0))
                                .text_color(cx.theme().muted_foreground)
                                .truncate()
                                .child(node.name.clone()),
                        )
                        .child(
                            div()
                                .flex_1()
                                .text_color(cx.theme().foreground)
                                .truncate()
                                .child(node.text_preview.clone().unwrap_or_else(|| node.value_hex.clone())),
                        )
                })),
        )
}

fn render_calypso(
    card: &CalypsoTransitCard,
    locale: Locale,
    cx: &Context<NfcTapInspectorApp>,
) -> impl IntoElement {
    div()
        .flex()
        .flex_col()
        .gap_3()
        .child(info_row("AID", &card.aid_hex, cx))
        .child(
            div()
                .rounded(px(10.0))
                .border_1()
                .border_color(cx.theme().border)
                .overflow_hidden()
                .child(
                    div()
                        .px_3()
                        .py_2()
                        .bg(cx.theme().secondary)
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(cx.theme().muted_foreground)
                        .child(locale.t("EN 1545 Public Records", "EN 1545 公開レコード")),
                )
                .children(card.records.iter().map(|r| {
                    div()
                        .px_3()
                        .py_2()
                        .border_t_1()
                        .border_color(cx.theme().border)
                        .flex()
                        .flex_col()
                        .gap_1()
                        .child(
                            div()
                                .text_xs()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(cx.theme().foreground)
                                .child(format!("{} #{} — {}", r.section, r.record_no, r.summary)),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(cx.theme().muted_foreground)
                                .child(r.raw_hex.clone()),
                        )
                })),
        )
}

fn render_ndef(
    app: &NfcTapInspectorApp,
    card: &NdefTagCard,
    locale: Locale,
    cx: &mut Context<NfcTapInspectorApp>,
) -> impl IntoElement {
    div()
        .flex()
        .flex_col()
        .gap_4()
        // Decoded NDEF records
        .child(
            div()
                .flex()
                .flex_col()
                .gap_2()
                .child(
                    div()
                        .text_sm()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(cx.theme().foreground)
                        .child(format!(
                            "{} ({})",
                            locale.t("NDEF Records", "NDEF レコード"),
                            card.records.len()
                        )),
                )
                .children(card.records.iter().map(|rec| {
                    let (kind_badge, body) = match rec {
                        NdefRecordKind::Uri { uri } => ("URI", uri.clone()),
                        NdefRecordKind::Text { lang, text } => ("TEXT", format!("[{lang}] {text}")),
                        NdefRecordKind::Wifi {
                            ssid,
                            auth_type,
                            password_masked,
                        } => (
                            "WI-FI",
                            format!(
                                "SSID: {ssid} ({auth_type}) {}",
                                password_masked.as_deref().unwrap_or("")
                            ),
                        ),
                        NdefRecordKind::VCard { raw } => ("VCARD", raw.clone()),
                        NdefRecordKind::Mime {
                            mime_type,
                            payload_preview,
                        } => ("MIME", format!("{mime_type}: {payload_preview}")),
                        NdefRecordKind::Unknown {
                            type_name,
                            payload_hex,
                            ..
                        } => ("RAW", format!("{type_name}: {payload_hex}")),
                    };

                    div()
                        .p_3()
                        .rounded(px(8.0))
                        .border_1()
                        .border_color(cx.theme().border)
                        .bg(cx.theme().sidebar)
                        .flex()
                        .items_center()
                        .gap_3()
                        .child(
                            div()
                                .px_2()
                                .py(px(2.0))
                                .rounded(px(4.0))
                                .bg(rgb(0x0d9488))
                                .text_xs()
                                .font_weight(FontWeight::BOLD)
                                .text_color(rgb(0xffffff))
                                .child(kind_badge),
                        )
                        .child(
                            div()
                                .flex_1()
                                .text_sm()
                                .text_color(cx.theme().foreground)
                                .child(body),
                        )
                })),
        )
        // Interactive NTAG Writer Form
        .child(
            div()
                .p_4()
                .rounded(px(10.0))
                .border_1()
                .border_color(cx.theme().border)
                .bg(cx.theme().sidebar)
                .flex()
                .flex_col()
                .gap_3()
                .child(
                    div()
                        .text_sm()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(cx.theme().foreground)
                        .child(locale.t(
                            "Write NDEF (NTAG213/215/216 · Type 5 ISO 15693)",
                            "NDEF 書き込み（NTAG213/215/216 · Type 5 ISO 15693）",
                        )),
                )
                .child(
                    div()
                        .flex()
                        .gap_2()
                        .child(write_kind_btn(
                            "URI",
                            NdefWriteKind::Uri,
                            app.ndef_write_kind,
                            cx,
                        ))
                        .child(write_kind_btn(
                            "Text",
                            NdefWriteKind::Text,
                            app.ndef_write_kind,
                            cx,
                        ))
                        .child(write_kind_btn(
                            "Wi-Fi",
                            NdefWriteKind::Wifi,
                            app.ndef_write_kind,
                            cx,
                        )),
                )
                .child(Input::new(&app.ndef_primary_input))
                .when(app.ndef_write_kind != NdefWriteKind::Uri, |el| {
                    el.child(Input::new(&app.ndef_secondary_input))
                })
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(
                            Button::new("queue-ndef-write")
                                .primary()
                                .small()
                                .label(
                                    locale.t("Queue Write for Next Tap", "次回タッチ時に書き込む"),
                                )
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.queue_ndef_write(cx);
                                })),
                        )
                        .when(app.ndef_write_armed, |el| {
                            el.child(
                                Button::new("cancel-ndef-write")
                                    .outline()
                                    .small()
                                    .label(locale.t("Cancel", "キャンセル"))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.cancel_ndef_write(cx);
                                    })),
                            )
                        })
                        .when_some(app.write_status.clone(), |el, (ok, msg)| {
                            el.child(
                                div()
                                    .text_xs()
                                    .text_color(if ok { rgb(0x22c55e) } else { rgb(0xf87171) })
                                    .child(msg),
                            )
                        }),
                ),
        )
}

fn write_kind_btn(
    label: &'static str,
    kind: NdefWriteKind,
    active: NdefWriteKind,
    cx: &mut Context<NfcTapInspectorApp>,
) -> impl IntoElement {
    let btn = Button::new(("ndef-kind", kind as usize))
        .small()
        .label(label);
    let btn = if kind == active {
        btn.primary()
    } else {
        btn.outline()
    };
    btn.on_click(cx.listener(move |this, _, window, cx| {
        this.set_ndef_write_kind(kind, window, cx);
    }))
}

fn render_generic(
    card: &GenericCard,
    locale: Locale,
    cx: &Context<NfcTapInspectorApp>,
) -> impl IntoElement {
    div()
        .flex()
        .flex_col()
        .gap_3()
        .when_some(card.matched_profile.clone(), |el, prof| {
            el.child(info_row(
                locale.t("Matched Custom Profile", "一致したカスタムプロファイル"),
                &prof,
                cx,
            ))
        })
        .when(!card.system_codes.is_empty(), |el| {
            el.child(info_row(
                "System Codes",
                &card.system_codes.join(", "),
                cx,
            ))
        })
        .child(
            div()
                .rounded(px(10.0))
                .border_1()
                .border_color(cx.theme().border)
                .overflow_hidden()
                .child(
                    div()
                        .px_3()
                        .py_2()
                        .bg(cx.theme().secondary)
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(cx.theme().muted_foreground)
                        .child(locale.t(
                            "Extracted Fields (Student ID / Employee Badge / Custom JSON)",
                            "抽出項目（学生証 / 社員証 / カスタム設定）",
                        )),
                )
                .children(if card.extracted_fields.is_empty() {
                    vec![
                        div()
                            .px_3()
                            .py_3()
                            .text_xs()
                            .text_color(cx.theme().muted_foreground)
                            .child(locale.t(
                                "No readable text fields found. Check the Raw tab or add a definition in profiles/*.json.",
                                "読み取れるテキスト項目はありませんでした。Raw タブを確認するか、profiles/*.json に定義を追加してください。",
                            ))
                            .into_any_element(),
                    ]
                } else {
                    card.extracted_fields
                        .iter()
                        .map(|f| {
                            div()
                                .px_3()
                                .py_2()
                                .border_t_1()
                                .border_color(cx.theme().border)
                                .flex()
                                .items_center()
                                .justify_between()
                                .text_xs()
                                .child(
                                    div()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(cx.theme().muted_foreground)
                                        .child(format!("{} ({})", f.label, f.source)),
                                )
                                .child(
                                    div()
                                        .text_sm()
                                        .font_weight(FontWeight::BOLD)
                                        .text_color(cx.theme().foreground)
                                        .child(f.value.clone()),
                                )
                                .into_any_element()
                        })
                        .collect()
                }),
        )
}

fn info_row(label: &str, value: &str, cx: &Context<NfcTapInspectorApp>) -> impl IntoElement {
    div()
        .px_3()
        .py_2()
        .rounded(px(8.0))
        .border_1()
        .border_color(cx.theme().border)
        .bg(cx.theme().sidebar)
        .flex()
        .items_center()
        .justify_between()
        .gap_3()
        .child(
            div()
                .text_xs()
                .text_color(cx.theme().muted_foreground)
                .child(label.to_string()),
        )
        .child(
            div()
                .text_xs()
                .font_weight(FontWeight::MEDIUM)
                .text_color(cx.theme().foreground)
                .child(value.to_string()),
        )
}

fn format_thousands(n: u32) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (idx, ch) in s.chars().rev().enumerate() {
        if idx > 0 && idx % 3 == 0 {
            out.push(',');
        }
        out.push(ch);
    }
    out.chars().rev().collect()
}

fn csv_escape(s: &str) -> String {
    if s.contains(',') || s.contains('"') || s.contains('\n') {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_string()
    }
}

fn build_transit_csv(card: &JpTransitCard, locale: Locale) -> String {
    let mut out = String::from("date,type,entry,exit,delta_yen,balance_yen\n");
    for r in &card.history {
        let proc_type = match locale {
            Locale::En => &r.process_type,
            Locale::Ja => &r.process_type_ja,
        };
        let (entry, exit) = if r.is_shopping {
            let term = match locale {
                Locale::En => &r.terminal_type,
                Locale::Ja => &r.terminal_type_ja,
            };
            (term.as_str(), r.entry_station.as_deref().unwrap_or(""))
        } else {
            let en = match locale {
                Locale::En => r.entry_station.as_deref().unwrap_or(&r.entry_code),
                Locale::Ja => r.entry_station_ja.as_deref().unwrap_or(&r.entry_code),
            };
            let ex = match locale {
                Locale::En => r.exit_station.as_deref().unwrap_or(&r.exit_code),
                Locale::Ja => r.exit_station_ja.as_deref().unwrap_or(&r.exit_code),
            };
            (en, ex)
        };
        let delta = r.delta_yen.map(|d| d.to_string()).unwrap_or_default();
        out.push_str(&format!(
            "{},{},{},{},{},{}\n",
            csv_escape(&r.date),
            csv_escape(proc_type),
            csv_escape(entry),
            csv_escape(exit),
            delta,
            r.balance_yen
        ));
    }
    out
}
