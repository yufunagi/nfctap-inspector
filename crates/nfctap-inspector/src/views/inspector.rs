use std::ops::Range;

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{ActiveTheme as _, IconName, Sizable as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use nfctap_cards::codegen::{
    CodeLang, generate_code_comparison_with_lang, generate_targeted_code_multi_with_lang,
};

use crate::app::NfcTapInspectorApp;
use crate::i18n::Locale;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum SyntaxLang {
    Rust,
    Python,
}

#[derive(Clone, PartialEq, Eq)]
pub struct CodeCacheKey {
    pub scan_gen: u64,
    pub selection_gen: u64,
    pub locale: Locale,
    pub dark_mode: bool,
}

pub struct CachedCodePanel {
    pub key: CodeCacheKey,
    pub rust_code: String,
    pub rust_highlights: Vec<(Range<usize>, HighlightStyle)>,
    pub py_code: String,
    pub py_highlights: Vec<(Range<usize>, HighlightStyle)>,
}

/// Right-hand code comparison panel dedicated to `nfctap (Rust)` vs `nfcpy (Python)`.
pub fn render_inspector(
    app: &mut NfcTapInspectorApp,
    cx: &mut Context<NfcTapInspectorApp>,
) -> impl IntoElement {
    let locale = app.locale;
    let dark_mode = app.dark_mode;
    if app.current_scan.is_none() {
        return div().into_any_element();
    }

    let selected_count = app.selected_raw_targets.len();
    let target_banner = if selected_count > 0 {
        let labels = app
            .selected_raw_targets
            .iter()
            .map(|t| t.label.as_str())
            .collect::<Vec<_>>()
            .join(", ");
        Some((selected_count, labels))
    } else {
        None
    };

    let cache = ensure_code_cache(app);
    let rust_code = cache.rust_code.clone();
    let rust_highlights = cache.rust_highlights.clone();
    let py_code = cache.py_code.clone();
    let py_highlights = cache.py_highlights.clone();
    let copy_src = rust_code.clone();

    let rust_label_color = if dark_mode {
        rgb(0x22c55e)
    } else {
        rgb(0x15803d)
    };
    let py_label_color = if dark_mode {
        rgb(0xf59e0b)
    } else {
        rgb(0xb45309)
    };

    div()
        .id("code-panel-scroll")
        .w(px(app.inspector_width))
        .h_full()
        .min_w_0()
        .flex_shrink_0()
        .overflow_y_scroll()
        .bg(cx.theme().sidebar)
        .p_4()
        .flex()
        .flex_col()
        .gap_3()
        .when_some(target_banner, |el, (count, labels)| {
            el.child(
                div()
                    .flex_shrink_0()
                    .px_3()
                    .py_2()
                    .rounded(px(8.0))
                    .border_1()
                    .border_color(rust_label_color)
                    .bg(cx.theme().background)
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .child(
                        div()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap(px(2.0))
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(rust_label_color)
                                    .child(format!(
                                        "{} ({count})",
                                        locale.t(
                                            "Selected Target Code",
                                            "選択箇所のみ読み取るコード"
                                        )
                                    )),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(cx.theme().muted_foreground)
                                    .truncate()
                                    .child(labels),
                            ),
                    )
                    .child(
                        Button::new("reset-targeted-code")
                            .ghost()
                            .xsmall()
                            .label(locale.t("Full Card", "全体に戻す"))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.clear_targeted_code(cx);
                            })),
                    ),
            )
        })
        .child(
            div()
                .flex_shrink_0()
                .flex()
                .items_center()
                .justify_between()
                .gap_2()
                .child(
                    div()
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(rust_label_color)
                        .child("nfctap (Rust)"),
                )
                .child(
                    Button::new("copy-rust-code")
                        .outline()
                        .xsmall()
                        .icon(IconName::Copy)
                        .label(locale.t("Copy", "コピー"))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.copy_text(
                                copy_src.clone(),
                                this.locale
                                    .t("Copied Rust snippet!", "Rustコードをコピーしました"),
                                cx,
                            );
                        })),
                ),
        )
        .child(code_box(rust_code, rust_highlights, dark_mode, cx))
        .child(
            div()
                .flex_shrink_0()
                .pt_1()
                .text_xs()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(py_label_color)
                .child("nfcpy (Python)"),
        )
        .child(code_box(py_code, py_highlights, dark_mode, cx))
        .into_any_element()
}

fn ensure_code_cache(app: &mut NfcTapInspectorApp) -> &CachedCodePanel {
    let key = CodeCacheKey {
        scan_gen: app.scan_gen,
        selection_gen: app.selection_gen,
        locale: app.locale,
        dark_mode: app.dark_mode,
    };

    let needs_rebuild = app
        .code_cache
        .as_ref()
        .map(|c| c.key != key)
        .unwrap_or(true);

    if needs_rebuild {
        let code_lang = match app.locale {
            Locale::En => CodeLang::En,
            Locale::Ja => CodeLang::Ja,
        };
        let active_code = if !app.selected_raw_targets.is_empty() {
            let targets: Vec<_> = app
                .selected_raw_targets
                .iter()
                .map(|t| t.target.clone())
                .collect();
            generate_targeted_code_multi_with_lang(&targets, code_lang)
        } else {
            let profile = &app.current_scan.as_ref().expect("scan present").profile;
            generate_code_comparison_with_lang(profile, code_lang)
        };
        let rust_highlights =
            highlight_code(&active_code.nfctap_rust, SyntaxLang::Rust, app.dark_mode);
        let py_highlights =
            highlight_code(&active_code.nfcpy_python, SyntaxLang::Python, app.dark_mode);
        app.code_cache = Some(CachedCodePanel {
            key,
            rust_code: active_code.nfctap_rust,
            rust_highlights,
            py_code: active_code.nfcpy_python,
            py_highlights,
        });
    }

    app.code_cache.as_ref().expect("cache populated")
}

fn code_box(
    code: String,
    highlights: Vec<(Range<usize>, HighlightStyle)>,
    dark_mode: bool,
    cx: &Context<NfcTapInspectorApp>,
) -> impl IntoElement {
    let styled = StyledText::new(code).with_highlights(highlights);
    let bg_color = if dark_mode {
        cx.theme().background
    } else {
        rgb(0xf1f5f9).into()
    };

    div()
        .w_full()
        .min_w_0()
        .flex_shrink_0()
        .p_3()
        .rounded(px(8.0))
        .border_1()
        .border_color(cx.theme().border)
        .bg(bg_color)
        .overflow_hidden()
        .text_xs()
        .font_family("monospace")
        .text_color(cx.theme().foreground)
        .child(div().w_full().min_w_0().child(styled))
}

struct SyntaxPalette {
    comment: Rgba,
    keyword: Rgba,
    string: Rgba,
    number: Rgba,
    type_or_const: Rgba,
    function: Rgba,
}

impl SyntaxPalette {
    fn for_mode(dark_mode: bool) -> Self {
        if dark_mode {
            // High-luminance separation so colors stay distinct even under warm / Night Light displays
            Self {
                comment: rgb(0x8b949e),
                keyword: rgb(0xe879f9),
                string: rgb(0x86efac),
                number: rgb(0xfdba74),
                type_or_const: rgb(0xfcd34d),
                function: rgb(0x7dd3fc),
            }
        } else {
            // High-contrast palette with teal/green/violet/crimson separation + weight/italic cues
            Self {
                comment: rgb(0x64748b),
                keyword: rgb(0xb91c1c),
                string: rgb(0x15803d),
                number: rgb(0xc2410c),
                type_or_const: rgb(0x0f766e),
                function: rgb(0x5b21b6),
            }
        }
    }
}

fn style_color(color: Rgba) -> HighlightStyle {
    HighlightStyle {
        color: Some(color.into()),
        ..Default::default()
    }
}

fn style_keyword(color: Rgba) -> HighlightStyle {
    HighlightStyle {
        color: Some(color.into()),
        font_weight: Some(FontWeight::SEMIBOLD),
        ..Default::default()
    }
}

fn style_comment(color: Rgba) -> HighlightStyle {
    HighlightStyle {
        color: Some(color.into()),
        font_style: Some(FontStyle::Italic),
        ..Default::default()
    }
}

/// Lightweight, UTF-8 safe single-pass syntax highlighter for Rust and Python snippets.
fn highlight_code(
    code: &str,
    lang: SyntaxLang,
    dark_mode: bool,
) -> Vec<(Range<usize>, HighlightStyle)> {
    let pal = SyntaxPalette::for_mode(dark_mode);
    let bytes = code.as_bytes();
    let len = bytes.len();
    let mut out = Vec::new();
    let mut i = 0;

    while i < len {
        let b = bytes[i];

        // 1. Line comments: `// ...` (Rust) or `# ...` (Python)
        if (lang == SyntaxLang::Rust && b == b'/' && i + 1 < len && bytes[i + 1] == b'/')
            || (lang == SyntaxLang::Python && b == b'#')
        {
            let start = i;
            while i < len && bytes[i] != b'\n' {
                i += 1;
            }
            out.push((start..i, style_comment(pal.comment)));
            continue;
        }

        // 2. String literals (including Rust `b"..."` and Python `f"..."` / `b"..."` / `'...'`)
        let is_prefixed_str = (b == b'b'
            || (lang == SyntaxLang::Python && (b == b'f' || b == b'r')))
            && i + 1 < len
            && (bytes[i + 1] == b'"' || (lang == SyntaxLang::Python && bytes[i + 1] == b'\''));
        if b == b'"' || (lang == SyntaxLang::Python && b == b'\'') || is_prefixed_str {
            let start = i;
            if is_prefixed_str {
                i += 1;
            }
            let quote = bytes[i];
            i += 1;
            while i < len {
                if bytes[i] == b'\\' && i + 1 < len {
                    i += 2;
                    continue;
                }
                if bytes[i] == quote {
                    i += 1;
                    break;
                }
                if bytes[i] == b'\n' {
                    break;
                }
                i += 1;
            }
            out.push((start..i, style_color(pal.string)));
            continue;
        }

        // 3. Numbers (decimal, float, & hex `0x...`; never consume range operator `..`)
        if b.is_ascii_digit() {
            let start = i;
            if b == b'0' && i + 1 < len && (bytes[i + 1] == b'x' || bytes[i + 1] == b'X') {
                i += 2;
                while i < len && (bytes[i].is_ascii_hexdigit() || bytes[i] == b'_') {
                    i += 1;
                }
            } else {
                while i < len
                    && (bytes[i].is_ascii_digit()
                        || bytes[i] == b'_'
                        || (bytes[i] == b'.' && i + 1 < len && bytes[i + 1].is_ascii_digit()))
                {
                    i += 1;
                }
            }
            out.push((start..i, style_color(pal.number)));
            continue;
        }

        // 4. Identifiers, keywords, types, constants, functions & macros
        if b.is_ascii_alphabetic() || b == b'_' {
            let start = i;
            while i < len && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                i += 1;
            }
            let ident = &code[start..i];
            let is_macro = lang == SyntaxLang::Rust && i < len && bytes[i] == b'!';
            let end = if is_macro {
                i += 1;
                i
            } else {
                i
            };

            let next_is_paren = i < len && bytes[i] == b'(';

            let style = if is_keyword(ident, lang) {
                Some(style_keyword(pal.keyword))
            } else if is_macro {
                Some(style_color(pal.function))
            } else if is_type_or_const(ident, lang) {
                Some(style_color(pal.type_or_const))
            } else if next_is_paren {
                Some(style_color(pal.function))
            } else {
                None
            };

            if let Some(s) = style {
                out.push((start..end, s));
            }
            continue;
        }

        // Advance by one UTF-8 character to guarantee char boundaries
        let ch_len = code[i..].chars().next().map(|c| c.len_utf8()).unwrap_or(1);
        i += ch_len;
    }

    out
}

fn is_keyword(ident: &str, lang: SyntaxLang) -> bool {
    match lang {
        SyntaxLang::Rust => matches!(
            ident,
            "use"
                | "const"
                | "fn"
                | "let"
                | "mut"
                | "for"
                | "in"
                | "if"
                | "else"
                | "match"
                | "return"
                | "as"
                | "pub"
                | "struct"
                | "enum"
                | "impl"
                | "true"
                | "false"
        ),
        SyntaxLang::Python => matches!(
            ident,
            "import"
                | "from"
                | "def"
                | "return"
                | "for"
                | "in"
                | "if"
                | "else"
                | "elif"
                | "while"
                | "try"
                | "except"
                | "with"
                | "as"
                | "lambda"
                | "True"
                | "False"
                | "None"
        ),
    }
}

fn is_type_or_const(ident: &str, lang: SyntaxLang) -> bool {
    if lang == SyntaxLang::Rust
        && matches!(
            ident,
            "u8" | "u16"
                | "u32"
                | "u64"
                | "i8"
                | "i16"
                | "i32"
                | "i64"
                | "f32"
                | "f64"
                | "usize"
                | "isize"
                | "bool"
                | "str"
                | "Result"
                | "Ok"
                | "Err"
                | "Some"
                | "None"
        )
    {
        return true;
    }
    let mut chars = ident.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    first.is_ascii_uppercase()
}
